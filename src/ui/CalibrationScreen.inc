// One shared, theme-independent calibration screen. Drawing and hit testing
// use the same target positions and review button rectangles.
static void drawCalibration(lv_obj_t* root,const TouchCalibration::View& state) {
    using namespace v;
    using namespace TouchCalibration;
    constexpr uint32_t bg=0x0C151E, ink=0xF1F8FF, muted=0xA9BAC9, mint=0x65E4C7,
                       lineColor=0x29394B, warning=0xFFBA70;
    reset(root,bg);
    auto center=[&](int y,const char* label,const lv_font_t* font,uint32_t color) {
        text(root,5,y,310,label,font,color,LV_TEXT_ALIGN_CENTER);
    };
    auto target=[&](Point p,bool held) {
        const auto color=held ? mint : 0xFFBE70;
        box(root,p.x-20,p.y-20,41,41,color,21);
        box(root,p.x-17,p.y-17,35,35,bg,18);
        box(root,p.x-23,p.y-1,47,3,color,1);
        box(root,p.x-1,p.y-23,3,47,color,1);
        box(root,p.x-5,p.y-5,11,11,ink,6);
    };
    if (state.stage==Stage::Capture) {
        const bool middle=state.step==4;
        const int y=middle?14:59;
        center(y,fmt("TOUCH SETUP     %u / 5",state.step+1),f14,mint);
        for (int i=0;i<5;++i)
            box(root,96+i*26,y+24,22,4,i<=state.step ? mint : lineColor,2);
        const bool held=state.hint==Hint::Lift;
        const bool retry=state.hint==Hint::Retry || state.hint==Hint::Invalid;
        const char* title=held ? "Lift your finger" : state.hint==Hint::Holding ? "Hold still" :
            state.hint==Hint::Invalid ? "Check failed" : retry ? "Try this point again" : "Touch the cross";
        center(y+37,title,f20,held?mint:ink);
        center(middle?155:127,state.hint==Hint::Invalid ? "Start again at the first cross" :
               retry ? "Use one finger and hold still" : "Hold until the cross turns green",f14,retry?warning:muted);
        center(middle?198:159,"N   Cancel       /       P   Reset",f12,muted);
        target(targets[state.step],held);
        return;
    }

    const bool failed=state.hint==Hint::WriteFailed;
    if (state.stage==Stage::Review) {
        center(10,"Check touch position",f20,ink);
        center(39,failed?"Save failed. Retry or cancel.":"Move a finger across the grid",f14,failed?warning:muted);
        box(root,8,65,304,108,0x142433,8);
        for (int i=0;i<7;i++) box(root,40+i*40,66,1,106,lineColor);
        for (int i=0;i<3;i++) box(root,9,79+i*40,302,1,lineColor);
        if (state.contact)
            center(110,fmt("X %u    Y %u",state.cursor.x,state.cursor.y),f16,mint);
        else center(110,"Check alignment before saving",f14,muted);
        const char* label[]={"Cancel","Retry","Save"};
        const char* keys[]={"N","-","M"};
        for (int i=0;i<3;i++) {
            const auto& b=reviewButtons[i];
            box(root,b.x,b.y,b.w,b.h,i==2?mint:lineColor,8);
            text(root,b.x,b.y+5,b.w,label[i],f16,i==2?bg:ink,LV_TEXT_ALIGN_CENTER);
            text(root,b.x,b.y+26,b.w,keys[i],f12,i==2?bg:muted,LV_TEXT_ALIGN_CENTER);
        }
        if (state.contact) {
            auto p=state.cursor;
            box(root,p.x-9,p.y-9,19,19,ink,10);
            box(root,p.x-7,p.y-7,15,15,0x00C991,8);
        }
        return;
    }

    center(36,"TOUCH SETUP",f14,mint);
    if (state.stage==Stage::Restore) {
        center(76,"Reset calibration?",f20,ink);
        center(114,failed?"Save failed. Try again.":"Use the factory touch mapping",f14,failed?warning:muted);
        center(172,"N   Cancel         M   Confirm",f16,mint);
    } else if (state.stage==Stage::Missing) {
        center(82,"Touch not found",f20,warning);
        center(117,"Check CST816S and restart",f14,muted);
        center(172,"N   Exit        P   Reset",f16,ink);
    } else {
        center(88,state.stage==Stage::Saved?"Calibration saved":"Factory mapping restored",f20,ink);
        center(127,"Retained after power off",f14,muted);
    }
}
