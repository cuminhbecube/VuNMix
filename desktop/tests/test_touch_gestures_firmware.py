"""Run the production touch input and action dispatch against I/O doubles."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


REPO = Path(__file__).resolve().parents[2]


class TouchGesturesFirmwareTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        compiler = shutil.which("g++")
        if not compiler:
            raise unittest.SkipTest("Host C++ compiler unavailable")
        cls.directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.directory.cleanup)
        root = Path(cls.directory.name)
        fixture = (REPO / "desktop/tests/fixtures/touch_input_stub.hpp").as_posix()
        for name in ("Arduino.h", "Keypad.h", "Wire.h"):
            (root / name).write_text('#include "' + fixture + '"\n', encoding="utf-8")
        main = (REPO / "src/main.cpp").read_text(encoding="utf-8")
        source = '#include "' + (REPO / "src/Input.cpp").as_posix() + '"\n'
        source += '#include "' + (REPO / "src/ui/TouchCalibration.h").as_posix() + '"\n'
        source += r'''
bool g_PcAsleep = false, touchMenu = false, awaitingSession = false;
TouchUI::Pointer touchPointer;
TouchUI::Screen displayedTouchScreen{};
DeviceSettings g_Settings;
uint32_t g_HeartbeatTimeout=50000, g_LastActivity=0, g_LastVolumeActivity=0;
uint8_t themeId=0;
bool g_DisplayAsleep = false;
bool g_ClockMode = false;
uint32_t g_Now = 0, g_LastSteps = 0;
SessionInfo g_SessionInfo;
SessionData g_Sessions[4];
ModeStates g_ModeStates;
std::vector<Command> commands;
namespace Communications {
    void Write(Command command) { commands.push_back(command); }
    void SendMediaControl(uint8_t) {}
}
namespace Display {
    void ResetTimers() {}
    uint8_t DeviceTheme() { return themeId; }
    uint8_t ActiveDeviceTheme() { return themeId; }
}
bool CanScrollLeft();
bool CanScrollRight();
uint8_t GetIndexForMode(DisplayMode);
'''
        source += main[main.index("void PreviousSession(void)"):main.index("void ComputeVolumeChange(")]
        source += main[main.index("static void ActivateSelection()"):main.index("bool RefreshDisplaySleepState()\n")]
        source += r'''
using Input::TouchEvent;

static void report(uint32_t now, uint8_t gesture, uint8_t fingers,
                   uint16_t x = 100, uint16_t y = 100) {
    testMillis = g_Now = now;
    testReport[0] = gesture;
    testReport[1] = fingers;
    testReport[2] = x >> 8;
    testReport[3] = x & 0xFF;
    testReport[4] = y >> 8;
    testReport[5] = y & 0xFF;
    Input::Update();
}

static void expect(TouchEvent wanted) {
    TouchEvent actual = Input::ConsumeTouchEvent();
    if (actual != wanted) {
        fprintf(stderr, "At %u ms: expected event %u, got %u\n",
                (unsigned)testMillis, (unsigned)wanted, (unsigned)actual);
        std::abort();
    }
}

static void applyTouch() {
    displayedTouchScreen = CurrentTouchScreen();
    ProcessTouch(); ProcessEncoderButton();
}
static uint32_t timeMs=1000;
static void pointer(uint8_t fingers, int x, int y, uint8_t gesture=0) {
    timeMs+=25;
    report(timeMs, gesture, fingers, 239-y, x);
    applyTouch();
}
static void tap(int x,int y) { pointer(1,x,y); pointer(0,0,0); }

int main(int argc, char** argv) {
    assert(argc == 2);
    Input::Initialize();
    g_SessionInfo.mode = MODE_OUTPUT;
    g_SessionInfo.sessions[0] = g_SessionInfo.sessions[1] = g_SessionInfo.sessions[2] = 2;
    g_ModeStates.states[MODE_OUTPUT] = STATE_NAVIGATE;
    strcpy(g_Sessions[INDEX_CURRENT].name, "Headphones");
    g_Sessions[INDEX_CURRENT].data.id = 2;
    g_Sessions[INDEX_CURRENT].data.volume = 50;
    const char* scenario = argv[1];

    if (strcmp(scenario, "single") == 0) {
        report(1000, 0, 1); expect(TouchEvent::None);
        report(1100, 0, 0); expect(TouchEvent::None);
        report(1450, 0, 0); expect(TouchEvent::None);
        // A single tap completes even when subsequent I2C reads fail.
        testReadFails = true;
        report(1451, 0, 0); expect(TouchEvent::Tap);
        report(2000, 0, 0); expect(TouchEvent::None);
    } else if (strcmp(scenario, "no_global_gestures") == 0) {
        g_ModeStates.states[MODE_OUTPUT] = STATE_EDIT;
        for (uint8_t code: {1,2,3,4,5,11,12}) {
            pointer(1, 260, 151);
            pointer(1, 260, 40, code);
            pointer(0, 0, 0, code);
            pointer(0, 0, 0, code);
        }
        tap(15,95); tap(15,95); // blank area
        assert(commands.empty() && g_Sessions[0].data.volume == 50);
        assert(!g_Sessions[0].data.isMuted && !g_Sessions[0].data.isDefault);
        tap(160,105);
        assert(commands.size()==1 && commands.back()==Command::VOLUME_CURR_CHANGE);
        assert(g_Sessions[0].data.isMuted);
        tap(160,105);
        assert(commands.size()==2 && !g_Sessions[0].data.isMuted);
    } else if (strcmp(scenario, "xy") == 0) {
        using namespace TouchUI;
        Point p;
        assert(toScreen(0,0,3,p) && p.x==0 && p.y==239);
        assert(toScreen(239,319,3,p) && p.x==319 && p.y==0);
        assert(toScreen(0,319,1,p) && p.x==0 && p.y==0);
        assert(toScreen(319,239,2,p) && p.x==0 && p.y==0);
        assert(toScreen(319,239,0,p) && p.x==319 && p.y==239);
        assert(!toScreen(240,0,3,p) && !toScreen(0,320,3,p) && !toScreen(4095,4095,1,p));
    } else if (strcmp(scenario, "all_layouts") == 0) {
        using namespace TouchUI;
        // Known positions from the 320x240 frames, independent of the hit map.
        const Point track[] = {{160,45},{160,142},{139,108},{190,175},
            {100,177},{186,186},{101,160},{160,160},{160,158},{48,108},
            {251,160},{160,160},{84,136},{160,67},{81,50},{159,116}};
        const Point number[] = {{160,105},{53,115},{280,130},{101,132},{100,110},
            {130,130},{54,85},{111,130},{148,104},{148,104},{160,103},{150,109},
            {78,98},{285,46},{185,72},{280,95}};
        const Point name[] = {{160,170},{69,52},{50,185},{152,83},{59,203},{132,62},
            {146,205},{140,82},{72,48},{119,54},{160,57},{72,48},{110,183},
            {72,48},{203,115},{95,95}};
        const Point readonly[] = {{246,22},{213,169},{169,221},{160,203},{231,155},
            {195,214},{250,128},{232,191},{154,220},{292,115},{182,219},
            {157,220},{202,135},{154,105},{140,221},{150,219}};
        const Point prev[] = {{32,174},{58,60},{129,110},{170,85},{120,66},{128,79},
            {42,50},{130,107},{80,65}};
        const int pitch[] = {0,53,43,51,62,45,80,34,63};
        const Point channelA[] = {{72,119},{80,151},{141,142},{200,142},{74,177},
            {144,109},{80,175},{157,111},{75,160}};
        const Point channelB[] = {{248,119},{240,151},{306,142},{200,222},{206,177},
            {144,213},{269,183},{157,200},{224,160}};
        for (uint8_t theme=0; theme<16; ++theme) {
            Screen s{theme,MODE_OUTPUT,1,0,2,3,false,false,0,0};
            auto h=hitTest(s,track[theme]);
            assert(h.action==Action::Level && h.target==INDEX_CURRENT);
            assert(h.level(track[theme])>=49 && h.level(track[theme])<=51);
            assert(hitTest(s,number[theme]).action==Action::Mute);
            assert(hitTest(s,name[theme]).action==Action::Browse);
            assert(hitTest(s,readonly[theme]).action==Action::None);
            s.mode=MODE_INPUT;
            assert(hitTest(s,track[theme]).action==Action::Level);
            s.mode=MODE_APPLICATION;
            Point app=theme==5 ? Point{164,172} : theme==6 ? Point{253,199} : track[theme];
            assert(hitTest(s,app).action==Action::Level);
            s.mode=MODE_GAME;
            s.state=STATE_GAME_EDIT;
            int i=theme<8 ? theme : 8;
            h=hitTest(s,channelA[i]);
            assert(h.action==Action::Level && h.target==INDEX_ALTERNATE);
            h=hitTest(s,channelB[i]);
            assert(h.action==Action::Level && h.target==INDEX_CURRENT);
            s.mode=MODE_OUTPUT; s.selecting=true;
            Point row=prev[i];
            assert(hitTest(s,row).action==Action::Previous);
            if (!i) row.x=160; else row.y+=pitch[i];
            assert(hitTest(s,row).action==Action::Confirm);
            if (!i) row.x=289; else row.y+=pitch[i];
            assert(hitTest(s,row).action==Action::Next);
            s.mode=MODE_HEALTH; s.selecting=false;
            bool modes[6]={};
            bool hasMenu=false;
            for(int y=0;y<240;y+=3) for(int x=0;x<320;x+=3) {
                h=hitTest(s,{x,y});
                if (h.action==Action::Mode) modes[h.target]=true;
                else if (h.action==Action::Menu) hasMenu=true;
                else assert(h.action==Action::None);
            }
            if (hasMenu) {
                s.menu=true;
                for (int n=0;n<6;n++) {
                    h=hitTest(s,{80+n%2*154,72+n/2*64});
                    if (n==5) assert(h.action==Action::Back);
                    else {assert(h.action==Action::Mode); modes[h.target]=true;}
                }
            }
            for (int m=1;m<6;++m) assert(modes[m]);
        }
    } else if (strcmp(scenario, "drag") == 0) {
        themeId=8;
        g_ModeStates.states[MODE_OUTPUT]=STATE_EDIT;
        g_Sessions[0].data.isMuted=true;
        pointer(1,19,158);
        pointer(1,89,158); assert(g_Sessions[0].data.volume==25);
        pointer(1,90,158); assert(commands.size()==1);
        pointer(1,160,158); assert(g_Sessions[0].data.volume==50);
        pointer(1,310,158);
        pointer(0,0,0); assert(g_Sessions[0].data.volume==100);
        tap(19,158); assert(g_Sessions[0].data.volume==0);
        tap(19,158); assert(commands.size()==4);
        assert(g_Sessions[0].data.isMuted);
        themeId=9;
        tap(48,48); assert(g_Sessions[0].data.volume==100);
        tap(48,168); assert(g_Sessions[0].data.volume==0);
        themeId=14;
        tap(81,50); assert(g_Sessions[0].data.volume==50);
        tap(81,162); assert(g_Sessions[0].data.volume==50);
        tap(44,142); assert(g_Sessions[0].data.volume==0);
        tap(118,142); assert(g_Sessions[0].data.volume==100);
    } else if (strcmp(scenario, "game") == 0) {
        g_SessionInfo.mode=MODE_GAME;
        g_ModeStates.states[MODE_GAME]=STATE_GAME_EDIT;
        themeId=12;
        g_Sessions[1]=g_Sessions[0]; g_Sessions[1].data.id=4;
        tap(22,161); assert(g_Sessions[1].data.volume==0 && g_Sessions[0].data.volume==50);
        assert(commands.back()==Command::VOLUME_ALT_CHANGE);
        tap(297,161); assert(g_Sessions[0].data.volume==100 && g_Sessions[1].data.volume==0);
        assert(commands.back()==Command::VOLUME_CURR_CHANGE);
        pointer(1,38,161); pointer(1,205,161); pointer(0,0,0);
        assert(commands.size()==2);
        tap(78,123); assert(g_Sessions[1].data.isMuted && !g_Sessions[0].data.isMuted);
        tap(218,123); assert(g_Sessions[0].data.isMuted);
        tap(221,88); assert(g_ModeStates.states[MODE_GAME]==STATE_SELECT_B);
    } else if (strcmp(scenario, "cancel") == 0) {
        g_ModeStates.states[MODE_OUTPUT]=STATE_EDIT;
        themeId=8;
        pointer(1,158,111); pointer(1,185,111); pointer(0,0,0);
        pointer(1,290,157); pointer(1,290,91); pointer(0,0,0);
        pointer(1,290,157); pointer(2,290,157); pointer(1,181,157); pointer(0,0,0);
        pointer(1,290,157); g_Sessions[0].data.id=4; pointer(0,0,0);
        pointer(1,290,157); timeMs+=250; pointer(0,0,0);
        pointer(1,290,157); themeId=11; pointer(0,0,0);
        pointer(1,290,157); pointer(1,800,150); pointer(0,0,0);
        g_PcAsleep=true; tap(260,159); g_PcAsleep=false;
        g_ClockMode=true; pointer(1,42,159); pointer(1,160,159); pointer(0,0,0);
        assert(!g_ClockMode);
        g_HeartbeatTimeout=1; tap(200,159);
        g_HeartbeatTimeout=50000;
        g_Sessions[0].data.id=0; tap(200,159);
        g_Sessions[0].data.id=2;
        g_SessionInfo.mode=MODE_SPLASH; tap(200,159);
        assert(commands.empty());
    } else if (strcmp(scenario, "navigate") == 0) {
        themeId=8;
        g_Sessions[INDEX_NEXT]=g_Sessions[0]; g_Sessions[INDEX_NEXT].data.id=4;
        tap(57,191);
        assert(g_SessionInfo.current==1 && g_ModeStates.states[MODE_OUTPUT]==STATE_NAVIGATE);
        assert(commands.size()==1 && commands.back()==Command::SESSION_INFO);
        tap(57,124); assert(commands.size()==1); // wait for host selection
        awaitingSession=false;
        tap(57,124); assert(g_Sessions[0].data.isDefault);
        assert(g_ModeStates.states[MODE_OUTPUT]==STATE_EDIT);
        assert(commands.size()==3 && commands.back()==Command::VOLUME_CURR_CHANGE);
        tap(81,50); assert(g_ModeStates.states[MODE_OUTPUT]==STATE_NAVIGATE);
        tap(22,19); assert(touchMenu);
        tap(208,194); assert(!touchMenu && g_SessionInfo.mode==MODE_OUTPUT);
        tap(22,19); tap(208,61); assert(g_SessionInfo.mode==MODE_INPUT && !touchMenu);
        tap(190,158); assert(commands.back()==Command::SESSION_INFO);
        themeId=0; tap(287,224); assert(g_SessionInfo.mode==MODE_HEALTH);
        tap(160,105); assert(commands.back()==Command::SESSION_INFO);
        tap(31,224); assert(g_SessionInfo.mode==MODE_OUTPUT);
    } else if (strcmp(scenario, "hardware_taps") == 0) {
        report(1000, 0, 1);
        report(1050, 0x05, 1); expect(TouchEvent::None);
        report(1100, 0x05, 0); expect(TouchEvent::None);
        report(1250, 0x05, 0); expect(TouchEvent::None);
        report(1451, 0x05, 0); expect(TouchEvent::Tap);
        report(1800, 0x05, 0); expect(TouchEvent::None);
        // Gesture-only reports are supported when the brief down was not sampled.
        report(1900, 0, 0);
        report(2000, 0x05, 0); expect(TouchEvent::None);
        report(2050, 0, 0);
        report(2200, 0x05, 0); expect(TouchEvent::DoubleTap);
        report(2700, 0x05, 0); expect(TouchEvent::None);
    } else if (strcmp(scenario, "mixed_taps") == 0) {
        report(1000, 0, 1); report(1100, 0, 0);
        report(1125, 0, 0);
        // A late hardware TAP confirms the same coordinate contact.
        report(1150, 0x05, 0); expect(TouchEvent::None);
        report(1200, 0, 1); report(1300, 0x05, 0);
        expect(TouchEvent::DoubleTap);
        report(1800, 0, 0); expect(TouchEvent::None);
        report(2000, 0, 1); report(2100, 0x05, 0);
        report(2200, 0, 1); report(2300, 0, 0);
        expect(TouchEvent::DoubleTap);
        report(2800, 0, 0); expect(TouchEvent::None);
        report(3000, 0, 1); report(3100, 0, 0);
        report(3300, 0x0B, 0); expect(TouchEvent::DoubleTap);
        report(3800, 0x0B, 0); expect(TouchEvent::None);
    } else if (strcmp(scenario, "long_press") == 0) {
        report(1000, 0, 1);
        report(2000, 0x0C, 1); expect(TouchEvent::LongPress);
        report(2100, 0, 1); expect(TouchEvent::None);
        report(2400, 0x0C, 1); expect(TouchEvent::None);
        report(2700, 0, 0); expect(TouchEvent::None);
        report(3000, 0, 1);
        report(3900, 0, 0); expect(TouchEvent::LongPress);
        report(4400, 0, 0); expect(TouchEvent::None);
    } else if (strcmp(scenario, "wake_only") == 0) {
        g_DisplayAsleep = true;
        report(1000, 0, 1); applyTouch();
        report(1100, 0, 0); applyTouch();
        report(1200, 0, 1); applyTouch();
        report(1300, 0, 0); applyTouch();
        g_DisplayAsleep = false; // Main-loop idle policy wakes after consuming the gesture.
        report(1800, 0, 0); applyTouch();
        assert(commands.empty() && !g_Sessions[INDEX_CURRENT].data.isMuted);
        g_DisplayAsleep = true;
        report(2000, 0, 1);
        report(3000, 0x0C, 1); applyTouch();
        g_DisplayAsleep = false;
        report(3600, 0, 0); applyTouch();
        assert(commands.empty() && g_SessionInfo.mode == MODE_OUTPUT);
    } else if (strcmp(scenario, "window_and_wrap") == 0) {
        report(1000, 0, 1); report(1100, 0, 0);
        report(1450, 0, 1); expect(TouchEvent::None);
        report(1500, 0, 1); expect(TouchEvent::None);
        report(1600, 0, 0); expect(TouchEvent::DoubleTap);
        report(2100, 0, 0); expect(TouchEvent::None);
        uint32_t start = UINT32_MAX - 150U;
        report(start, 0, 1); report(start + 50U, 0, 0);
        report(start + 150U, 0, 1); report(start + 250U, 0, 0);
        expect(TouchEvent::DoubleTap);
        report(start + 700U, 0, 0); expect(TouchEvent::None);
        report(start + 800U, 0, 1); report(start + 850U, 0, 0);
        report(start + 1201U, 0, 0); expect(TouchEvent::Tap);
    } else if (strcmp(scenario, "swipes_and_separate_actions") == 0) {
        const TouchEvent rotation3[] = {TouchEvent::SwipeRight, TouchEvent::SwipeLeft,
                                       TouchEvent::SwipeUp, TouchEvent::SwipeDown};
        for (uint8_t gesture = 1; gesture <= 4; ++gesture) {
            uint32_t start = 1000 + gesture * 1000;
            report(start, 0, 1);
            report(start + 100, gesture, 1); expect(rotation3[gesture - 1]);
            report(start + 600, gesture, 0); expect(TouchEvent::None);
        }
        report(6000, 0, 1, 100, 100);
        report(6100, 0, 1, 100, 200);
        report(6150, 0, 0, 100, 200); expect(TouchEvent::SwipeRight);
        report(7000, 0, 1); report(7100, 0, 0);
        report(7200, 0, 1);
        report(7500, 0, 1); expect(TouchEvent::None);
        report(8200, 0x0C, 1);
        expect(TouchEvent::Tap); expect(TouchEvent::LongPress);
        report(8700, 0, 0); expect(TouchEvent::None);
    } else {
        return 2;
    }
    expect(TouchEvent::None);
    return 0;
}
'''
        cpp = root / "touch-input.cpp"
        cls.binary = root / ("touch-input.exe" if os.name == "nt" else "touch-input")
        cpp.write_text(source, encoding="utf-8")
        result = subprocess.run(
            [compiler, "-std=c++17", "-Wall", "-Wextra", "-I", str(root), str(cpp), "-o", str(cls.binary)],
            capture_output=True, text=True, timeout=30,
        )
        if result.returncode:
            raise AssertionError(result.stderr)

    def run_scenario(self, scenario):
        result = subprocess.run(
            [str(self.binary), scenario], capture_output=True, text=True, timeout=10,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_single_tap_waits_for_window_without_another_report(self):
        self.run_scenario("single")

    def test_gestures_do_not_trigger_global_actions(self):
        self.run_scenario("no_global_gestures")

    def test_coordinate_rotation_and_bounds(self):
        self.run_scenario("xy")

    def test_controls_in_all_sixteen_layouts(self):
        self.run_scenario("all_layouts")

    def test_drag_absolute_level_and_preserve_mute(self):
        self.run_scenario("drag")

    def test_game_slots_are_independent_and_captured(self):
        self.run_scenario("game")

    def test_cancel_on_drift_disconnect_stale_or_invalid_report(self):
        self.run_scenario("cancel")

    def test_row_confirmation_default_device_menu_and_direct_tabs(self):
        self.run_scenario("navigate")

    def test_hardware_taps_are_deferred_and_repeated_reports_are_ignored(self):
        self.run_scenario("hardware_taps")

    def test_hardware_and_software_recognizers_share_pending_taps(self):
        self.run_scenario("mixed_taps")

    def test_long_press_owns_contact_until_release(self):
        self.run_scenario("long_press")

    def test_waking_double_tap_and_long_press_do_not_leak_an_action(self):
        self.run_scenario("wake_only")

    def test_second_contact_window_and_millis_rollover(self):
        self.run_scenario("window_and_wrap")

    def test_swipes_and_distinct_pending_actions_are_preserved(self):
        self.run_scenario("swipes_and_separate_actions")


if __name__ == "__main__":
    unittest.main()
