#include "gateway.hpp"
#include "overlay.hpp"

#include <cassert>
#include <cmath>
#include <cstring>
#include <iostream>
#include <set>
#include <string>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

namespace {

using namespace duopointer;

bool approxEq(double a, double b, double eps = 1e-6) {
    return std::abs(a - b) <= eps;
}

void testHexColorParsing() {
    assert(parseHexColor("#3b82f6") == 0x3b82f6U);
    assert(parseHexColor("10b981") == 0x10b981U);
    assert(parseHexColor("#FFFFFF") == 0xFFFFFFU);
    assert(parseHexColor("#000000") == 0x000000U);
    // Malformed values fall back to default blue
    assert(parseHexColor("#123") == kDefaultColorRgb);
    assert(parseHexColor("zzzzzz") == kDefaultColorRgb);
    assert(parseHexColor("") == kDefaultColorRgb);

    const auto rgba = ColorRGBA::fromRgb24(0xFF8000U, 0.5f);
    assert(approxEq(rgba.r, 1.0, 1e-3));
    assert(approxEq(rgba.g, 128.0 / 255.0, 1e-3));
    assert(approxEq(rgba.b, 0.0, 1e-3));
    assert(approxEq(rgba.a, 0.5, 1e-3));
}

void testJsonParserValidCommands() {
    // create_agent with defaults
    {
        auto res = parseGatewayCommandJson(R"({"cmd":"create_agent","id":1,"name":"AI 01"})");
        assert(res.has_value());
        const auto* cmd = std::get_if<CreateAgentCmd>(&*res);
        assert(cmd != nullptr);
        assert(cmd->id == 1);
        assert(cmd->name == "AI 01");
        assert(cmd->color == "#3b82f6");
        assert(approxEq(cmd->x, kDefaultPos));
        assert(approxEq(cmd->y, kDefaultPos));
    }

    // create_agent with all fields & escaped characters
    {
        auto res = parseGatewayCommandJson(
            R"({"cmd":"create_agent","id":2,"name":"AI \"02\"","color":"#10b981","x":123.5,"y":456.25})");
        assert(res.has_value());
        const auto* cmd = std::get_if<CreateAgentCmd>(&*res);
        assert(cmd != nullptr);
        assert(cmd->id == 2);
        assert(cmd->name == "AI \"02\"");
        assert(cmd->color == "#10b981");
        assert(approxEq(cmd->x, 123.5));
        assert(approxEq(cmd->y, 456.25));
    }

    // move
    {
        auto res = parseGatewayCommandJson(R"({"cmd":"move","id":2,"x":-10.5,"y":999.0})");
        assert(res.has_value());
        const auto* cmd = std::get_if<MoveCmd>(&*res);
        assert(cmd != nullptr);
        assert(cmd->id == 2);
        assert(approxEq(cmd->x, -10.5));
        assert(approxEq(cmd->y, 999.0));
    }

    // button (left, right, middle)
    {
        auto res = parseGatewayCommandJson(R"({"cmd":"button","id":1,"button":"right","pressed":true})");
        assert(res.has_value());
        const auto* cmd = std::get_if<ButtonCmd>(&*res);
        assert(cmd != nullptr);
        assert(cmd->id == 1);
        assert(cmd->button == MouseButton::Right);
        assert(cmd->pressed == true);
    }

    // scroll with default dx
    {
        auto res = parseGatewayCommandJson(R"({"cmd":"scroll","id":1,"dy":-15.5})");
        assert(res.has_value());
        const auto* cmd = std::get_if<ScrollCmd>(&*res);
        assert(cmd != nullptr);
        assert(cmd->id == 1);
        assert(approxEq(cmd->dx, 0.0));
        assert(approxEq(cmd->dy, -15.5));
    }

    // key
    {
        auto res = parseGatewayCommandJson(R"({"cmd":"key","id":1,"keycode":28,"pressed":false})");
        assert(res.has_value());
        const auto* cmd = std::get_if<KeyCmd>(&*res);
        assert(cmd != nullptr);
        assert(cmd->id == 1);
        assert(cmd->keycode == 28);
        assert(cmd->pressed == false);
    }

    // remove_agent
    {
        auto res = parseGatewayCommandJson(R"({"cmd":"remove_agent","id":1})");
        assert(res.has_value());
        const auto* cmd = std::get_if<RemoveAgentCmd>(&*res);
        assert(cmd != nullptr);
        assert(cmd->id == 1);
    }

    // list_state
    {
        auto res = parseGatewayCommandJson(R"({"cmd":"list_state"})");
        assert(res.has_value());
        assert(std::holds_alternative<ListStateCmd>(*res));
    }
}

void testJsonParserRejectsInvalid() {
    assert(!parseGatewayCommandJson("").has_value());
    assert(!parseGatewayCommandJson("not json").has_value());
    assert(!parseGatewayCommandJson(R"({"cmd":"unknown"})").has_value());
    assert(!parseGatewayCommandJson(R"({"cmd":"move","id":1,"x":10})").has_value());             // missing y
    assert(!parseGatewayCommandJson(R"({"cmd":"move","id":-1,"x":10,"y":20})").has_value());    // negative id
    assert(!parseGatewayCommandJson(R"({"cmd":"move","id":1.5,"x":10,"y":20})").has_value());   // float id
    assert(!parseGatewayCommandJson(R"({"cmd":"button","id":1,"button":"extra","pressed":true})").has_value());
    assert(!parseGatewayCommandJson(R"({"cmd":"key","id":1,"keycode":28,"pressed":"yes"})").has_value());
    assert(!parseGatewayCommandJson(R"({"cmd":"remove_agent","id":1} trailing)").has_value());
}

void testCursorManagerStateAndRender() {
    CursorManager mgr;
    assert(mgr.count() == 0);
    assert(mgr.totalDamageBox().empty());

    // Create 6 concurrent agents
    for (uint32_t i = 1; i <= 6; ++i) {
        auto act = mgr.applyCommand(CreateAgentCmd{
            .id    = i,
            .name  = "AI 0" + std::to_string(i),
            .color = "#10b981",
            .x     = 100.0 * static_cast<double>(i),
            .y     = 50.0 * static_cast<double>(i),
        });
        assert(act.has_value());
        assert(act->kind == DispatchKind::PointerMotion);
        assert(act->agentId == i);
    }
    assert(mgr.count() == 6);

    // Move agent 1 more than kTrailLength times and verify trail cap
    for (int step = 0; step < 40; ++step) {
        auto act = mgr.applyCommand(MoveCmd{
            .id = 1,
            .x  = 100.0 + static_cast<double>(step) * 5.0,
            .y  = 200.0 + static_cast<double>(step) * 2.0,
        });
        assert(act.has_value());
        assert(act->kind == DispatchKind::PointerMotion);
    }
    const auto* c1 = mgr.find(1);
    assert(c1 != nullptr);
    assert(c1->trail.size() == kTrailLength);
    assert(approxEq(c1->x, 100.0 + 39.0 * 5.0));

    // Button press -> BTN_LEFT
    auto btnAct = mgr.applyCommand(ButtonCmd{.id = 1, .button = MouseButton::Left, .pressed = true});
    assert(btnAct.has_value());
    assert(btnAct->kind == DispatchKind::PointerButton);
    assert(btnAct->code == kBtnLeft);
    assert(btnAct->pressed == true);
    assert(mgr.find(1)->leftDown == true);

    // Scroll action
    auto scrollAct = mgr.applyCommand(ScrollCmd{.id = 2, .dx = 1.5, .dy = -10.0});
    assert(scrollAct.has_value());
    assert(scrollAct->kind == DispatchKind::PointerAxis);
    assert(approxEq(scrollAct->dx, 1.5));
    assert(approxEq(scrollAct->dy, -10.0));

    // Key action
    auto keyAct = mgr.applyCommand(KeyCmd{.id = 3, .keycode = 28, .pressed = true});
    assert(keyAct.has_value());
    assert(keyAct->kind == DispatchKind::KeyboardKey);
    assert(keyAct->code == 28);
    assert(keyAct->pressed == true);

    // Render snapshot & damage box
    const auto snapshot = mgr.buildRenderSnapshot(OverlayConfig{.showTrails = true, .showBadges = true, .cursorScale = 1.0});
    assert(snapshot.size() == 6);
    assert(snapshot[0].id == 1);
    assert(snapshot[0].anyButtonDown == true);
    assert(snapshot[0].trailDots.size() == kTrailLength);
    assert(!snapshot[0].badgeRect.empty());

    const auto dmg = mgr.totalDamageBox(1.0);
    assert(!dmg.empty());
    assert(dmg.w > 400.0);

    // Remove agent 1
    assert(!mgr.applyCommand(RemoveAgentCmd{.id = 1}).has_value());
    assert(mgr.count() == 5);
    assert(mgr.find(1) == nullptr);

    // Operations on removed agent are safely ignored
    assert(!mgr.applyCommand(MoveCmd{.id = 1, .x = 0.0, .y = 0.0}).has_value());

    mgr.clear();
    assert(mgr.count() == 0);
}

int connectClient(const std::string& path) {
    const int fd = ::socket(AF_UNIX, SOCK_STREAM, 0);
    assert(fd >= 0);

    sockaddr_un addr{};
    addr.sun_family = AF_UNIX;
    std::memcpy(addr.sun_path, path.c_str(), path.size() + 1);

    const int rc = ::connect(fd, reinterpret_cast<const sockaddr*>(&addr), sizeof(addr));
    assert(rc == 0);
    return fd;
}

std::string readReplyLine(int fd) {
    std::string out;
    char        ch = 0;
    while (true) {
        const ssize_t n = ::recv(fd, &ch, 1, 0);
        assert(n == 1);
        out.push_back(ch);
        if (ch == '\n') {
            break;
        }
    }
    return out;
}

void testUnixSocketGatewayIntegration() {
    const std::string sockPath = "/tmp/duopointer-hyprland-test-" + std::to_string(::getpid()) + ".sock";

    AgentGateway   gw;
    std::set<int>  watchedFds;
    int            addedCount   = 0;
    int            removedCount = 0;
    gw.setClientFdCallbacks(
        [&](int fd) {
            assert(fd >= 0);
            assert(watchedFds.insert(fd).second);
            ++addedCount;
        },
        [&](int fd) {
            assert(watchedFds.erase(fd) == 1);
            ++removedCount;
        });

    auto started = gw.start(sockPath);
    assert(started.has_value());
    assert(gw.isRunning());
    assert(gw.listenFd() >= 0);

    // Verify 0600 permissions
    struct stat st{};
    assert(::stat(sockPath.c_str(), &st) == 0);
    assert((st.st_mode & 0777) == 0600);

    // Connect two clients concurrently
    const int c1 = connectClient(sockPath);
    const int c2 = connectClient(sockPath);

    // Send a partial line on c1, and a full valid + invalid batch on c2
    const std::string part1 = R"({"cmd":"create_agent","id":1,)";
    const std::string part2 = R"("name":"AI 01","x":150,"y":250})" "\n";
    assert(::send(c1, part1.data(), part1.size(), 0) == static_cast<ssize_t>(part1.size()));

    const std::string batch2 =
        R"({"cmd":"move","id":1,"x":300,"y":400})" "\n"
        R"({"cmd":"bogus"})" "\n";
    assert(::send(c2, batch2.data(), batch2.size(), 0) == static_cast<ssize_t>(batch2.size()));

    // First poll: c1's line is incomplete, c2 yields 1 valid command + 1 error reply
    auto cmds1 = gw.pollCommands();
    assert(cmds1.size() == 1);
    assert(std::holds_alternative<MoveCmd>(cmds1[0]));
    assert(gw.clientCount() == 2);
    assert(addedCount == 2);
    assert(watchedFds.size() == 2);

    const std::string r2a = readReplyLine(c2);
    const std::string r2b = readReplyLine(c2);
    assert(r2a.find("\"ok\":true") != std::string::npos);
    assert(r2b.find("\"ok\":false") != std::string::npos);

    // Finish c1's partial line
    assert(::send(c1, part2.data(), part2.size(), 0) == static_cast<ssize_t>(part2.size()));
    auto cmds2 = gw.pollCommands();
    assert(cmds2.size() == 1);
    assert(std::holds_alternative<CreateAgentCmd>(cmds2[0]));

    const std::string r1 = readReplyLine(c1);
    assert(r1.find("\"ok\":true") != std::string::npos);

    ::close(c1);
    ::close(c2);

    // Poll once more to reap disconnected clients
    auto cmds3 = gw.pollCommands();
    assert(cmds3.empty());
    assert(gw.clientCount() == 0);
    assert(removedCount == 2);
    assert(watchedFds.empty());

    // Also verify stop() invokes onClientRemoved for still-connected clients
    const int c3 = connectClient(sockPath);
    (void)gw.pollCommands();
    assert(addedCount == 3);
    assert(watchedFds.size() == 1);

    gw.stop();
    assert(!gw.isRunning());
    assert(removedCount == 3);
    assert(watchedFds.empty());
    ::close(c3);
    assert(::stat(sockPath.c_str(), &st) != 0); // Socket unlinked cleanly
}

} // namespace

int main() {
    testHexColorParsing();
    testJsonParserValidCommands();
    testJsonParserRejectsInvalid();
    testCursorManagerStateAndRender();
    testUnixSocketGatewayIntegration();

    std::cout << "All DuoPointer Hyprland plugin C++23 unit tests passed.\n";
    return 0;
}
