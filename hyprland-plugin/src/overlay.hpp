#pragma once

#include "gateway.hpp"

#include <cstddef>
#include <cstdint>
#include <deque>
#include <map>
#include <optional>
#include <string>
#include <vector>

namespace duopointer {

inline constexpr std::size_t kTrailLength = 24;

// Standard Linux input-event-codes.h mouse button constants
inline constexpr uint32_t kBtnLeft   = 0x110; // BTN_LEFT
inline constexpr uint32_t kBtnRight  = 0x111; // BTN_RIGHT
inline constexpr uint32_t kBtnMiddle = 0x112; // BTN_MIDDLE

struct Vec2 {
    double x = 0.0;
    double y = 0.0;
};

struct ColorRGBA {
    float r = 0.0f;
    float g = 0.0f;
    float b = 0.0f;
    float a = 1.0f;

    static ColorRGBA fromRgb24(uint32_t rgb, float alpha = 1.0f) noexcept;
};

struct DamageRect {
    double x = 0.0;
    double y = 0.0;
    double w = 0.0;
    double h = 0.0;

    [[nodiscard]] bool empty() const noexcept { return w <= 0.0 || h <= 0.0; }
    void               expandToInclude(const DamageRect& other) noexcept;
};

struct AgentCursor {
    uint32_t         id         = 0;
    std::string      name;
    uint32_t         colorRgb   = kDefaultColorRgb; // 0x00RRGGBB
    double           x          = kDefaultPos;
    double           y          = kDefaultPos;
    bool             leftDown   = false;
    bool             rightDown  = false;
    bool             middleDown = false;
    std::deque<Vec2> trail;

    void pushTrail(double px, double py);
};

enum class DispatchKind : uint8_t {
    PointerMotion,
    PointerButton,
    PointerAxis,
    KeyboardKey,
};

struct InputDispatchAction {
    DispatchKind kind    = DispatchKind::PointerMotion;
    uint32_t     agentId = 0;
    double       x       = 0.0;
    double       y       = 0.0;
    double       dx      = 0.0;
    double       dy      = 0.0;
    uint32_t     code    = 0; // Linux evdev button or keycode
    bool         pressed = false;
};

struct TrailDot {
    Vec2      pos;
    float     radius = 2.0f;
    ColorRGBA color;
};

struct CursorRenderItem {
    uint32_t              id = 0;
    std::string           name;
    Vec2                  tip;
    ColorRGBA             fillColor;
    ColorRGBA             outlineColor;
    bool                  anyButtonDown = false;
    double                cursorSize    = 20.0;
    DamageRect            badgeRect;
    std::vector<TrailDot> trailDots;
};

struct OverlayConfig {
    bool   showTrails  = true;
    bool   showBadges  = true;
    double cursorScale = 1.0;
};

/// Manages N concurrent virtual agent cursors, computes damage regions,
/// and translates gateway commands into compositor input dispatch actions.
class CursorManager {
  public:
    /// Apply a parsed gateway command, updating cursor state and returning
    /// an optional compositor input action to dispatch.
    std::optional<InputDispatchAction> applyCommand(const GatewayCommand& cmd);

    /// Remove all virtual agent cursors.
    void clear();

    [[nodiscard]] std::size_t        count() const noexcept { return m_cursors.size(); }
    [[nodiscard]] const AgentCursor* find(uint32_t id) const noexcept;
    [[nodiscard]] const std::map<uint32_t, AgentCursor>& cursors() const noexcept { return m_cursors; }

    /// Compute the bounding damage rectangle for a single cursor (arrow + badge + trail).
    [[nodiscard]] static DamageRect cursorDamageBox(const AgentCursor& cursor, double scale = 1.0) noexcept;

    /// Compute the combined damage rectangle covering all active cursors.
    [[nodiscard]] DamageRect totalDamageBox(double scale = 1.0) const noexcept;

    /// Build a renderer-agnostic snapshot of all active cursors for the current frame.
    [[nodiscard]] std::vector<CursorRenderItem> buildRenderSnapshot(const OverlayConfig& cfg) const;

    /// Map MouseButton enum to Linux evdev BTN_* code.
    [[nodiscard]] static uint32_t toEvdevButton(MouseButton btn) noexcept;

  private:
    std::map<uint32_t, AgentCursor> m_cursors;
};

} // namespace duopointer
