#include "Input.cpp"
#include "CalibrationWizard.h"
#include <map>
#include <string>

using namespace TouchCalibration;

struct Nvs {
    std::map<std::string,std::vector<uint8_t>> data;
    bool fail=false;
    unsigned writes=0;
    size_t getBytesLength(const char* k) { return data[k].size(); }
    size_t getBytes(const char* k,void* p,size_t n) {
        if (data[k].size()!=n) return 0;
        memcpy(p,data[k].data(),n);
        return n;
    }
    size_t putBytes(const char* k,const void* p,size_t n) {
        assert(!strcmp(k,"touch_cal0") || !strcmp(k,"touch_cal1"));
        if (fail) return 0;
        auto start=static_cast<const uint8_t*>(p);
        data[k].assign(start,start+n);
        ++writes;
        return n;
    }
} preferences;

bool g_DisplayAsleep=false, g_PcAsleep=false, g_ClockMode=false, g_DisplayDirty=false;
bool touchMenu=false, inputTest=false;
uint32_t g_Now=1000,g_HeartbeatTimeout=1000000,g_LastActivity=0,g_LastVolumeActivity=0;
SessionInfo g_SessionInfo;
SessionData g_Sessions[4];
ModeStates g_ModeStates;
Wizard calibration;
TouchUI::Pointer touchPointer;
TouchUI::Screen displayedTouchScreen{};
std::vector<TouchUI::Result> applied;
void ApplyTouch(const TouchUI::Result& r) { applied.push_back(r); }
namespace Display {
    bool InputTestVisible() { return inputTest; }
    uint8_t DeviceTheme() { return 8; }
    uint8_t ActiveDeviceTheme() { return calibration.active()?255:8; }
}
namespace Communications { void SendMediaControl(uint8_t) { assert(false); } }
#include "routing.inc"

// Synthetic panel with translation, scaling, optional reflections, skew and swap.
Raw panel(Point p,int flags=0) {
    int x=50+(flags&1 ? 319-p.x:p.x)*2+p.y/12;
    int y=19+(flags&2 ? 239-p.y:p.y)*3+p.x/15;
    if (flags&4) std::swap(x,y);
    return {uint16_t(x),uint16_t(y)};
}
void corners(Raw (&data)[5],int flags=0) {
    for (int i=0;i<5;i++) data[i]=panel(targets[i],flags);
}
void check(const Transform& transform,int flags) {
    for (int y=0;y<240;y+=5) for (int x=0;x<320;x+=5) {
        Point p{};
        assert(transform.map(panel({x,y},flags),TOUCH_ROTATION,p));
        assert(distance(x,p.x)<=1 && distance(y,p.y)<=1);
    }
}
void scan(uint32_t dt=25,int fingers=0,Raw raw={}) {
    testMillis=g_Now+=dt;
    testReport[1]=uint8_t(fingers);
    testReport[2]=raw.x>>8; testReport[3]=raw.x&255;
    testReport[4]=raw.y>>8; testReport[5]=raw.y&255;
    Input::Update(calibration.active());
    if (!ProcessCalibration()) ProcessTouch();
    displayedTouchScreen=CurrentTouchScreen();
}
void key(char k,KeyState state) {
    Input::keypad.report(k,state);
    scan();
}
void press(char k) { key(k,PRESSED); key(k,RELEASED); }
void enter() {
    key('M',PRESSED);
    scan(2999);
    assert(!calibration.active() && Input::g_ButtonEvent==Input::none);
    scan(1);
    assert(calibration.view().stage==Stage::Capture);
    key('M',RELEASED);
    assert(Input::g_ButtonEvent==Input::none);
}
void contact(Raw raw) {
    scan(25,1,raw); scan(25,1,raw); scan(25,1,raw); scan();
}
void five(int flags=0) {
    for (int i=0;i<5;i++) {
        assert(calibration.view().step==i);
        contact(panel(targets[i],flags));
    }
    assert(calibration.view().stage==Stage::Review);
}
int main(int argc,char** argv) {
    assert(argc==2);
    Input::Initialize();
    g_SessionInfo.mode=MODE_OUTPUT;
    displayedTouchScreen=CurrentTouchScreen();
    Raw data[5]{};
    Transform t;
    const std::string test=argv[1];
    if (test=="mapping") {
        for (int i=0;i<8;i++) {
            corners(data,i);
            assert(fit(data,t));
            check(t,i);
        }
        Point p{};
        assert(!t.map({4095,4095},3,p));
        assert(!t.map({1950,2000},3,p));
    } else if (test=="geometry") {
        assert(!fit(data,t));
        corners(data); std::swap(data[2],data[3]); assert(!fit(data,t));
        corners(data); data[4]=data[0]; assert(!fit(data,t));
        corners(data); data[0].x=4095; assert(!fit(data,t));
        corners(data); data[1]=data[0]; assert(!fit(data,t));
        assert(!storage().save(preferences,data,false) && !preferences.writes);
        enter();
        for (int i=0;i<4;i++) contact(panel(targets[i]));
        contact(panel(targets[0]));
        assert(calibration.view().stage==Stage::Capture && calibration.view().hint==Hint::Invalid);
        press('M'); assert(!preferences.writes);
    } else if (test=="persistence") {
        auto& nvs=preferences;
        Storage boot;
        boot.load(nvs); assert(!boot.current().custom);
        corners(data,5); assert(boot.save(nvs,data,false));
        boot=Storage{}; boot.load(nvs); check(boot.current(),5);
        corners(data,3); assert(boot.save(nvs,data,false));
        boot=Storage{}; boot.load(nvs); check(boot.current(),3);
        nvs.data["touch_cal1"][12]^=1;
        boot.load(nvs); check(boot.current(),5);
        nvs.data["touch_cal1"].resize(7);
        boot.load(nvs); check(boot.current(),5);
        assert(boot.save(nvs,data,true));
        boot.load(nvs); assert(!boot.current().custom);
        Point p{}; assert(boot.current().map({239,319},3,p) && p.x==319 && p.y==0);
        nvs.data["touch_cal0"].clear(); nvs.data["touch_cal1"].clear();
        boot.load(nvs); assert(!boot.current().custom);
    } else if (test=="sampling") {
        g_Now=UINT32_MAX-3800;
        enter();
        Raw p=panel(targets[0]);
        scan(25,1,p); scan(); assert(calibration.view().step==0);
        scan(25,1,p); scan(25,2,p); scan(25,1,p); scan();
        scan(25,1,p); scan(25,1,p); scan(25,1,p); scan(240);
        scan(25,1,p); scan(25,1,panel(targets[1])); scan();
        assert(calibration.view().step==0);
        for (int i=0;i<6;++i) scan(25,1,p);
        assert(calibration.view().hint==Hint::Lift && calibration.view().step==0);
        scan(); assert(calibration.view().step==1);
        scan(90001); assert(!calibration.active() && !preferences.writes);
        calibration.begin(g_Now,false);
        assert(calibration.view().stage==Stage::Missing);
        press('N'); assert(!calibration.active());
    } else if (test=="keys") {
        press('M'); assert(Input::g_ButtonEvent==Input::tap);
        Input::g_ButtonEvent=Input::none;
        enter();
        press(' '); press('+'); press('-');
        assert(!Input::g_EncoderSteps && Input::g_ButtonEvent==Input::none);
        five(7); assert(!preferences.writes);
        press('M');
        assert(calibration.view().stage==Stage::Saved && preferences.writes==1);
        scan(1500);
        assert(!calibration.active() && applied.empty() && Input::g_ButtonEvent==Input::none);
        storage()=Storage{}; storage().load(preferences);
        contact(panel({160,158},7));
        assert(applied.size()==1 && applied[0].hit.action==TouchUI::Action::Level &&
               applied[0].value==50);
    } else if (test=="offline") {
        g_SessionInfo.mode=MODE_SPLASH;
        scan(25,1,{220,230}); inputTest=true; scan();
        assert(!calibration.active());
        contact({220,230}); assert(calibration.active()); scan();
        five();
        scan(25,1,panel({42,97})); scan(25,1,panel({258,203})); scan();
        assert(!preferences.writes && calibration.view().stage==Stage::Review);
        contact(panel({162,202})); assert(calibration.view().stage==Stage::Capture);
        five(2); contact(panel({258,203},2));
        assert(preferences.writes==1 && calibration.view().stage==Stage::Saved);
        check(storage().current(),2);
    } else if (test=="cancel") {
        corners(data,1); assert(storage().save(preferences,data,false));
        enter(); five(6);
        preferences.fail=true; press('M');
        assert(calibration.view().hint==Hint::WriteFailed); check(storage().current(),1);
        preferences.fail=false;
        press('N'); assert(!calibration.active());
        enter(); press('P'); assert(calibration.view().stage==Stage::Restore);
        press('N'); check(storage().current(),1);
        enter(); press('P'); press('M');
        assert(calibration.view().stage==Stage::Restored);
        storage().load(preferences); assert(!storage().current().custom);
        scan(1500);
        enter(); scan(25,1,{81,160}); g_PcAsleep=true; scan(25,1,{81,160});
        assert(!calibration.active());
        g_PcAsleep=false; scan(25,1,{81,160}); scan();
        assert(applied.empty() && preferences.writes==2);
    } else return 2;
}
