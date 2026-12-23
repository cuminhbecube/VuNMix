#pragma once

#include <stdint.h>
#include <cmath>
#include "Enums.h"

// Pixel coordinates are local to the 320 x 240 LVGL display. The CST816S
// reports its own portrait coordinates even when the TFT is rotated.
namespace TouchUI {
struct Point { int x, y; };

inline bool toScreen(uint16_t x, uint16_t y, uint8_t rotation, Point& out) {
    switch (rotation & 3) {
        case 0: out = {x, y}; break;
        case 1: out = {319 - y, x}; break;
        case 2: out = {319 - x, 239 - y}; break;
        default: out = {y, 239 - x}; break;
    }
    return out.x >= 0 && out.x < 320 && out.y >= 0 && out.y < 240;
}

enum class Action : uint8_t {
    None, Menu, Back, Mode, Browse, Previous, Confirm, Next, Mute, Level
};
enum class Axis : uint8_t { Horizontal, Vertical, Arc };
struct Hit {
    Action action = Action::None;
    uint8_t target = INDEX_CURRENT; // session slot for audio, display mode for tabs
    Axis axis = Axis::Horizontal;
    int a = 0, b = 0;              // axis endpoints or arc centre
    int start = 0, sweep = 0;     // degrees clockwise, 0 = right

    Hit(Action kind=Action::None, uint8_t slot=INDEX_CURRENT, Axis direction=Axis::Horizontal,
        int first=0, int second=0, int degrees=0, int range=0)
        : action(kind), target(slot), axis(direction), a(first), b(second), start(degrees), sweep(range) {}

    int level(Point p) const {
        if (axis == Axis::Arc) {
            float angle = std::atan2(float(p.y-b), float(p.x-a)) * 57.2957795f - start;
            while (angle < 0) angle += 360;
            if (angle > sweep) {
                // Rounded scale endpoints can land just outside the exact arc.
                if (angle >= 357) return 0;
                if (angle <= sweep+3) return 100;
                return -1;
            }
            return int(angle * 100 / sweep + .5f);
        }
        const int span = axis == Axis::Vertical ? a-b : b-a;
        const int delta = axis == Axis::Vertical ? a-p.y : p.x-a;
        return delta <= 0 ? 0 : delta >= span ? 100 : (delta*100 + span/2)/span;
    }
};

struct Rect {
    int x, y, w, h;
    bool has(Point p) const { return p.x >= x && p.x < x+w && p.y >= y && p.y < y+h; }
};

// Two columns of large mode buttons. The renderer uses these exact bounds.
inline Rect menuButton(int i) { return {10 + (i%2)*154, 44 + (i/2)*64, 146, 56}; }
inline Hit tab(int i) { return {Action::Mode, uint8_t(i+1)}; }

struct Screen {
    uint8_t theme, mode, state, index, currentId, alternateId;
    bool menu, selecting;
    uint8_t previousId, nextId;
    bool same(const Screen& s) const {
        return theme == s.theme && mode == s.mode && state == s.state && index == s.index &&
               currentId == s.currentId && alternateId == s.alternateId && menu == s.menu &&
               previousId == s.previousId && nextId == s.nextId;
    }
};

inline Hit navigation(const Screen& s, Point p) {
    if (s.menu) {
        for (int i=0; i<6; ++i)
            if (menuButton(i).has(p)) return i == 5 ? Hit{Action::Back} : tab(i);
        return {};
    }
    switch (s.theme) {
        case 0: if (p.y >= 207) return tab(p.x/64); break;
        case 1: if (p.y >= 200) return tab(p.x/64); break;
        case 2: if (p.y >= 34 && p.y < 65 && p.x >= 10 && p.x < 310) return tab((p.x-10)/60); break;
        case 3: if (p.x < 58 && p.y < 131) return {Action::Menu}; break;
        case 4: if (p.x >= 282 && p.y >= 40 && p.y < 200) return tab((p.y-40)/32); break;
        case 5: if (p.x < 58 && p.y >= 42 && p.y < 222) return tab((p.y-42)/36); break;
        case 6: if (p.x >= 274 && p.y < 42) return {Action::Menu}; break;
        case 7:
            if (p.y >= 33 && p.y < 63 && p.x < 300)
                return tab(p.x < 60 ? 0 : p.x < 112 ? 1 : p.x < 176 ? 2 : p.x < 240 ? 3 : 4);
            break;
        default: if (p.x < 144 && p.y < 35) return {Action::Menu}; break;
    }
    return {};
}

inline Hit selection(const Screen& s, Point p) {
    // Previous and next only focus a row. Only the highlighted row commits.
    const Action rows[] = {Action::Previous, Action::Confirm, Action::Next};
    if (s.theme == 0) {
        if (s.mode == MODE_GAME) {
            if (Rect{24,74,48,64}.has(p)) return {Action::Previous};
            if (Rect{248,74,48,64}.has(p)) return {Action::Next};
            if (Rect{74,72,172,107}.has(p)) return {Action::Confirm};
        } else if (Rect{12,155,296,42}.has(p)) {
            return {p.x < 56 ? Action::Previous : p.x >= 264 ? Action::Next : Action::Confirm};
        }
        return {};
    }
    if (s.theme == 6) {
        if (p.y < 26 || (p.y < 42 && p.x >= 274)) return {};
        return {rows[p.y < 74 ? 0 : p.y < 154 ? 1 : 2]};
    }
    struct List { int left, top, width, height, pitch; };
    constexpr List layouts[] = {
        {}, {8,36,304,48,53}, {10,88,300,42,43}, {65,62,244,47,51},
        {10,43,266,59,62}, {72,53,228,43,45}, {}, {8,95,304,32,34},
        {9,43,302,57,63}
    };
    const List& l = layouts[s.theme < 8 ? s.theme : 8];
    for (int i=0; i<3; ++i)
        if (Rect{l.left,l.top+i*l.pitch,l.width,l.height}.has(p)) return {rows[i]};
    return {};
}

inline Hit arc(Point p, int x, int y, int inner, int outer, int start, int sweep, uint8_t slot) {
    int r2 = (p.x-x)*(p.x-x) + (p.y-y)*(p.y-y);
    if (r2 < inner*inner || r2 > outer*outer) return {};
    Hit hit{Action::Level, slot, Axis::Arc, x, y, start, sweep};
    return hit.level(p) < 0 ? Hit{} : hit;
}

inline Hit horizontal(int left, int right, uint8_t slot = INDEX_CURRENT) {
    return {Action::Level, slot, Axis::Horizontal, left, right};
}
inline Hit vertical(int bottom, int top, uint8_t slot = INDEX_CURRENT) {
    return {Action::Level, slot, Axis::Vertical, bottom, top};
}

inline Hit audio(const Screen& s, Point p) {
    // Per-theme interactive areas follow the actual tracks, excluding the
    // neighbouring signal meters, media artwork, history and status labels.
    const Hit mute{Action::Mute}, browse{Action::Browse};
    const bool app = s.mode == MODE_APPLICATION;
    const auto in = [p](int x,int y,int w,int h) { return Rect{x,y,w,h}.has(p); };
    switch (s.theme) {
        case 0: // Classic
            if (in(12,159,296,24)) return browse;
            if (in(119,77,82,57)) return mute;
            return arc(p,160,105,46,73,135,270,INDEX_CURRENT);
        case 1: // Windows Dark
            if (in(12,37,296,42)) return browse;
            if (in(14,88,210,40)) return mute;
            if (in(10,129,300,26)) return horizontal(20,299);
            break;
        case 2: // Studio, the scale spans 200..340 degrees
            if (in(9,176,224,27)) return browse;
            if (in(230,70,80,102)) return mute;
            return arc(p,139,164,32,82,200,140,INDEX_CURRENT);
        case 3: // Paper
            if (in(66,68,246,35)) return browse;
            if (in(66,105,155,55)) return mute;
            if (in(64,161,250,25)) return horizontal(72,307);
            break;
        case 4: // Orbit
            if (in(8,185,268,30)) return browse;
            if (in(60,87,80,62)) return mute;
            return arc(p,100,116,47,76,270,360,INDEX_CURRENT);
        case 5: // Pixel
            if (in(71,48,230,33)) return browse;
            if (in(75,96,221,63)) return mute;
            if (in(70,app?160:172,232,app?24:29)) return horizontal(76,295);
            break;
        case 6: // Blocks
            if (app) {
                if (in(5,5,186,40)) return browse;
                if (in(201,62,114,119)) return mute;
                if (in(200,184,117,31)) return horizontal(208,307);
            } else {
                if (in(0,188,320,52)) return browse;
                if (in(8,48,188,95)) return mute;
                if (in(6,147,190,32)) return horizontal(14,187);
            }
            break;
        case 7: // Terminal
            if (in(8,67,304,29)) return browse;
            if (in(64,112,96,37) || in(193,112,121,37)) return mute;
            if (in(4,150,312,27)) return horizontal(8,311);
            break;
        case 8: case 11: // Focus, Dot Grid
            if (in(9,36,225,26)) return browse;
            if (in(47,63,225,82)) return mute;
            if (in(7,145,306,30)) return s.theme == 8 ? horizontal(19,301) : horizontal(15,304);
            break;
        case 9: // Fader
            if (in(95,40,177,31)) return browse;
            if (in(95,74,177,62)) return mute;
            if (in(13,38,70,141)) return vertical(168,48);
            break;
        case 10: // Cassette
            if (in(20,44,280,30)) return browse;
            if (in(116,76,88,53)) return mute;
            if (in(192,148,121,26)) return horizontal(199,303);
            break;
        case 12: // Duo
            if (in(9,171,302,26)) return browse;
            if (in(15,74,138,49)) return mute;
            if (in(13,123,142,32)) return horizontal(22,145);
            break;
        case 13: // Scope
            if (in(10,35,222,25)) return browse;
            if (in(237,35,74,25)) return mute;
            if (in(8,60,304,16)) return horizontal(15,304);
            break;
        case 14: // Dial
            if (in(147,97,164,35)) return browse;
            if (in(147,44,164,51)) return mute;
            return arc(p,81,105,23,68,135,270,INDEX_CURRENT);
        case 15: // Queue
            if (in(9,37,302,43)) return {Action::Previous};
            if (in(9,127,302,43)) return {Action::Next};
            if (in(9,82,213,28)) return browse;
            if (in(222,82,89,28)) return mute;
            if (in(9,110,302,15)) return horizontal(16,301);
            break;
    }
    return {};
}

inline Hit game(const Screen& s, Point p) {
    // A is the alternate protocol slot. B is the current slot.
    const bool second = s.theme==3 ? p.y>=160 : s.theme==5 ? p.y>=148 :
                        s.theme==7 ? p.y>=154 : s.theme==4 ? p.x>=140 :
                        s.theme==6 ? p.x>=196 : p.x>=160;
    const uint8_t slot = second ? INDEX_CURRENT : INDEX_ALTERNATE;
    const Hit mute{Action::Mute,slot}, browse{Action::Browse,slot};
    const int i = second ? 1 : 0;
    const auto in = [p](int x,int y,int w,int h) { return Rect{x,y,w,h}.has(p); };
    switch (s.theme) {
        case 0:
            if (in(43+176*i,81,58,76)) return vertical(145,90,slot);
            if (in(34+176*i,158,76,26)) return mute;
            if (in(10+166*i,184,134,22)) return browse;
            break;
        case 1:
            if (in(10+160*i,67,145,32)) return browse;
            if (in(10+160*i,101,145,39)) return mute;
            if (in(10+160*i,140,145,22)) return horizontal(20+160*i,147+160*i,slot);
            break;
        case 2:
            if (in(8+164*i,85,144,26)) return browse;
            if (in(8+164*i,116,115,82)) return mute;
            if (in(124+164*i,112,31,90)) return vertical(196,115,slot);
            break;
        case 3:
            if (in(110,77+80*i,202,28)) return browse;
            if (in(111,105+80*i,202,29)) return mute;
            if (in(108,134+80*i,207,i?18:20)) return horizontal(115,307,slot);
            break;
        case 4:
            if (in(9+132*i,34,127,30)) return browse;
            if (in(42+132*i,98,65,60)) return mute;
            return arc(p,74+132*i,127,39,59,270,360,slot);
        case 5:
            if (in(71,74+103*i,230,24)) return browse;
            if (in(216,46+103*i,88,28)) return mute;
            if (in(70,98+103*i,232,20)) return horizontal(76,295,slot);
            break;
        case 6:
            if (in(6+196*i,50,i?115:184,42)) return browse;
            if (in(6+196*i,96,i?115:184,65) || in(6+196*i,203,i?115:184,32)) return mute;
            if (!i && in(6,162,184,31)) return horizontal(14,180,slot);
            if (i && in(202,169,114,25)) return horizontal(210,305,slot);
            break;
        case 7:
            if (in(65,70+89*i,248,28)) return browse;
            if (in(243,96+89*i,74,35)) return mute;
            if (in(5,99+89*i,237,25)) return horizontal(8,239,slot);
            break;
        default:
            if (in(14+152*i,72,140,30)) return browse;
            if (in(14+152*i,103,140,45)) return mute;
            if (in(14+152*i,148,140,26)) return horizontal(22+152*i,145+152*i,slot);
            break;
    }
    return {};
}

inline Hit hitTest(const Screen& s, Point p) {
    if (s.mode == MODE_SPLASH || s.mode >= MODE_MAX || s.theme >= 16 ||
        p.x < 0 || p.x >= 320 || p.y < 0 || p.y >= 240) return {};
    Hit nav = navigation(s,p);
    if (nav.action != Action::None || s.menu || s.mode == MODE_HEALTH) return nav;
    if (s.selecting) return selection(s,p);
    return s.mode == MODE_GAME ? game(s,p) : audio(s,p);
}

struct Result {
    Hit hit;
    int value;
    Result(Hit h = {}, int v = -1) : hit(h), value(v) {}
};

// Capture the control under the first valid contact. Neither a subsequent
// gesture code nor movement over another control can acquire a new target.
class Pointer {
    bool down=false, dragging=false;
    Point origin{};
    Screen owner{};
    Hit captured{};
    uint32_t sampled=0, sent=0;
    int previous=-1, lastValue=-1;
    static int distance(int d) { return d<0 ? -d : d; }
public:
    void cancel() { captured = {}; }
    Result sample(const Screen& screen, uint32_t now, uint8_t fingers, Point p, bool enabled) {
        if (down && (uint32_t(now-sampled)>220U || !owner.same(screen))) cancel();
        sampled=now;
        if (!enabled || fingers>1) cancel();
        if (!fingers) {
            if (!down) return {};
            down=false;
            // A release may contain (0,0) or a stale coordinate.
            if (captured.action == Action::Level)
                return lastValue >= 0 && lastValue != previous ? Result(captured,lastValue) : Result();
            return Result(captured);
        }
        if (!down) {
            down=true;
            owner=screen;
            origin=p;
            dragging=false;
            captured = enabled && fingers==1 ? hitTest(screen,p) : Hit{};
            lastValue = captured.action == Action::Level ? captured.level(p) : -1;
            previous=-1;
            sent=now-40U;
            return {};
        }
        if (captured.action == Action::None) return {};
        const int dx=distance(p.x-origin.x), dy=distance(p.y-origin.y);
        const Hit here = hitTest(screen,p);
        if (captured.action != Action::Level) {
            if (dx>12 || dy>12 || here.action!=captured.action || here.target!=captured.target)
                cancel();
            return {};
        }
        // Ignore perpendicular swipes and never let a drag cross between A/B.
        if (captured.axis == Axis::Arc) {
            if (here.action!=Action::Level || here.target!=captured.target) { cancel(); return {}; }
        } else {
            bool horizontal = captured.axis==Axis::Horizontal;
            if ((horizontal ? dy : dx) > 18 ||
                (here.action==Action::Level && here.target!=captured.target)) {
                cancel();
                return {};
            }
        }
        int value = captured.level(p);
        if (value<0 || (captured.axis==Axis::Arc && distance(value-lastValue)>60)) {
            cancel(); // do not jump from maximum to minimum across the seam
            return {};
        }
        lastValue=value;
        if (!dragging) {
            const bool along = captured.axis == Axis::Arc ? (dx>4 || dy>4) :
                captured.axis == Axis::Horizontal ? dx>4 && dx>=dy : dy>4 && dy>=dx;
            if (!along && (dx>10 || dy>10)) { cancel(); return {}; }
            dragging=along;
        }
        if (!dragging || previous==value || uint32_t(now-sent)<40U) return {};
        previous=value;
        sent=now;
        return Result(captured,value);
    }
};
} // namespace TouchUI
