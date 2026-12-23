// IDs 8–15 share the transport-independent pages and one retained LVGL canvas.
// No allocation, session writes, timer registration or history updates in draw().
namespace extended {
using namespace v;
struct Palette { uint32_t bg, panel, rule, ink, dim, accent, second; };
static constexpr Palette colors[] = {
    {0x101414,0x202624,0x36413b,0xf6f9ee,0xb1bdb5,0xd3ff4b,0xff9376}, // Focus
    {0x222a2b,0x303a3b,0x495557,0xfff7ea,0xc3ceca,0xffb254,0x70ead3}, // Fader
    {0xf7ead4,0xeadcc4,0xd4bfa7,0x292324,0x605149,0xbf382a,0x206f69}, // Cassette
    {0x05151f,0x0b2433,0x153647,0xe3f8ff,0x9abecc,0x55dbff,0xffc362}, // Dot Grid
    {0x151328,0x332f52,0x514b76,0xf8f5ff,0xccc6ea,0xb7aaff,0x67e9d2}, // Duo
    {0x061e1a,0x0d2e26,0x174438,0xe3fff0,0xa7cabd,0x63fac1,0xffdc79}, // Scope
    {0x111a2a,0x1d293d,0x34445c,0xf6f8ff,0xb3c3db,0xffcb3b,0x9dcfff}, // Dial
    {0xf6f7fe,0xe7eaf8,0xd4daee,0x1a2039,0x505a78,0x3049d3,0x006b68}, // Queue
};

struct History {
    uint8_t samples[48], cursor;
    bool dirty;
    void push(uint8_t sample) {
        samples[cursor] = sample;
        cursor = (cursor + 1) % 48;
        dirty = true;
    }
    int y(int i) const { return 159 - samples[(cursor + i) % 48] * 75 / 100; }
};
static History history{};

static void segments(lv_obj_t* s, int x, int y, int count, int value, uint32_t off, uint32_t on) {
    const int lit = (clamp(value) * count + 50) / 100;
    for (int i = 0; i < count; ++i) box(s, x + i * 9, y, 7, 10, i < lit ? on : off, 1);
}

static void header(lv_obj_t* s, const Palette& p, const char* title) {
    reset(s, p.bg);
    if (m.page == Page::Offline) text(s, 15, 10, 224, title, f14, p.accent);
    else {
        for (int i=0; i<3; ++i) box(s, 15, 12+i*5, 16, 2, p.accent, 1);
        text(s, 41, 10, 202, title, f14, p.accent);
    }
    box(s, 251, 16, 6, 6, m.pcConnected ? p.second : p.dim, 3);
    text(s, 261, 11, 44, m.pcConnected ? "USB" : "OFF", f12, p.dim, LV_TEXT_ALIGN_RIGHT);
    box(s, 15, 33, 290, 1, p.rule);
}

static void footer(lv_obj_t* s, const Palette& p, int value, uint32_t color) {
    const int y = m.mode == 3 ? 179 : 213;
    text(s, 15, y, 28, "VU", f12, p.dim);
    segments(s, 46, y + 2, 23, value, p.rule, color);
    text(s, 253, y, 52, fmt("%u%%", value), f12, p.ink, LV_TEXT_ALIGN_RIGHT);
    if (m.mode == 3) {
        text(s, 15, 198, 290, mediaStatus(), f12, p.dim);
        text(s, 15, 216, 290, mediaTitle(), vn14, p.ink);
    }
}

static void rows(lv_obj_t* s, const Palette& p, bool browse) {
    for (int i = 0; i < 3; ++i) {
        const Session& item = slot(i);
        const bool current = i == 1;
        const int y = (browse ? 43 : 37) + i * (browse ? 63 : 45);
        const auto ink = current ? p.bg : p.ink;
        if (current) box(s, 9, y, 302, browse ? 57 : 43, p.accent, 8);
        text(s, 16, y + 4, 205, name(item), vn14, ink);
        text(s, 224, y + 3, 78, volume(item,true), f16, ink, LV_TEXT_ALIGN_RIGHT);
        if (!browse && current) {
            bar(s, 16, y + 32, 286, 5, item.volume, p.rule, ink, 2);
        } else {
            text(s, 16, y + 23, 230, item.available ? role(item, current) : "--", f12, current ? ink : p.dim);
        }
        if (browse && item.available) bar(s, 16, y + 44, 286, 4, item.volume, p.rule, current ? ink : p.accent, 2);
    }
}

static void focus(lv_obj_t* s, const Palette& p) {
    // Rounded strokes make the large digits legible from across a desk.
    static const uint8_t strokes[] = {0x3f,0x06,0x5b,0x4f,0x66,0x6d,0x7d,0x07,0x7f,0x6f};
    const char* digits = volume(m.current);
    int x = (320 - int(std::strlen(digits)) * 56 - 40) / 2;
    for (; *digits; ++digits, x += 56) {
        const int mask = *digits == '-' ? 64 : strokes[*digits - '0'];
        for (int j = 0; j < 7; ++j) {
            if (!(mask & (1 << j))) continue;
            if (j == 0 || j == 3 || j == 6)
                box(s, x+3, j == 0 ? 65 : j == 3 ? 131 : 98, 40, 10, p.ink, 5);
            else box(s, x + (j < 3 ? 36 : 0), j == 1 || j == 5 ? 69 : 102, 10, 35, p.ink, 5);
        }
    }
    if (m.current.available) text(s, x, 96, 44, "%", f36, p.ink);
    bar(s, 19, 155, 282, 6, m.current.volume, p.rule, p.accent, 3);
    box(s, 12 + m.current.volume * 282 / 100, 151, 14, 14, p.accent, 7);
}

static void fader(lv_obj_t* s, const Palette& p, int peak) {
    for (int i = 0; i <= 10; ++i) {
        int y = 48 + i * 12;
        box(s, 16, y, i%5 ? 10 : 20, 1, p.dim);
        if (!(i%5)) text(s, 66, y-7, 31, fmt("%u", 100 - 10*i), f12, p.dim);
    }
    box(s, 44, 48, 8, 120, 0x0a1010, 4);
    const int pos = m.current.volume * 120 / 100;
    if (pos) box(s, 44, 168-pos, 8, pos, p.accent, 4);
    box(s, 29, 159-pos, 38, 18, p.ink, 4);
    box(s, 31, 167-pos, 34, 2, p.bg);
    text(s, 99, 47, 170, name(m.current), vn14, p.ink);
    text(s, 96, 78, 176, volume(m.current, true), f48, p.accent);
    text(s, 99, 142, 172, currentRole(), f12, p.ink);
    for (int i = 0; i < 21; ++i)
        box(s, 281, 166 - i*6, 23, 4, i < (peak*21+50)/100 ? p.second : p.rule);
}

static void cassette(lv_obj_t* s, const Palette& p) {
    static constexpr uint32_t bands[] = {0xc43929,0xeb7634,0xe2ad41,0x327b72};
    box(s, 12, 41, 296, 106, p.ink, 9);
    box(s, 20, 48, 280, 90, 0xddd2bc, 5);
    text(s, 28, 52, 264, name(m.current), vn14, p.ink, LV_TEXT_ALIGN_CENTER);
    for (int i = 0; i < 4; ++i) box(s, 20, 76 + i*12, 280, 12, bands[i]);
    box(s, 66, 74, 188, 57, p.ink, 28);
    for (int x : {94,226}) {
        box(s, x-21, 81, 42, 42, 0xfff6e0, 21);
        box(s, x-12, 90, 24, 24, p.ink, 12);
        for (int i = 0; i < 6; ++i) {
            int a = i * 60;
            box(s, x-3 + 12*lv_trigo_sin(a)/32767, 99 + 12*lv_trigo_sin(a+90)/32767, 6, 6, 0xfff6e0, 3);
        }
    }
    text(s, 117, 91, 86, volume(m.current,true), f20, p.bg, LV_TEXT_ALIGN_CENTER);
    text(s, 16, 154, 182, currentRole(), f12, p.dim);
    bar(s, 199, 158, 105, 5, m.current.volume, p.rule, p.ink, 2);
}

static void dots(lv_obj_t* s, const Palette& p) {
    static const uint8_t glyph[][7] = {
        {14,17,19,21,25,17,14},{4,12,4,4,4,4,14},{14,17,1,2,4,8,31},
        {30,1,1,14,1,1,30},{2,6,10,18,31,2,2},{31,16,16,30,1,1,30},
        {14,16,16,30,17,17,14},{31,1,2,4,8,8,8},{14,17,17,14,17,17,14},
        {14,17,17,15,1,1,14},{0,0,0,31,0,0,0}
    };
    const char* digits = volume(m.current);
    int x = (320 - int(std::strlen(digits))*78 - 28) / 2;
    for (; *digits; ++digits, x += 78) {
        auto pattern = glyph[*digits == '-' ? 10 : *digits - '0'];
        for (int r = 0; r < 7; ++r)
            for (int c = 0; c < 5; ++c)
                box(s, x+c*13, 66+r*12, 9, 9, pattern[r] & (16>>c) ? p.accent : p.rule, 5);
    }
    if (m.current.available) text(s, x, 121, 36, "%", f24, p.ink);
    bar(s, 15, 158, 290, 4, m.current.volume, p.rule, p.second);
}

static void duo(lv_obj_t* s, const Palette& p, bool game, int peak) {
    for (int i = 0; i < 2; ++i) {
        const auto& a = game && !i ? m.alternate : m.current;
        const int x = 12 + 152*i;
        const uint32_t color = i ? p.second : p.accent;
        box(s, x, 44, 144, game ? 181 : 126, p.panel, 9);
        box(s, x, 44, 144, 4, color, 2);
        text(s, x+9, 56, 126, game ? (i ? "B / VOICE" : "A / GAME") : (i ? "VU / PEAK" : "VOLUME"), f12, color);
        if (game) text(s, x+9, 81, 126, name(a), vn14, p.ink);
        text(s, x+5, game ? 108 : 81, 134, !game && i ? fmt("%u%%", peak) : volume(a,true),
             f36, p.ink, LV_TEXT_ALIGN_CENTER);
        bar(s, x+10, game ? 159 : 133, 124, 6, !game && i ? peak : a.volume, p.bg, color, 3);
        if (game) {
            text(s, x+10, 174, 124, !a.available ? "NO SESSION" : a.muted ? "MUTED" :
                 i ? "READY" : "ADJUSTING A", f12, color);
            text(s, x+10, 198, 26, "VU", f12, p.ink);
            segments(s, x+37, 200, 11, i ? m.meterCurrent : m.meterAlternate, p.bg, color);
        }
    }
    if (!game) {
        text(s, 15, 176, 290, name(m.current), vn14, p.ink);
        text(s, 15, 199, 290, m.mode == 3 ? mediaStatus() : currentRole(), f12, p.dim);
        if (m.mode == 3) text(s, 15, 216, 290, mediaTitle(), vn14, p.ink);
    }
}

static void scope(lv_obj_t* s, const Palette& p) {
    box(s, 15, 77, 290, 88, p.panel, 3);
    for (int i = 0; i < 9; ++i) box(s, 15 + i*36, 77, 1, 88, p.rule);
    for (int i = 0; i < 5; ++i) box(s, 15, 77 + i*21, 290, 1, p.rule);
    for (int i = 1; i < 48; ++i)
        line(s, 17+(i-1)*6, history.y(i-1), 17+i*6, history.y(i), p.accent, 2);
    bar(s, 15, 65, 290, 4, m.current.volume, p.rule, p.ink, 2);
}

// 25 fixed tick positions, spanning 135 to 405 degrees.
static void dial(lv_obj_t* s, const Palette& p) {
    static constexpr int8_t ticks[25][4] = {
        {-37, 37, -43, 43},
        {-47, 32, -51, 34},
        {-53, 22, -56, 23},
        {-56, 11, -60, 12},
        {-52, 0, -61, 0},
        {-56, -11, -60, -12},
        {-53, -22, -56, -23},
        {-47, -32, -51, -34},
        {-37, -37, -43, -43},
        {-32, -47, -34, -51},
        {-22, -53, -23, -56},
        {-11, -56, -12, -60},
        {0, -52, 0, -61},
        {11, -56, 12, -60},
        {22, -53, 23, -56},
        {32, -47, 34, -51},
        {37, -37, 43, -43},
        {47, -32, 51, -34},
        {53, -22, 56, -23},
        {56, -11, 60, -12},
        {52, 0, 61, 0},
        {56, 11, 60, 12},
        {53, 22, 56, 23},
        {47, 32, 51, 34},
        {37, 37, 43, 43},
    };
    for (int i = 0; i <= 24; ++i)
        line(s, 81+ticks[i][0], 105+ticks[i][1], 81+ticks[i][2], 105+ticks[i][3],
             i*100 <= m.current.volume*24 ? p.accent : p.rule, i%4 ? 2 : 3);
    box(s, 33, 57, 96, 96, p.rule, 48);
    box(s, 38, 62, 86, 86, p.panel, 43);
    int angle = 135 + 270*m.current.volume/100;
    int dx = lv_trigo_sin(angle+90), dy = lv_trigo_sin(angle);
    line(s, 81+dx*27/32767, 105+dy*27/32767, 81+dx*43/32767, 105+dy*43/32767, p.accent, 4);
    text(s, 56, 97, 50, "VOL", f12, p.dim, LV_TEXT_ALIGN_CENTER);
    text(s, 150, 50, 159, volume(m.current,true), f36, p.ink);
    text(s, 150, 105, 155, name(m.current), vn14, p.ink);
    text(s, 150, 137, 155, role(m.current), f12, p.second);
}

static void health(lv_obj_t* s, const Palette& p) {
    const char* labels[] = {"CPU","GPU","RAM"};
    const unsigned usage[] = {m.cpu,m.gpu,m.ram};
    for (int i=0; i<3; ++i) {
        int y = 44 + 49*i;
        text(s, 15, y, 55, labels[i], f16, p.ink);
        text(s, 78, y+2, 142, i==2 ? ramInfo() : temp(i ? m.gpuTemp : m.cpuTemp), f12, p.dim);
        text(s, 221, y-3, 84, stats(usage[i]), f20, p.accent, LV_TEXT_ALIGN_RIGHT);
        bar(s, 15, y+26, 290, 6, m.statsValid ? usage[i] : 0, p.rule, p.accent, 3);
    }
    text(s, 15, 193, 290, netBoth(), f14, p.ink);
    text(s, 15, 217, 290, debugInfo(), f12, p.dim);
}

static void draw(lv_obj_t* s, uint8_t id) {
    const Palette& p = colors[id - 8];
    header(s, p, m.page == Page::Offline ? "VuNMix" : m.page == Page::Select ? selectTitle() : modeName());
    switch (m.page) {
        case Page::Offline:
            logo(s,136,69,true);
            text(s, 15, 137, 290, "Waiting for PC", f24, p.ink, LV_TEXT_ALIGN_CENTER);
            text(s, 15, 182, 290, "Connect USB and open VuNMix", f14, p.dim, LV_TEXT_ALIGN_CENTER);
            return;
        case Page::Select: rows(s,p,true); return;
        case Page::Health: health(s,p); return;
        case Page::Game: duo(s,p,true,0); return;
        case Page::Audio: break;
    }
    const int peak = m.current.available ? m.meterCurrent : 0;
    if (m.current.muted || !m.current.available)
        text(s, 142, 11, 99, m.current.muted ? "MUTED" : "NO SESSION", f12, p.second, LV_TEXT_ALIGN_RIGHT);
    if (id == 8 || id == 11 || id == 13) {
        text(s, 15, 41, 219, name(m.current), vn14, p.ink);
        text(s, 234, 40, 71, id == 13 ? volume(m.current,true) : m.current.isDefault ? "DEFAULT" : "VOL",
             id == 13 ? f16 : f12, p.accent, LV_TEXT_ALIGN_RIGHT);
    }
    switch (id) {
        case 8: focus(s,p); break;
        case 9: fader(s,p,peak); break;
        case 10: cassette(s,p); break;
        case 11: dots(s,p); break;
        case 12: duo(s,p,false,peak); return;
        case 13: scope(s,p); break;
        case 14: dial(s,p); break;
        case 15: rows(s,p,false); break;
    }
    if (m.mode != 3 && id != 15) {
        const char* legend = id == 9 ? "FADER   /   SIGNAL" :
                             id == 10 ? "SIDE A   /   VU METER" :
                             id == 13 ? "SIGNAL HISTORY   /   48 SAMPLES" :
                             id == 14 ? "MIN   0                      100   MAX" : currentRole();
        text(s, 15, 183, 290, legend, f12, p.dim);
    }
    footer(s,p,peak,id == 9 || id == 14 ? p.second : p.accent);
}
} // namespace extended
