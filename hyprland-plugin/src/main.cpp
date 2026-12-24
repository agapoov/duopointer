#include "gateway.hpp"
#include "overlay.hpp"

#include <any>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <memory>
#include <stdexcept>
#include <string>
#include <unordered_map>

#include <wayland-server-core.h>

#include <hyprland/src/Compositor.hpp>
#include <hyprland/src/config/ConfigValue.hpp>
#include <hyprland/src/desktop/Window.hpp>
#include <hyprland/src/helpers/Color.hpp>
#include <hyprland/src/helpers/Monitor.hpp>
#include <hyprland/src/managers/SeatManager.hpp>
#include <hyprland/src/managers/input/InputManager.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/render/OpenGL.hpp>
#include <hyprland/src/render/Renderer.hpp>

inline HANDLE PHANDLE = nullptr;

namespace {

struct PluginState {
    duopointer::AgentGateway                  gateway;
    duopointer::CursorManager                 cursors;
    wl_event_source*                          socketEventSource = nullptr;
    std::unordered_map<int, wl_event_source*> clientEventSources;
    SP<HOOK_CALLBACK_FN>                      renderHook;
};

std::unique_ptr<PluginState> g_state;

uint32_t nowMillis() noexcept {
    using namespace std::chrono;
    const auto ms = duration_cast<milliseconds>(steady_clock::now().time_since_epoch()).count();
    return static_cast<uint32_t>(ms & 0xFFFF'FFFFU);
}

duopointer::OverlayConfig readOverlayConfig() {
    duopointer::OverlayConfig cfg{};

    if (auto* const v = HyprlandAPI::getConfigValue(PHANDLE, "plugin:duopointer:show_trails")) {
        auto* const pShowTrails = (Hyprlang::INT* const*)v->getDataStaticPtr();
        if (pShowTrails && *pShowTrails) {
            cfg.showTrails = (**pShowTrails != 0);
        }
    }
    if (auto* const v = HyprlandAPI::getConfigValue(PHANDLE, "plugin:duopointer:show_badges")) {
        auto* const pShowBadges = (Hyprlang::INT* const*)v->getDataStaticPtr();
        if (pShowBadges && *pShowBadges) {
            cfg.showBadges = (**pShowBadges != 0);
        }
    }
    if (auto* const v = HyprlandAPI::getConfigValue(PHANDLE, "plugin:duopointer:cursor_scale")) {
        auto* const pCursorScale = (Hyprlang::FLOAT* const*)v->getDataStaticPtr();
        if (pCursorScale && *pCursorScale) {
            cfg.cursorScale = static_cast<double>(**pCursorScale);
        }
    }
    return cfg;
}

void damageMonitorForRect(const duopointer::DamageRect& rect) {
    if (rect.empty() || !g_pHyprRenderer) {
        return;
    }
    CBox box{rect.x, rect.y, rect.w, rect.h};
    g_pHyprRenderer->damageBox(box);
}

void dispatchActionToCompositor(const duopointer::InputDispatchAction& action) {
    if (!g_pCompositor || !g_pSeatManager) {
        return;
    }

    const Vector2D globalPos{action.x, action.y};
    const auto     window = g_pCompositor->vectorToWindowUnified(globalPos, RESERVED_EXTENTS | INPUT_EXTENTS | ALLOW_FLOATING);

    switch (action.kind) {
        case duopointer::DispatchKind::PointerMotion: {
            if (window && window->wlSurface() && window->wlSurface()->resource()) {
                const Vector2D local = globalPos - window->m_realPosition->value();
                g_pSeatManager->setPointerFocus(window->wlSurface()->resource(), local);
                g_pSeatManager->sendPointerMotion(nowMillis(), local);
                g_pSeatManager->sendPointerFrame();
            }
            break;
        }
        case duopointer::DispatchKind::PointerButton: {
            if (window && window->wlSurface() && window->wlSurface()->resource()) {
                const Vector2D local = globalPos - window->m_realPosition->value();
                g_pSeatManager->setPointerFocus(window->wlSurface()->resource(), local);
                g_pSeatManager->sendPointerButton(
                    nowMillis(),
                    action.code,
                    action.pressed ? WL_POINTER_BUTTON_STATE_PRESSED : WL_POINTER_BUTTON_STATE_RELEASED);
                g_pSeatManager->sendPointerFrame();
            }
            break;
        }
        case duopointer::DispatchKind::PointerAxis: {
            if (window && window->wlSurface() && window->wlSurface()->resource()) {
                const Vector2D local = globalPos - window->m_realPosition->value();
                g_pSeatManager->setPointerFocus(window->wlSurface()->resource(), local);
                if (std::abs(action.dy) > 1e-6) {
                    g_pSeatManager->sendPointerAxis(
                        nowMillis(),
                        WL_POINTER_AXIS_VERTICAL_SCROLL,
                        action.dy,
                        static_cast<int32_t>(std::lround(action.dy)),
                        WL_POINTER_AXIS_RELATIVE_DIRECTION_IDENTICAL);
                }
                if (std::abs(action.dx) > 1e-6) {
                    g_pSeatManager->sendPointerAxis(
                        nowMillis(),
                        WL_POINTER_AXIS_HORIZONTAL_SCROLL,
                        action.dx,
                        static_cast<int32_t>(std::lround(action.dx)),
                        WL_POINTER_AXIS_RELATIVE_DIRECTION_IDENTICAL);
                }
                g_pSeatManager->sendPointerFrame();
            }
            break;
        }
        case duopointer::DispatchKind::KeyboardKey: {
            if (window && window->wlSurface() && window->wlSurface()->resource()) {
                g_pSeatManager->setKeyboardFocus(window->wlSurface()->resource());
                g_pSeatManager->sendKeyboardKey(nowMillis(), action.code, action.pressed ? 1U : 0U);
            }
            break;
        }
    }
}

void processGatewayEvents() {
    if (!g_state || !g_state->gateway.isRunning()) {
        return;
    }

    const auto cfg         = readOverlayConfig();
    const auto prevDamage  = g_state->cursors.totalDamageBox(cfg.cursorScale);
    const auto commands    = g_state->gateway.pollCommands();
    if (commands.empty()) {
        return;
    }

    for (const auto& cmd : commands) {
        if (const auto action = g_state->cursors.applyCommand(cmd)) {
            dispatchActionToCompositor(*action);
        }
    }

    auto dirty = prevDamage;
    dirty.expandToInclude(g_state->cursors.totalDamageBox(cfg.cursorScale));
    damageMonitorForRect(dirty);
}

int onGatewayReadable(int /*fd*/, uint32_t /*mask*/, void* /*data*/) {
    processGatewayEvents();
    return 0;
}

void renderVirtualCursors(eRenderStage stage) {
    if (stage != RENDER_POST_WINDOWS || !g_state || !g_pHyprOpenGL) {
        return;
    }

    processGatewayEvents();

    const auto monitor = g_pHyprOpenGL->m_renderData.pMonitor.lock();
    if (!monitor) {
        return;
    }

    const auto cfg      = readOverlayConfig();
    const auto snapshot = g_state->cursors.buildRenderSnapshot(cfg);
    if (snapshot.empty()) {
        return;
    }

    const Vector2D monPos   = monitor->m_position;
    const float    monScale = monitor->m_scale;

    auto toMonitorBox = [&](double gx, double gy, double gw, double gh) {
        CBox b{
            (gx - monPos.x) * monScale,
            (gy - monPos.y) * monScale,
            gw * monScale,
            gh * monScale,
        };
        return b;
    };

    for (const auto& item : snapshot) {
        // 1. Render fading motion trail dots
        for (const auto& dot : item.trailDots) {
            const double d = static_cast<double>(dot.radius) * 2.0;
            CBox         dotBox = toMonitorBox(dot.pos.x - dot.radius, dot.pos.y - dot.radius, d, d);
            CHyprColor   col{dot.color.r, dot.color.g, dot.color.b, dot.color.a};
            g_pHyprOpenGL->renderRect(dotBox, col, static_cast<int>(std::lround(dot.radius * monScale)));
        }

        // 2. Render cursor body (outer white border + colored inner pointer + press ring)
        const double sz = item.cursorSize;
        if (item.anyButtonDown) {
            CBox       ringBox = toMonitorBox(item.tip.x - 5.0, item.tip.y - 5.0, 10.0, 10.0);
            CHyprColor ringCol{item.fillColor.r, item.fillColor.g, item.fillColor.b, 0.55f};
            g_pHyprOpenGL->renderRect(ringBox, ringCol, static_cast<int>(std::lround(5.0 * monScale)));
        }

        CBox       outlineBox = toMonitorBox(item.tip.x - 1.0, item.tip.y - 1.0, sz * 0.65 + 2.0, sz + 2.0);
        CHyprColor outlineCol{item.outlineColor.r, item.outlineColor.g, item.outlineColor.b, item.outlineColor.a};
        g_pHyprOpenGL->renderRect(outlineBox, outlineCol, static_cast<int>(std::lround(3.0 * monScale)));

        CBox       bodyBox = toMonitorBox(item.tip.x, item.tip.y, sz * 0.65, sz);
        CHyprColor fillCol{item.fillColor.r, item.fillColor.g, item.fillColor.b, item.fillColor.a};
        g_pHyprOpenGL->renderRect(bodyBox, fillCol, static_cast<int>(std::lround(2.0 * monScale)));

        // 3. Render agent badge pill next to the cursor tip
        if (!item.badgeRect.empty()) {
            CBox       badgeBox = toMonitorBox(item.badgeRect.x, item.badgeRect.y, item.badgeRect.w, item.badgeRect.h);
            CHyprColor badgeBg{item.fillColor.r, item.fillColor.g, item.fillColor.b, 0.88f};
            g_pHyprOpenGL->renderRect(badgeBox, badgeBg, static_cast<int>(std::lround(4.0 * monScale)));
        }
    }
}

SDispatchResult onDispatchClear(std::string /*args*/) {
    if (g_state) {
        const auto cfg   = readOverlayConfig();
        const auto dirty = g_state->cursors.totalDamageBox(cfg.cursorScale);
        g_state->cursors.clear();
        damageMonitorForRect(dirty);
    }
    return {};
}

SDispatchResult onDispatchStatus(std::string /*args*/) {
    if (!g_state) {
        return {};
    }
    const std::string msg =
        "[duopointer] active agents: " + std::to_string(g_state->cursors.count()) +
        " | socket: " + g_state->gateway.socketPath();
    HyprlandAPI::addNotification(PHANDLE, msg, CHyprColor{0.23f, 0.51f, 0.96f, 1.0f}, 3500);
    return {};
}

} // namespace

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;

    const std::string hash = __hyprland_api_get_hash();
    if (hash != GIT_COMMIT_HASH) {
        HyprlandAPI::addNotification(
            PHANDLE,
            "[duopointer] Mismatched Hyprland headers! Rebuild against the running Hyprland version.",
            CHyprColor{1.0f, 0.2f, 0.2f, 1.0f},
            5000);
        throw std::runtime_error("[duopointer] Hyprland ABI version mismatch");
    }

    HyprlandAPI::addConfigValue(PHANDLE, "plugin:duopointer:socket_path", Hyprlang::STRING{duopointer::kDefaultSocketPath});
    HyprlandAPI::addConfigValue(PHANDLE, "plugin:duopointer:show_trails", Hyprlang::INT{1});
    HyprlandAPI::addConfigValue(PHANDLE, "plugin:duopointer:show_badges", Hyprlang::INT{1});
    HyprlandAPI::addConfigValue(PHANDLE, "plugin:duopointer:cursor_scale", Hyprlang::FLOAT{1.0f});

    g_state = std::make_unique<PluginState>();

    std::string socketPath = duopointer::kDefaultSocketPath;
    if (auto* const val = HyprlandAPI::getConfigValue(PHANDLE, "plugin:duopointer:socket_path")) {
        auto* const pStr = (Hyprlang::STRING const*)val->getDataStaticPtr();
        if (pStr && *pStr && (*pStr)[0] != '\0') {
            socketPath = *pStr;
        }
    }

    g_state->gateway.setClientFdCallbacks(
        [](int clientFd) {
            if (!g_state || !g_pCompositor || !g_pCompositor->m_wlEventLoop) {
                return;
            }
            if (auto* src = wl_event_loop_add_fd(
                    g_pCompositor->m_wlEventLoop,
                    clientFd,
                    WL_EVENT_READABLE | WL_EVENT_HANGUP | WL_EVENT_ERROR,
                    onGatewayReadable,
                    nullptr)) {
                g_state->clientEventSources.insert_or_assign(clientFd, src);
            }
        },
        [](int clientFd) {
            if (!g_state) {
                return;
            }
            if (const auto it = g_state->clientEventSources.find(clientFd);
                it != g_state->clientEventSources.end()) {
                if (it->second) {
                    wl_event_source_remove(it->second);
                }
                g_state->clientEventSources.erase(it);
            }
        });

    auto started = g_state->gateway.start(socketPath);
    if (!started) {
        HyprlandAPI::addNotification(
            PHANDLE,
            "[duopointer] Failed to start gateway socket: " + started.error(),
            CHyprColor{1.0f, 0.2f, 0.2f, 1.0f},
            5000);
        g_state.reset();
        throw std::runtime_error("[duopointer] " + started.error());
    }

    if (g_pCompositor && g_pCompositor->m_wlEventLoop) {
        g_state->socketEventSource = wl_event_loop_add_fd(
            g_pCompositor->m_wlEventLoop,
            g_state->gateway.listenFd(),
            WL_EVENT_READABLE,
            onGatewayReadable,
            nullptr);
    }

    g_state->renderHook = HyprlandAPI::registerCallbackDynamic(
        PHANDLE,
        "render",
        [](void* /*self*/, SCallbackInfo& /*info*/, std::any data) {
            renderVirtualCursors(std::any_cast<eRenderStage>(data));
        });

    HyprlandAPI::addDispatcherV2(PHANDLE, "duopointer:clear", onDispatchClear);
    HyprlandAPI::addDispatcherV2(PHANDLE, "duopointer:status", onDispatchStatus);

    HyprlandAPI::addNotification(
        PHANDLE,
        "[duopointer] Multi-agent gateway active on " + g_state->gateway.socketPath(),
        CHyprColor{0.06f, 0.72f, 0.50f, 1.0f},
        3000);

    return {
        "duopointer",
        "Multi-agent N-cursor virtual input gateway and overlay",
        "Aleksandra Seredkina",
        "0.1.0",
    };
}

APICALL EXPORT void PLUGIN_EXIT() {
    if (!g_state) {
        return;
    }

    if (g_state->socketEventSource) {
        wl_event_source_remove(g_state->socketEventSource);
        g_state->socketEventSource = nullptr;
    }

    g_state->renderHook.reset();
    // stop() invokes onClientRemoved for every connected client before closing its FD.
    g_state->gateway.stop();
    for (auto& [_, src] : g_state->clientEventSources) {
        if (src) {
            wl_event_source_remove(src);
        }
    }
    g_state->clientEventSources.clear();
    g_state->cursors.clear();
    g_state.reset();
}
