#pragma once

#include "../TouchUI.h"
#include <cstring>

// Fit a transform from raw CST816S samples. Never apply the previous
// calibration (or the factory rotation) before capturing the new targets.
namespace TouchCalibration {
using TouchUI::Point;
struct Raw { uint16_t x, y; };
constexpr Point targets[] = {{28,28},{291,28},{291,211},{28,211},{160,120}};
constexpr TouchUI::Rect launchButton = {193,3,121,38};
constexpr TouchUI::Rect reviewButtons[] = {{8,184,96,48},{112,184,96,48},{216,184,96,48}};

inline bool usable(Raw p) { return p.x < 4095 && p.y < 4095; }
inline int distance(int a, int b) { return a>b ? a-b : b-a; }

struct Transform {
    bool custom = false;
    float cx=0, cy=0, xx=0, xy=0, yx=0, yy=0;

    bool map(Raw p, uint8_t rotation, Point& out) const {
        if (!custom) return TouchUI::toScreen(p.x, p.y, rotation, out);
        if (!usable(p)) return false;
        float x=p.x-cx, y=p.y-cy;
        out.x = int(std::lround(159.5f + xx*x + xy*y));
        out.y = int(std::lround(119.5f + yx*x + yy*y));
        // A small margin accommodates edge jitter, never a corrupt packet.
        if (out.x < -8 || out.x > 327 || out.y < -8 || out.y > 247) return false;
        if (out.x < 0) out.x=0;
        if (out.x > 319) out.x=319;
        if (out.y < 0) out.y=0;
        if (out.y > 239) out.y=239;
        return true;
    }
};

inline bool fit(const Raw (&p)[5], Transform& result) {
    for (const auto& a : p) if (!usable(a)) return false;
    // Average opposite edges. Invert both basis vectors together, so swaps,
    // reflections, scale, translation and small panel skew are all supported.
    const float ux=(p[1].x+p[2].x-p[0].x-p[3].x)*.5f;
    const float uy=(p[1].y+p[2].y-p[0].y-p[3].y)*.5f;
    const float vx=(p[2].x+p[3].x-p[0].x-p[1].x)*.5f;
    const float vy=(p[2].y+p[3].y-p[0].y-p[1].y)*.5f;
    const float uu=ux*ux+uy*uy, vv=vx*vx+vy*vy, det=ux*vy-uy*vx;
    if (uu < 130*130 || vv < 90*90 || det*det < .88f*uu*vv) return false;
    Transform t;
    t.custom=true;
    t.cx=(p[0].x+p[1].x+p[2].x+p[3].x)*.25f;
    t.cy=(p[0].y+p[1].y+p[2].y+p[3].y)*.25f;
    t.xx=263*vy/det; t.xy=-263*vx/det;
    t.yx=-183*uy/det; t.yy=183*ux/det;
    // Point five is an independent check, not part of the fit.
    for (int i=0;i<5;++i) {
        Point q{};
        if (!t.map(p[i],0,q)) return false;
        const int dx=q.x-targets[i].x, dy=q.y-targets[i].y;
        if (dx*dx+dy*dy > (i==4 ? 12*12 : 8*8)) return false;
    }
    result=t;
    return true;
}

// One atomic NVS blob per revision. Keeping the previous slot lets a failed
// write or corrupt newest record fall back without changing USB SETTINGS.
struct Record {
    uint16_t magic;
    uint8_t version, custom;
    uint32_t sequence;
    Raw points[5];
    uint32_t checksum;
};
static_assert(sizeof(Record)==32, "Unexpected calibration record layout");
inline uint32_t checksum(const Record& record) {
    const auto* data=reinterpret_cast<const uint8_t*>(&record);
    uint32_t value=2166136261U;
    for (unsigned i=0;i<sizeof(Record)-4;i++) value=(value^data[i])*16777619U;
    return value;
}

class Storage {
    Transform live{};
    uint32_t sequence=0;
    int slot=-1;
    static const char* key(int i) { return i==0 ? "touch_cal0" : "touch_cal1"; }

    template<class Nvs>
    static bool read(Nvs& nvs,int i,Record& r,Transform& t) {
        if (nvs.getBytesLength(key(i))!=sizeof(r) ||
            nvs.getBytes(key(i),&r,sizeof(r))!=sizeof(r) ||
            r.magic!=0x4354 || r.version!=1 || r.custom>1 ||
            r.checksum!=checksum(r)) return false;
        t=Transform{};
        return !r.custom || fit(r.points,t);
    }
public:
    const Transform& current() const { return live; }

    template<class Nvs> void load(Nvs& nvs) {
        *this=Storage{};
        for (int i=0;i<2;++i) {
            Record r{};
            Transform t;
            if (read(nvs,i,r,t) && (slot<0 || int32_t(r.sequence-sequence)>0)) {
                live=t; sequence=r.sequence; slot=i;
            }
        }
    }

    template<class Nvs> bool save(Nvs& nvs,const Raw (&points)[5],bool factory) {
        Transform verified;
        if (!factory && !fit(points,verified)) return false;
        if (factory && !live.custom && slot>=0) return true;
        Record r{};
        r.magic=0x4354; r.version=1; r.custom=factory?0:1;
        r.sequence=sequence+1;
        if (!factory) std::memcpy(r.points,points,sizeof(points));
        r.checksum=checksum(r);
        const int next=slot==0 ? 1 : 0;
        Record check{};
        if (nvs.putBytes(key(next),&r,sizeof(r))!=sizeof(r) ||
            !read(nvs,next,check,verified) || std::memcmp(&r,&check,sizeof(r))!=0)
            return false;
        live=verified; slot=next; sequence=r.sequence;
        return true;
    }
};

// One shared instance for the mixer and the offline INPUT TEST screen.
inline Storage& storage() { static Storage instance; return instance; }
inline bool map(uint16_t x,uint16_t y,uint8_t rotation,Point& out) {
    return storage().current().map({x,y},rotation,out);
}

enum class Stage : uint8_t { Off, Capture, Review, Restore, Missing, Saved, Restored };
enum class Hint : uint8_t { Ready, Holding, Lift, Retry, Invalid, WriteFailed };
struct View {
    Stage stage;
    Hint hint;
    uint8_t step;
    bool contact;
    Point cursor;
};
} // namespace TouchCalibration
