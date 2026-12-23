#pragma once

#include "ui/TouchCalibration.h"

namespace TouchCalibration {
// Non-blocking. The main loop continues servicing USB, time sync and LEDs.
// Only the current target advances on a stable single-finger release.
class Wizard {
    View ui{};
    Raw points[5]{};
    Transform candidate{};
    bool down=false, blocked=false;
    uint32_t lastActivity=0, started=0, lastReport=0, sumX=0, sumY=0;
    Raw first{};
    uint8_t samples=0;
    char button=0;

    void waitForLift() {
        blocked=true; down=false; ui.contact=false; button=0;
    }
    void reject() {
        waitForLift();
        if (ui.stage==Stage::Capture) ui.hint=Hint::Retry;
    }
    static char reviewKey(Point p) {
        const char keys[]={'N','-','M'};
        for (int i=0;i<3;i++) if (reviewButtons[i].has(p)) return keys[i];
        return 0;
    }
    void capture(Raw p,uint32_t now) {
        if (!down) {
            first=p; started=now; sumX=sumY=0; samples=0;
            down=true; ui.hint=Hint::Holding;
        }
        if (distance(first.x,p.x)>14 || distance(first.y,p.y)>14) { reject(); return; }
        if (samples<64) { sumX+=p.x; sumY+=p.y; ++samples; }
        if (samples>=3 && uint32_t(now-started)>=45U) ui.hint=Hint::Lift;
    }
    void finishPoint() {
        if (ui.hint!=Hint::Lift) { ui.hint=Hint::Retry; return; }
        points[ui.step]={uint16_t((sumX+samples/2)/samples),uint16_t((sumY+samples/2)/samples)};
        ui.hint=Hint::Ready;
        if (++ui.step<5) return;
        ui.step=0;
        if (fit(points,candidate)) ui.stage=Stage::Review;
        else ui.hint=Hint::Invalid;
    }
public:
    bool active() const { return ui.stage!=Stage::Off; }
    const View& view() const { return ui; }
    void cancel() { ui={}; waitForLift(); }
    void begin(uint32_t now,bool available) {
        cancel();
        ui.stage=available ? Stage::Capture : Stage::Missing;
        lastActivity=lastReport=now;
    }

    // M accepts only a reviewed fit or an explicit factory-reset prompt.
    // A save failure leaves the previous transform active and permits retry.
    template<class Nvs>
    void key(char k,uint32_t now,Nvs& nvs) {
        if (!active() || !k) return;
        if (k=='N') { cancel(); return; }
        if (ui.stage==Stage::Saved || ui.stage==Stage::Restored) return;
        if (k=='P') {
            ui={}; ui.stage=Stage::Restore; waitForLift();
        } else if (k=='-' && ui.stage!=Stage::Missing) {
            begin(now,true);
        } else if (k=='M' && (ui.stage==Stage::Review || ui.stage==Stage::Restore)) {
            const bool factory=ui.stage==Stage::Restore;
            if (storage().save(nvs,points,factory)) {
                ui={}; ui.stage=factory ? Stage::Restored : Stage::Saved;
            } else ui.hint=Hint::WriteFailed;
            waitForLift();
        } else return;
        lastActivity=now;
    }

    template<class Nvs>
    void update(uint32_t now,bool fresh,uint8_t fingers,Raw p,char pressed,Nvs& nvs) {
        if (!active()) return;
        const bool done=ui.stage==Stage::Saved || ui.stage==Stage::Restored;
        if (uint32_t(now-lastActivity)>=(done ? 1400U : 90000U)) { cancel(); return; }
        if (done) return;
        if (pressed) { key(pressed,now,nvs); return; }
        if (down && uint32_t(now-lastReport)>220U) reject();
        if (!fresh) return;
        lastReport=now;
        if (!fingers) {
            if (down) {
                down=false; ui.contact=false;
                if (ui.stage==Stage::Capture) finishPoint();
                else if (ui.stage==Stage::Review && button) key(button,now,nvs);
            }
            blocked=false; button=0;
            return;
        }
        if (blocked) return;
        if (fingers!=1 || !usable(p)) { reject(); return; }
        if (!down) lastActivity=now;
        if (ui.stage==Stage::Capture) capture(p,now);
        else if (ui.stage==Stage::Review) {
            Point mapped{};
            if (!candidate.map(p,0,mapped)) { reject(); return; }
            if (!down) { button=reviewKey(mapped); down=true; }
            else if (button!=reviewKey(mapped)) button=0;
            ui.cursor=mapped; ui.contact=true;
        }
    }
};
} // namespace TouchCalibration
