// Shared offline keypad and coordinate diagnostics for all themes.
    void KeyTestScreen() {
        if (s_currentScreen != ScreenType::KEY_TEST) {
            FullReset();
            s_currentScreen = ScreenType::KEY_TEST;

            // Build the keypad grid
            s_keyGrid = lv_obj_create(lv_scr_act());
            lv_obj_set_size(s_keyGrid, SW, SH);
            lv_obj_set_pos(s_keyGrid, 0, 0);
            lv_obj_set_style_bg_color(s_keyGrid, lv_color_hex(COL_BG), LV_PART_MAIN);
            lv_obj_set_style_pad_all(s_keyGrid, 0, LV_PART_MAIN);
            lv_obj_set_style_border_width(s_keyGrid, 0, LV_PART_MAIN);
            lv_obj_clear_flag(s_keyGrid, LV_OBJ_FLAG_SCROLLABLE);

            int btnW = 72;
            int btnH = 62;
            int gapX = 15;
            int gapY = 10;
            int startX = (SW - (3*btnW + 2*gapX)) / 2;
            int startY = 44;

            const char* keyNames[6] = {"P", "M", "N", "-", "SPC", "+"};
            for (int i=0; i<6; i++) {
                int row = i / 3;
                int col = i % 3;
                s_keyBoxes[i] = lv_obj_create(s_keyGrid);
                lv_obj_set_size(s_keyBoxes[i], btnW, btnH);
                lv_obj_set_pos(s_keyBoxes[i], startX + col * (btnW + gapX), startY + row * (btnH + gapY));

                lv_obj_set_style_bg_color(s_keyBoxes[i], lv_color_hex(0x2A2A2F), LV_PART_MAIN);
                lv_obj_set_style_bg_opa(s_keyBoxes[i], LV_OPA_COVER, LV_PART_MAIN);
                lv_obj_set_style_border_color(s_keyBoxes[i], lv_color_hex(0x404040), LV_PART_MAIN);
                lv_obj_set_style_border_width(s_keyBoxes[i], 2, LV_PART_MAIN);
                lv_obj_set_style_radius(s_keyBoxes[i], 16, LV_PART_MAIN);
                lv_obj_clear_flag(s_keyBoxes[i], LV_OBJ_FLAG_SCROLLABLE);

                lv_obj_t* lbl = lv_label_create(s_keyBoxes[i]);
                lv_label_set_text(lbl, keyNames[i]);
                lv_obj_set_style_text_color(lbl, lv_color_hex(0x8B949E), LV_PART_MAIN);
                lv_obj_set_style_text_font(lbl, &lv_font_montserrat_14, LV_PART_MAIN);
                lv_obj_center(lbl);
            }

            s_titleLabel = lv_label_create(s_keyGrid);
            lv_label_set_text(s_titleLabel, "INPUT TEST");
            lv_obj_set_style_text_color(s_titleLabel, lv_color_hex(COL_CYAN), LV_PART_MAIN);
            lv_obj_set_style_text_font(s_titleLabel, &lv_font_montserrat_14, LV_PART_MAIN);
            lv_obj_align(s_titleLabel, LV_ALIGN_TOP_LEFT, 10, 12);
            const auto& b=TouchCalibration::launchButton;
            lv_obj_t* launch=lv_label_create(s_keyGrid);
            lv_obj_set_style_text_font(launch, &lv_font_montserrat_14, LV_PART_MAIN);
            lv_obj_set_style_text_color(launch, lv_color_hex(0x081819), LV_PART_MAIN);
            lv_obj_set_style_bg_color(launch, lv_color_hex(0x68E4CF), LV_PART_MAIN);
            lv_obj_set_style_bg_opa(launch, LV_OPA_COVER, LV_PART_MAIN);
            lv_obj_set_style_radius(launch, 7, LV_PART_MAIN);
            lv_obj_set_style_text_align(launch, LV_TEXT_ALIGN_CENTER, LV_PART_MAIN);
            lv_obj_set_style_pad_top(launch, 10, LV_PART_MAIN);
            lv_obj_set_size(launch,b.w,b.h);
            lv_obj_set_pos(launch,b.x,b.y);
            lv_label_set_text(launch,"Calibrate");

            s_touchStatusLabel = lv_label_create(s_keyGrid);
            lv_obj_set_style_text_font(s_touchStatusLabel, &lv_font_montserrat_14, LV_PART_MAIN);
            lv_obj_align(s_touchStatusLabel, LV_ALIGN_BOTTOM_MID, 0, -35);

            s_touchEventLabel = lv_label_create(s_keyGrid);
            lv_obj_set_style_text_font(s_touchEventLabel, &lv_font_montserrat_14, LV_PART_MAIN);
            lv_obj_set_style_text_color(s_touchEventLabel, lv_color_hex(COL_ON_SURFACE_V), LV_PART_MAIN);
            lv_obj_align(s_touchEventLabel, LV_ALIGN_BOTTOM_MID, 0, -17);

            s_touchRawLabel = lv_label_create(s_keyGrid);
            lv_obj_set_style_text_font(s_touchRawLabel, &lv_font_montserrat_10, LV_PART_MAIN);
            lv_obj_set_style_text_color(s_touchRawLabel, lv_color_hex(0x8B949E), LV_PART_MAIN);
            lv_obj_align(s_touchRawLabel, LV_ALIGN_BOTTOM_MID, 0, -1);

            s_touchDot = lv_obj_create(s_keyGrid);
            lv_obj_remove_style_all(s_touchDot);
            lv_obj_set_size(s_touchDot, 13, 13);
            lv_obj_set_style_radius(s_touchDot, LV_RADIUS_CIRCLE, LV_PART_MAIN);
            lv_obj_set_style_bg_color(s_touchDot, lv_color_hex(0x00E8BF), LV_PART_MAIN);
            lv_obj_set_style_bg_opa(s_touchDot, LV_OPA_COVER, LV_PART_MAIN);
            lv_obj_set_style_border_color(s_touchDot, lv_color_hex(0xFFFFFF), LV_PART_MAIN);
            lv_obj_set_style_border_width(s_touchDot, 2, LV_PART_MAIN);
            lv_obj_clear_flag(s_touchDot, LV_OBJ_FLAG_SCROLLABLE | LV_OBJ_FLAG_CLICKABLE);
        }

        TouchUI::Point point{};
        bool contact = Input::LastTouchFingers() == 1 &&
            TouchCalibration::map(Input::LastTouchX(), Input::LastTouchY(), TOUCH_ROTATION, point);
        if (contact) {
            char location[36];
            snprintf(location, sizeof(location), "X %d    Y %d", point.x, point.y);
            lv_label_set_text(s_titleLabel, location);
            lv_obj_set_pos(s_touchDot, point.x-6, point.y-6);
            lv_obj_clear_flag(s_touchDot, LV_OBJ_FLAG_HIDDEN);
        } else {
            lv_label_set_text(s_titleLabel, "INPUT TEST");
            lv_obj_add_flag(s_touchDot, LV_OBJ_FLAG_HIDDEN);
        }

        // Update key colors based on state
        for (int i=0; i<6; i++) {
            if (s_keyBoxes[i]) {
                if (Input::g_RawKeyStates[i]) {
                    lv_obj_set_style_border_color(s_keyBoxes[i], lv_color_hex(0xFFFFFF), LV_PART_MAIN);
                    lv_obj_set_style_border_width(s_keyBoxes[i], 3, LV_PART_MAIN);
                    lv_obj_t* lbl = lv_obj_get_child(s_keyBoxes[i], 0);
                    if (lbl) lv_obj_set_style_text_color(lbl, lv_color_hex(0xFFFFFF), LV_PART_MAIN);
                } else {
                    lv_obj_set_style_border_color(s_keyBoxes[i], lv_color_hex(0x404040), LV_PART_MAIN);
                    lv_obj_set_style_border_width(s_keyBoxes[i], 2, LV_PART_MAIN);
                    lv_obj_t* lbl = lv_obj_get_child(s_keyBoxes[i], 0);
                    if (lbl) lv_obj_set_style_text_color(lbl, lv_color_hex(0x8B949E), LV_PART_MAIN);
                }
            }
        }

        if (s_touchStatusLabel) {
            bool ready = Input::TouchAvailable();
            lv_obj_set_style_text_color(
                s_touchStatusLabel,
                ready ? lv_color_hex(COL_GREEN) : lv_color_hex(0xFF3333),
                LV_PART_MAIN
            );
            lv_label_set_text(s_touchStatusLabel, ready ? "TOUCH READY    /    Hold M 3s" : "TOUCH NOT FOUND");
        }

        if (s_touchEventLabel) {
            const char *eventText = "---";
            switch (Input::LastTouchEvent()) {
                case Input::TouchEvent::Tap:        eventText = "LAST: TAP"; break;
                case Input::TouchEvent::DoubleTap:  eventText = "LAST: DOUBLE TAP"; break;
                case Input::TouchEvent::LongPress:  eventText = "LAST: LONG PRESS"; break;
                case Input::TouchEvent::SwipeLeft:  eventText = "LAST: SWIPE LEFT"; break;
                case Input::TouchEvent::SwipeRight: eventText = "LAST: SWIPE RIGHT"; break;
                case Input::TouchEvent::SwipeUp:    eventText = "LAST: SWIPE UP"; break;
                case Input::TouchEvent::SwipeDown:  eventText = "LAST: SWIPE DOWN"; break;
                default: break;
            }
            lv_label_set_text(s_touchEventLabel, eventText);
        }

        if (s_touchRawLabel) {
            char rawText[64];
            snprintf(
                rawText,
                sizeof(rawText),
                "RAW:%02X F:%u X:%u Y:%u INT:%u",
                Input::LastTouchRawGesture(),
                Input::LastTouchFingers(),
                Input::LastTouchX(),
                Input::LastTouchY(),
                Input::TouchIntActive() ? 1 : 0
            );
            lv_label_set_text(s_touchRawLabel, rawText);
        }
    }
