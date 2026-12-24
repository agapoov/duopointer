#include "gateway.hpp"

#include <algorithm>
#include <cctype>
#include <cerrno>
#include <charconv>
#include <cmath>
#include <cstring>
#include <fcntl.h>
#include <limits>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>
#include <unordered_map>

namespace duopointer {

namespace {

using JsonValue = std::variant<std::nullptr_t, bool, double, std::string>;
using JsonObject = std::unordered_map<std::string, JsonValue>;

class FlatJsonParser {
  public:
    explicit FlatJsonParser(std::string_view input) : m_in(input) {}

    std::expected<JsonObject, std::string> parseObject() {
        skipWs();
        if (!consume('{')) {
            return std::unexpected("expected '{' at start of JSON object");
        }

        JsonObject obj;
        skipWs();
        if (peek() == '}') {
            ++m_pos;
            skipWs();
            if (m_pos != m_in.size()) {
                return std::unexpected("unexpected trailing characters after '}'");
            }
            return obj;
        }

        while (true) {
            skipWs();
            auto key = parseString();
            if (!key) {
                return std::unexpected(key.error());
            }

            skipWs();
            if (!consume(':')) {
                return std::unexpected("expected ':' after key \"" + *key + "\"");
            }

            skipWs();
            auto val = parseValue();
            if (!val) {
                return std::unexpected(val.error());
            }

            obj.insert_or_assign(std::move(*key), std::move(*val));

            skipWs();
            if (consume(',')) {
                continue;
            }
            if (consume('}')) {
                break;
            }
            return std::unexpected("expected ',' or '}' in JSON object");
        }

        skipWs();
        if (m_pos != m_in.size()) {
            return std::unexpected("unexpected trailing characters after '}'");
        }
        return obj;
    }

  private:
    char peek() const noexcept {
        return m_pos < m_in.size() ? m_in[m_pos] : '\0';
    }

    bool consume(char expected) noexcept {
        if (m_pos < m_in.size() && m_in[m_pos] == expected) {
            ++m_pos;
            return true;
        }
        return false;
    }

    void skipWs() noexcept {
        while (m_pos < m_in.size()) {
            const unsigned char c = static_cast<unsigned char>(m_in[m_pos]);
            if (c == ' ' || c == '\t' || c == '\r' || c == '\n') {
                ++m_pos;
            } else {
                break;
            }
        }
    }

    std::expected<std::string, std::string> parseString() {
        if (!consume('"')) {
            return std::unexpected("expected '\"' to start JSON string");
        }
        std::string out;
        while (m_pos < m_in.size()) {
            const char c = m_in[m_pos++];
            if (c == '"') {
                return out;
            }
            if (static_cast<unsigned char>(c) < 0x20U) {
                return std::unexpected("unescaped control character in JSON string");
            }
            if (c == '\\') {
                if (m_pos >= m_in.size()) {
                    return std::unexpected("unterminated escape sequence in JSON string");
                }
                const char esc = m_in[m_pos++];
                switch (esc) {
                    case '"': out.push_back('"'); break;
                    case '\\': out.push_back('\\'); break;
                    case '/': out.push_back('/'); break;
                    case 'b': out.push_back('\b'); break;
                    case 'f': out.push_back('\f'); break;
                    case 'n': out.push_back('\n'); break;
                    case 'r': out.push_back('\r'); break;
                    case 't': out.push_back('\t'); break;
                    default:
                        return std::unexpected(std::string("unsupported escape sequence '\\") + esc + "'");
                }
            } else {
                out.push_back(c);
            }
        }
        return std::unexpected("unterminated JSON string");
    }

    std::expected<double, std::string> parseNumber() {
        const std::size_t start = m_pos;
        if (peek() == '-') {
            ++m_pos;
        }
        if (m_pos >= m_in.size() || !std::isdigit(static_cast<unsigned char>(m_in[m_pos]))) {
            return std::unexpected("invalid JSON number");
        }
        if (m_in[m_pos] == '0') {
            ++m_pos;
        } else {
            while (m_pos < m_in.size() && std::isdigit(static_cast<unsigned char>(m_in[m_pos]))) {
                ++m_pos;
            }
        }
        if (peek() == '.') {
            ++m_pos;
            if (m_pos >= m_in.size() || !std::isdigit(static_cast<unsigned char>(m_in[m_pos]))) {
                return std::unexpected("invalid fractional part in JSON number");
            }
            while (m_pos < m_in.size() && std::isdigit(static_cast<unsigned char>(m_in[m_pos]))) {
                ++m_pos;
            }
        }
        if (peek() == 'e' || peek() == 'E') {
            ++m_pos;
            if (peek() == '+' || peek() == '-') {
                ++m_pos;
            }
            if (m_pos >= m_in.size() || !std::isdigit(static_cast<unsigned char>(m_in[m_pos]))) {
                return std::unexpected("invalid exponent in JSON number");
            }
            while (m_pos < m_in.size() && std::isdigit(static_cast<unsigned char>(m_in[m_pos]))) {
                ++m_pos;
            }
        }

        double value = 0.0;
        const char* begin = m_in.data() + start;
        const char* end   = m_in.data() + m_pos;
        const auto res    = std::from_chars(begin, end, value);
        if (res.ec != std::errc{} || res.ptr != end || !std::isfinite(value)) {
            return std::unexpected("out-of-range JSON number");
        }
        return value;
    }

    std::expected<JsonValue, std::string> parseValue() {
        const char c = peek();
        if (c == '"') {
            auto s = parseString();
            if (!s) return std::unexpected(s.error());
            return JsonValue{std::move(*s)};
        }
        if (c == '-' || std::isdigit(static_cast<unsigned char>(c))) {
            auto n = parseNumber();
            if (!n) return std::unexpected(n.error());
            return JsonValue{*n};
        }
        if (m_in.substr(m_pos).starts_with("true")) {
            m_pos += 4;
            return JsonValue{true};
        }
        if (m_in.substr(m_pos).starts_with("false")) {
            m_pos += 5;
            return JsonValue{false};
        }
        if (m_in.substr(m_pos).starts_with("null")) {
            m_pos += 4;
            return JsonValue{nullptr};
        }
        return std::unexpected("unexpected JSON value token");
    }

    std::string_view m_in;
    std::size_t      m_pos = 0;
};

std::expected<std::string, std::string> requireString(const JsonObject& obj, const char* key) {
    const auto it = obj.find(key);
    if (it == obj.end()) {
        return std::unexpected(std::string("missing required string field '") + key + "'");
    }
    if (!std::holds_alternative<std::string>(it->second)) {
        return std::unexpected(std::string("field '") + key + "' must be a string");
    }
    return std::get<std::string>(it->second);
}

std::expected<std::string, std::string> optionalString(
    const JsonObject& obj, const char* key, std::string defaultVal) {
    const auto it = obj.find(key);
    if (it == obj.end()) {
        return defaultVal;
    }
    if (!std::holds_alternative<std::string>(it->second)) {
        return std::unexpected(std::string("field '") + key + "' must be a string");
    }
    return std::get<std::string>(it->second);
}

std::expected<double, std::string> requireDouble(const JsonObject& obj, const char* key) {
    const auto it = obj.find(key);
    if (it == obj.end()) {
        return std::unexpected(std::string("missing required number field '") + key + "'");
    }
    if (!std::holds_alternative<double>(it->second)) {
        return std::unexpected(std::string("field '") + key + "' must be a number");
    }
    return std::get<double>(it->second);
}

std::expected<double, std::string> optionalDouble(
    const JsonObject& obj, const char* key, double defaultVal) {
    const auto it = obj.find(key);
    if (it == obj.end()) {
        return defaultVal;
    }
    if (!std::holds_alternative<double>(it->second)) {
        return std::unexpected(std::string("field '") + key + "' must be a number");
    }
    return std::get<double>(it->second);
}

std::expected<uint32_t, std::string> requireU32(const JsonObject& obj, const char* key) {
    auto d = requireDouble(obj, key);
    if (!d) {
        return std::unexpected(d.error());
    }
    if (*d < 0.0 || *d > static_cast<double>(std::numeric_limits<uint32_t>::max()) ||
        std::floor(*d) != *d) {
        return std::unexpected(std::string("field '") + key + "' must be a non-negative 32-bit integer");
    }
    return static_cast<uint32_t>(*d);
}

std::expected<bool, std::string> requireBool(const JsonObject& obj, const char* key) {
    const auto it = obj.find(key);
    if (it == obj.end()) {
        return std::unexpected(std::string("missing required boolean field '") + key + "'");
    }
    if (!std::holds_alternative<bool>(it->second)) {
        return std::unexpected(std::string("field '") + key + "' must be a boolean");
    }
    return std::get<bool>(it->second);
}

std::string escapeJsonString(std::string_view input) {
    std::string out;
    out.reserve(input.size() + 8);
    for (const char c : input) {
        switch (c) {
            case '"': out += "\\\""; break;
            case '\\': out += "\\\\"; break;
            case '\n': out += "\\n"; break;
            case '\r': out += "\\r"; break;
            case '\t': out += "\\t"; break;
            default:
                if (static_cast<unsigned char>(c) >= 0x20U) {
                    out.push_back(c);
                }
                break;
        }
    }
    return out;
}

bool setNonBlockingCloexec(int fd) noexcept {
    const int flags = ::fcntl(fd, F_GETFL, 0);
    if (flags < 0 || ::fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0) {
        return false;
    }
    const int fdFlags = ::fcntl(fd, F_GETFD, 0);
    if (fdFlags < 0 || ::fcntl(fd, F_SETFD, fdFlags | FD_CLOEXEC) < 0) {
        return false;
    }
    return true;
}

} // namespace

uint32_t parseHexColor(std::string_view hex) noexcept {
    if (hex.starts_with('#')) {
        hex.remove_prefix(1);
    }
    if (hex.size() != 6) {
        return kDefaultColorRgb;
    }
    uint32_t value = 0;
    const auto res = std::from_chars(hex.data(), hex.data() + hex.size(), value, 16);
    if (res.ec != std::errc{} || res.ptr != hex.data() + hex.size()) {
        return kDefaultColorRgb;
    }
    return value & 0x00FF'FFFFU;
}

std::expected<GatewayCommand, std::string> parseGatewayCommandJson(std::string_view line) {
    FlatJsonParser parser(line);
    auto obj = parser.parseObject();
    if (!obj) {
        return std::unexpected(obj.error());
    }

    auto cmd = requireString(*obj, "cmd");
    if (!cmd) {
        return std::unexpected(cmd.error());
    }

    if (*cmd == "create_agent") {
        auto id    = requireU32(*obj, "id");
        auto name  = requireString(*obj, "name");
        auto color = optionalString(*obj, "color", "#3b82f6");
        auto x     = optionalDouble(*obj, "x", kDefaultPos);
        auto y     = optionalDouble(*obj, "y", kDefaultPos);
        if (!id) return std::unexpected(id.error());
        if (!name) return std::unexpected(name.error());
        if (!color) return std::unexpected(color.error());
        if (!x) return std::unexpected(x.error());
        if (!y) return std::unexpected(y.error());
        return GatewayCommand{CreateAgentCmd{
            .id    = *id,
            .name  = std::move(*name),
            .color = std::move(*color),
            .x     = *x,
            .y     = *y,
        }};
    }

    if (*cmd == "remove_agent") {
        auto id = requireU32(*obj, "id");
        if (!id) return std::unexpected(id.error());
        return GatewayCommand{RemoveAgentCmd{.id = *id}};
    }

    if (*cmd == "move") {
        auto id = requireU32(*obj, "id");
        auto x  = requireDouble(*obj, "x");
        auto y  = requireDouble(*obj, "y");
        if (!id) return std::unexpected(id.error());
        if (!x) return std::unexpected(x.error());
        if (!y) return std::unexpected(y.error());
        return GatewayCommand{MoveCmd{.id = *id, .x = *x, .y = *y}};
    }

    if (*cmd == "button") {
        auto id      = requireU32(*obj, "id");
        auto btnStr  = requireString(*obj, "button");
        auto pressed = requireBool(*obj, "pressed");
        if (!id) return std::unexpected(id.error());
        if (!btnStr) return std::unexpected(btnStr.error());
        if (!pressed) return std::unexpected(pressed.error());

        MouseButton btn = MouseButton::Left;
        if (*btnStr == "left") {
            btn = MouseButton::Left;
        } else if (*btnStr == "right") {
            btn = MouseButton::Right;
        } else if (*btnStr == "middle") {
            btn = MouseButton::Middle;
        } else {
            return std::unexpected("unsupported button '" + *btnStr + "' (expected left|right|middle)");
        }
        return GatewayCommand{ButtonCmd{.id = *id, .button = btn, .pressed = *pressed}};
    }

    if (*cmd == "scroll") {
        auto id = requireU32(*obj, "id");
        auto dx = optionalDouble(*obj, "dx", 0.0);
        auto dy = optionalDouble(*obj, "dy", 0.0);
        if (!id) return std::unexpected(id.error());
        if (!dx) return std::unexpected(dx.error());
        if (!dy) return std::unexpected(dy.error());
        return GatewayCommand{ScrollCmd{.id = *id, .dx = *dx, .dy = *dy}};
    }

    if (*cmd == "key") {
        auto id      = requireU32(*obj, "id");
        auto keycode = requireU32(*obj, "keycode");
        auto pressed = requireBool(*obj, "pressed");
        if (!id) return std::unexpected(id.error());
        if (!keycode) return std::unexpected(keycode.error());
        if (!pressed) return std::unexpected(pressed.error());
        return GatewayCommand{KeyCmd{.id = *id, .keycode = *keycode, .pressed = *pressed}};
    }

    if (*cmd == "list_state") {
        return GatewayCommand{ListStateCmd{}};
    }

    return std::unexpected("unknown command '" + *cmd + "'");
}

std::string formatGatewayReplyJson(bool ok, std::string_view message) {
    std::string out = "{\"ok\":";
    out += ok ? "true" : "false";
    out += ",\"message\":\"";
    out += escapeJsonString(message);
    out += "\"}\n";
    return out;
}

void AgentGateway::setClientFdCallbacks(
    std::function<void(int)> onAdded, std::function<void(int)> onRemoved) {
    m_onClientAdded   = std::move(onAdded);
    m_onClientRemoved = std::move(onRemoved);
}

AgentGateway::~AgentGateway() {
    stop();
}

std::expected<void, std::string> AgentGateway::start(std::string socketPath) {
    stop();

    sockaddr_un addr{};
    if (socketPath.empty() || socketPath.size() >= sizeof(addr.sun_path)) {
        return std::unexpected("invalid Unix socket path length");
    }

    // Remove stale socket file if present.
    ::unlink(socketPath.c_str());

    const int fd = ::socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) {
        return std::unexpected(std::string("socket() failed: ") + std::strerror(errno));
    }

    if (!setNonBlockingCloexec(fd)) {
        const int err = errno;
        ::close(fd);
        return std::unexpected(std::string("fcntl() failed: ") + std::strerror(err));
    }

    addr.sun_family = AF_UNIX;
    std::memcpy(addr.sun_path, socketPath.c_str(), socketPath.size() + 1);

    if (::bind(fd, reinterpret_cast<const sockaddr*>(&addr), sizeof(addr)) < 0) {
        const int err = errno;
        ::close(fd);
        return std::unexpected(std::string("bind() failed: ") + std::strerror(err));
    }

    // Restrict socket access strictly to the current user.
    ::chmod(socketPath.c_str(), 0600);

    if (::listen(fd, 16) < 0) {
        const int err = errno;
        ::close(fd);
        ::unlink(socketPath.c_str());
        return std::unexpected(std::string("listen() failed: ") + std::strerror(err));
    }

    m_listenFd   = fd;
    m_socketPath = std::move(socketPath);
    return {};
}

void AgentGateway::stop() noexcept {
    for (auto& client : m_clients) {
        if (client.fd >= 0) {
            if (m_onClientRemoved) {
                m_onClientRemoved(client.fd);
            }
            ::close(client.fd);
            client.fd = -1;
        }
    }
    m_clients.clear();

    if (m_listenFd >= 0) {
        ::close(m_listenFd);
        m_listenFd = -1;
    }

    if (!m_socketPath.empty()) {
        ::unlink(m_socketPath.c_str());
        m_socketPath.clear();
    }
}

void AgentGateway::acceptPendingClients() {
    if (m_listenFd < 0) {
        return;
    }

    while (true) {
        const int clientFd = ::accept(m_listenFd, nullptr, nullptr);
        if (clientFd < 0) {
            if (errno == EINTR) {
                continue;
            }
            // EAGAIN / EWOULDBLOCK or transient accept error: stop draining.
            break;
        }

        if (m_clients.size() >= kMaxClients || !setNonBlockingCloexec(clientFd)) {
            sendReply(clientFd, false, "too many connected clients");
            ::close(clientFd);
            continue;
        }

        m_clients.push_back(ClientConn{.fd = clientFd, .readBuf = {}});
        if (m_onClientAdded) {
            m_onClientAdded(clientFd);
        }
    }
}

void AgentGateway::readClient(
    ClientConn& client, std::vector<GatewayCommand>& outCommands, bool& disconnected) {
    disconnected = false;
    char buf[4096];

    while (true) {
        const ssize_t n = ::recv(client.fd, buf, sizeof(buf), 0);
        if (n > 0) {
            client.readBuf.append(buf, static_cast<std::size_t>(n));
            if (client.readBuf.size() > kMaxLineBytes) {
                sendReply(client.fd, false, "line exceeds maximum allowed size");
                disconnected = true;
                return;
            }
        } else if (n == 0) {
            disconnected = true;
            break;
        } else {
            if (errno == EINTR) {
                continue;
            }
            if (errno == EAGAIN || errno == EWOULDBLOCK) {
                break;
            }
            disconnected = true;
            break;
        }
    }

    std::size_t start = 0;
    while (true) {
        const std::size_t nl = client.readBuf.find('\n', start);
        if (nl == std::string::npos) {
            break;
        }
        std::string_view line(client.readBuf.data() + start, nl - start);
        start = nl + 1;

        while (!line.empty() && (line.back() == '\r' || line.back() == ' ' || line.back() == '\t')) {
            line.remove_suffix(1);
        }
        while (!line.empty() && (line.front() == ' ' || line.front() == '\t')) {
            line.remove_prefix(1);
        }
        if (line.empty()) {
            continue;
        }

        auto parsed = parseGatewayCommandJson(line);
        if (parsed) {
            outCommands.push_back(std::move(*parsed));
            sendReply(client.fd, true, "accepted");
        } else {
            sendReply(client.fd, false, "invalid json: " + parsed.error());
        }
    }

    if (start > 0) {
        client.readBuf.erase(0, start);
    }
}

void AgentGateway::sendReply(int fd, bool ok, std::string_view message) {
    const std::string payload = formatGatewayReplyJson(ok, message);
    std::size_t       sent    = 0;
    while (sent < payload.size()) {
        const ssize_t n = ::send(fd, payload.data() + sent, payload.size() - sent, MSG_NOSIGNAL);
        if (n > 0) {
            sent += static_cast<std::size_t>(n);
        } else if (n < 0 && errno == EINTR) {
            continue;
        } else {
            break;
        }
    }
}

std::vector<GatewayCommand> AgentGateway::pollCommands() {
    std::vector<GatewayCommand> commands;
    if (m_listenFd < 0) {
        return commands;
    }

    acceptPendingClients();

    for (auto it = m_clients.begin(); it != m_clients.end();) {
        bool disconnected = false;
        readClient(*it, commands, disconnected);
        if (disconnected) {
            if (it->fd >= 0) {
                if (m_onClientRemoved) {
                    m_onClientRemoved(it->fd);
                }
                ::close(it->fd);
            }
            it = m_clients.erase(it);
        } else {
            ++it;
        }
    }

    return commands;
}

} // namespace duopointer
