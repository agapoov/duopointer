#include "overlay.hpp"

#include <algorithm>
#include <cmath>

namespace duopointer {

ColorRGBA ColorRGBA::fromRgb24(uint32_t rgb, float alpha) noexcept {
    const float r = static_cast<float>((rgb >> 16U) & 0xFFU) / 255.0f;
    const float g = static_cast<float>((rgb >> 8U) & 0xFFU) / 255.0f;
    const float b = static_cast<float>(rgb & 0xFFU) / 255.0f;
    return ColorRGBA{.r = r, .g = g, .b = b, .a = std::clamp(alpha, 0.0f, 1.0f)};
}

void DamageRect::expandToInclude(const DamageRect& other) noexcept {
    if (other.empty()) {
        return;
    }
    if (empty()) {
        *this = other;
        return;
    }
    const double minX = std::min(x, other.x);
    const double minY = std::min(y, other.y);
    const double maxX = std::max(x + w, other.x + other.w);
    const double maxY = std::max(y + h, other.y + other.h);
    x                 = minX;
    y                 = minY;
    w                 = maxX - minX;
    h                 = maxY - minY;
}

void AgentCursor::pushTrail(double px, double py) {
    if (trail.size() >= kTrailLength) {
        trail.pop_front();
    }
    trail.push_back(Vec2{.x = px, .y = py});
}

uint32_t CursorManager::toEvdevButton(MouseButton btn) noexcept {
    switch (btn) {
        case MouseButton::Left: return kBtnLeft;
        case MouseButton::Right: return kBtnRight;
        case MouseButton::Middle: return kBtnMiddle;
    }
    return kBtnLeft;
}

std::optional<InputDispatchAction> CursorManager::applyCommand(const GatewayCommand& cmd) {
    if (const auto* c = std::get_if<CreateAgentCmd>(&cmd)) {
        AgentCursor cursor{};
        cursor.id       = c->id;
        cursor.name     = c->name.empty() ? ("AI " + std::to_string(c->id)) : c->name;
        cursor.colorRgb = parseHexColor(c->color);
        cursor.x        = c->x;
        cursor.y        = c->y;
        cursor.pushTrail(c->x, c->y);
        m_cursors.insert_or_assign(c->id, std::move(cursor));

        return InputDispatchAction{
            .kind    = DispatchKind::PointerMotion,
            .agentId = c->id,
            .x       = c->x,
            .y       = c->y,
        };
    }

    if (const auto* c = std::get_if<RemoveAgentCmd>(&cmd)) {
        m_cursors.erase(c->id);
        return std::nullopt;
    }

    if (const auto* c = std::get_if<MoveCmd>(&cmd)) {
        auto it = m_cursors.find(c->id);
        if (it == m_cursors.end()) {
            return std::nullopt;
        }
        it->second.x = c->x;
        it->second.y = c->y;
        it->second.pushTrail(c->x, c->y);

        return InputDispatchAction{
            .kind    = DispatchKind::PointerMotion,
            .agentId = c->id,
            .x       = c->x,
            .y       = c->y,
        };
    }

    if (const auto* c = std::get_if<ButtonCmd>(&cmd)) {
        auto it = m_cursors.find(c->id);
        if (it == m_cursors.end()) {
            return std::nullopt;
        }
        switch (c->button) {
            case MouseButton::Left: it->second.leftDown = c->pressed; break;
            case MouseButton::Right: it->second.rightDown = c->pressed; break;
            case MouseButton::Middle: it->second.middleDown = c->pressed; break;
        }
        return InputDispatchAction{
            .kind    = DispatchKind::PointerButton,
            .agentId = c->id,
            .x       = it->second.x,
            .y       = it->second.y,
            .code    = toEvdevButton(c->button),
            .pressed = c->pressed,
        };
    }

    if (const auto* c = std::get_if<ScrollCmd>(&cmd)) {
        auto it = m_cursors.find(c->id);
        if (it == m_cursors.end()) {
            return std::nullopt;
        }
        return InputDispatchAction{
            .kind    = DispatchKind::PointerAxis,
            .agentId = c->id,
            .x       = it->second.x,
            .y       = it->second.y,
            .dx      = c->dx,
            .dy      = c->dy,
        };
    }

    if (const auto* c = std::get_if<KeyCmd>(&cmd)) {
        auto it = m_cursors.find(c->id);
        if (it == m_cursors.end()) {
            return std::nullopt;
        }
        return InputDispatchAction{
            .kind    = DispatchKind::KeyboardKey,
            .agentId = c->id,
            .x       = it->second.x,
            .y       = it->second.y,
            .code    = c->keycode,
            .pressed = c->pressed,
        };
    }

    return std::nullopt;
}

void CursorManager::clear() {
    m_cursors.clear();
}

const AgentCursor* CursorManager::find(uint32_t id) const noexcept {
    const auto it = m_cursors.find(id);
    if (it == m_cursors.end()) {
        return nullptr;
    }
    return &it->second;
}

DamageRect CursorManager::cursorDamageBox(const AgentCursor& cursor, double scale) noexcept {
    const double s      = std::clamp(scale, 0.5, 4.0);
    const double pad    = 8.0 * s;
    const double badgeW = std::max(44.0, static_cast<double>(cursor.name.size()) * 7.5 + 14.0) * s;
    const double badgeH = 18.0 * s;

    DamageRect box{
        .x = cursor.x - pad,
        .y = cursor.y - pad,
        .w = std::max(28.0 * s, 16.0 * s + badgeW) + pad * 2.0,
        .h = std::max(28.0 * s, 14.0 * s + badgeH) + pad * 2.0,
    };

    for (const auto& pt : cursor.trail) {
        DamageRect trailPt{
            .x = pt.x - pad,
            .y = pt.y - pad,
            .w = pad * 2.0,
            .h = pad * 2.0,
        };
        box.expandToInclude(trailPt);
    }

    return box;
}

DamageRect CursorManager::totalDamageBox(double scale) const noexcept {
    DamageRect total{};
    for (const auto& [_, cursor] : m_cursors) {
        total.expandToInclude(cursorDamageBox(cursor, scale));
    }
    return total;
}

std::vector<CursorRenderItem> CursorManager::buildRenderSnapshot(const OverlayConfig& cfg) const {
    const double s = std::clamp(cfg.cursorScale, 0.5, 4.0);
    std::vector<CursorRenderItem> items;
    items.reserve(m_cursors.size());

    for (const auto& [_, cursor] : m_cursors) {
        CursorRenderItem item{};
        item.id            = cursor.id;
        item.name          = cursor.name;
        item.tip           = Vec2{.x = cursor.x, .y = cursor.y};
        item.fillColor     = ColorRGBA::fromRgb24(cursor.colorRgb, 0.96f);
        item.outlineColor  = ColorRGBA{.r = 1.0f, .g = 1.0f, .b = 1.0f, .a = 0.95f};
        item.anyButtonDown = cursor.leftDown || cursor.rightDown || cursor.middleDown;
        item.cursorSize    = 20.0 * s;

        if (cfg.showBadges) {
            const double badgeW = std::max(40.0, static_cast<double>(cursor.name.size()) * 7.0 + 12.0) * s;
            const double badgeH = 16.0 * s;
            item.badgeRect      = DamageRect{
                     .x = cursor.x + 14.0 * s,
                     .y = cursor.y + 14.0 * s,
                     .w = badgeW,
                     .h = badgeH,
            };
        }

        if (cfg.showTrails && !cursor.trail.empty()) {
            const std::size_t n = cursor.trail.size();
            item.trailDots.reserve(n);
            for (std::size_t i = 0; i < n; ++i) {
                const float t     = static_cast<float>(i + 1) / static_cast<float>(n);
                const float alpha = 0.08f + 0.45f * t * t;
                const float rad   = static_cast<float>((1.5 + 3.0 * static_cast<double>(t)) * s);
                item.trailDots.push_back(TrailDot{
                    .pos    = cursor.trail[i],
                    .radius = rad,
                    .color  = ColorRGBA::fromRgb24(cursor.colorRgb, alpha),
                });
            }
        }

        items.push_back(std::move(item));
    }

    return items;
}

} // namespace duopointer
