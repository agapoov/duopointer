#pragma once

#include <cstddef>
#include <cstdint>
#include <expected>
#include <functional>
#include <string>
#include <string_view>
#include <variant>
#include <vector>

namespace duopointer {

inline constexpr const char* kDefaultSocketPath = "/tmp/duopointer-hyprland.sock";
inline constexpr uint32_t    kDefaultColorRgb   = 0x3b82f6U;
inline constexpr double      kDefaultPos        = 200.0;
inline constexpr std::size_t kMaxLineBytes      = 16U * 1024U;
inline constexpr std::size_t kMaxClients        = 64U;

struct CreateAgentCmd {
    uint32_t    id    = 0;
    std::string name;
    std::string color = "#3b82f6";
    double      x     = kDefaultPos;
    double      y     = kDefaultPos;
};

struct RemoveAgentCmd {
    uint32_t id = 0;
};

struct MoveCmd {
    uint32_t id = 0;
    double   x  = 0.0;
    double   y  = 0.0;
};

enum class MouseButton : uint8_t {
    Left,
    Right,
    Middle,
};

struct ButtonCmd {
    uint32_t    id      = 0;
    MouseButton button  = MouseButton::Left;
    bool        pressed = false;
};

struct ScrollCmd {
    uint32_t id = 0;
    double   dx = 0.0;
    double   dy = 0.0;
};

struct KeyCmd {
    uint32_t id      = 0;
    uint32_t keycode = 0;
    bool     pressed = false;
};

struct ListStateCmd {};

using GatewayCommand = std::variant<
    CreateAgentCmd,
    RemoveAgentCmd,
    MoveCmd,
    ButtonCmd,
    ScrollCmd,
    KeyCmd,
    ListStateCmd>;

/// Parse a `#RRGGBB` or `RRGGBB` hex string into 0x00RRGGBB.
/// Falls back to `kDefaultColorRgb` if malformed.
uint32_t parseHexColor(std::string_view hex) noexcept;

/// Parse a single newline-stripped JSON command line into a typed GatewayCommand.
std::expected<GatewayCommand, std::string> parseGatewayCommandJson(std::string_view line);

/// Format a JSON reply line (`{"ok":...,"message":"..."}\n`).
std::string formatGatewayReplyJson(bool ok, std::string_view message);

/// Non-blocking Unix domain socket server for DuoPointer's Agent Input Gateway.
/// Designed to integrate directly into Hyprland's wl_event_loop without spawning threads.
class AgentGateway {
  public:
    AgentGateway() = default;
    ~AgentGateway();

    AgentGateway(const AgentGateway&)            = delete;
    AgentGateway& operator=(const AgentGateway&) = delete;
    AgentGateway(AgentGateway&&)                 = delete;
    AgentGateway& operator=(AgentGateway&&)      = delete;

    /// Register optional lifecycle hooks for accepted client FDs (e.g. wl_event_loop_add_fd).
    /// `onClientRemoved` is always invoked BEFORE `close(fd)` so event-loop sources are removed safely.
    void setClientFdCallbacks(std::function<void(int)> onAdded, std::function<void(int)> onRemoved);

    /// Bind and listen on `socketPath` with mode 0600 and O_NONBLOCK.
    std::expected<void, std::string> start(std::string socketPath = kDefaultSocketPath);

    /// Close all client sockets, close the listener, and unlink the socket path.
    void stop() noexcept;

    /// Accept any pending clients and drain all complete newline-delimited JSON commands.
    /// Sends `{"ok":true,"message":"accepted"}` or `{"ok":false,"message":"..."}` to clients.
    std::vector<GatewayCommand> pollCommands();

    [[nodiscard]] bool               isRunning() const noexcept { return m_listenFd >= 0; }
    [[nodiscard]] int                listenFd() const noexcept { return m_listenFd; }
    [[nodiscard]] const std::string& socketPath() const noexcept { return m_socketPath; }
    [[nodiscard]] std::size_t        clientCount() const noexcept { return m_clients.size(); }

  private:
    struct ClientConn {
        int         fd = -1;
        std::string readBuf;
    };

    void acceptPendingClients();
    void readClient(ClientConn& client, std::vector<GatewayCommand>& outCommands, bool& disconnected);
    static void sendReply(int fd, bool ok, std::string_view message);

    int                      m_listenFd = -1;
    std::string              m_socketPath;
    std::vector<ClientConn>  m_clients;
    std::function<void(int)> m_onClientAdded;
    std::function<void(int)> m_onClientRemoved;
};

} // namespace duopointer
