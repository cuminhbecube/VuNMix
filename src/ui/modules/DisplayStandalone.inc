    // =========================================================
    static void dotAnimCB(void* var, int32_t v) {
        s_dotState = v % 4;
        if (s_splashDots) {
            const char* dots[] = {"", ".", "..", "..."};
            String txt = String("Waiting for connection") + dots[s_dotState];
            lv_label_set_text(s_splashDots, txt.c_str());
        }
    }

    void SplashScreen() {
        // Splash uses full screen (no shell)
        if (s_currentScreen != ScreenType::SPLASH) {
            FullReset();
            s_currentScreen = ScreenType::SPLASH;
        }

        if (!s_titleLabel) {
            // Centered glass panel
            lv_obj_t* panel = lv_obj_create(lv_scr_act());
            lv_obj_set_size(panel, 280, 140);
            lv_obj_align(panel, LV_ALIGN_CENTER, 0, -10);
            lv_obj_set_style_bg_color(panel, lv_color_hex(0x13161F), LV_PART_MAIN);
            lv_obj_set_style_bg_opa(panel, LV_OPA_COVER, LV_PART_MAIN);
            lv_obj_set_style_border_color(panel, lv_color_hex(COL_CYAN), LV_PART_MAIN);
            lv_obj_set_style_border_width(panel, 2, LV_PART_MAIN);
            lv_obj_set_style_border_opa(panel, LV_OPA_60, LV_PART_MAIN);
            lv_obj_set_style_radius(panel, 20, LV_PART_MAIN);
            lv_obj_set_style_shadow_color(panel, lv_color_hex(COL_CYAN), LV_PART_MAIN);
            lv_obj_set_style_shadow_width(panel, 40, LV_PART_MAIN);
            lv_obj_set_style_shadow_opa(panel, LV_OPA_30, LV_PART_MAIN);
            lv_obj_set_style_shadow_spread(panel, 5, LV_PART_MAIN);
            lv_obj_clear_flag(panel, LV_OBJ_FLAG_SCROLLABLE);

            // "VuNMix" title
            s_titleLabel = lv_label_create(panel);
            lv_obj_set_style_text_font(s_titleLabel, &lv_font_montserrat_36, LV_PART_MAIN);
            lv_obj_set_style_text_color(s_titleLabel, lv_color_hex(COL_CYAN), LV_PART_MAIN);
            lv_label_set_text(s_titleLabel, "VuNMix");
            lv_obj_align(s_titleLabel, LV_ALIGN_CENTER, 0, -15);

            // Divider line
            lv_obj_t* line = lv_obj_create(panel);
            lv_obj_set_size(line, 120, 2);
            lv_obj_align(line, LV_ALIGN_CENTER, 0, 12);
            lv_obj_set_style_bg_color(line, lv_color_hex(COL_CYAN), LV_PART_MAIN);
            lv_obj_set_style_bg_opa(line, LV_OPA_40, LV_PART_MAIN);
            lv_obj_set_style_border_width(line, 0, LV_PART_MAIN);

            // Animated dots text
            s_splashDots = lv_label_create(panel);
            lv_obj_set_style_text_font(s_splashDots, &lv_font_montserrat_14, LV_PART_MAIN);
            lv_obj_set_style_text_color(s_splashDots, lv_color_hex(0x8B949E), LV_PART_MAIN);
            lv_label_set_text(s_splashDots, "Waiting for connection");
            lv_obj_align(s_splashDots, LV_ALIGN_CENTER, 0, 35);

            lv_anim_init(&s_dotAnim);
            lv_anim_set_var(&s_dotAnim, s_splashDots);
            lv_anim_set_exec_cb(&s_dotAnim, dotAnimCB);
            lv_anim_set_values(&s_dotAnim, 0, 3);
            lv_anim_set_time(&s_dotAnim, 2000);
            lv_anim_set_repeat_count(&s_dotAnim, LV_ANIM_REPEAT_INFINITE);
            lv_anim_start(&s_dotAnim);
        }
    }

    // =========================================================
    // INFO SCREEN (Version)
    // =========================================================
    void InfoScreen(bool touchAvailable) {
        if (s_currentScreen != ScreenType::INFO) {
            FullReset();
            s_currentScreen = ScreenType::INFO;
        }
        if (!s_titleLabel) {
            s_titleLabel = lv_label_create(lv_scr_act());
            lv_obj_set_style_text_font(s_titleLabel, &lv_font_montserrat_36, LV_PART_MAIN);
            lv_obj_set_style_text_color(s_titleLabel, lv_color_hex(COL_CYAN), LV_PART_MAIN);
            lv_label_set_text(s_titleLabel, VERSION);
            lv_obj_align(s_titleLabel, LV_ALIGN_CENTER, 0, -16);

            s_subLabel = lv_label_create(lv_scr_act());
            lv_obj_set_style_text_font(s_subLabel, &lv_font_montserrat_14, LV_PART_MAIN);
            lv_obj_align(s_subLabel, LV_ALIGN_CENTER, 0, 22);
        }

        lv_obj_set_style_text_color(
            s_subLabel,
            touchAvailable ? lv_color_hex(COL_GREEN) : lv_color_hex(0xFF3333),
            LV_PART_MAIN
        );
        lv_label_set_text(
            s_subLabel,
            touchAvailable ? "TOUCH READY" : "TOUCH NOT FOUND"
        );
    }

    // =========================================================