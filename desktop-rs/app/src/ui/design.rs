//! Shared visual language for the Windows control center.
use eframe::egui::{Frame, *};
pub(super) const ICONS: [&str; 6] = [
    "\u{e80f}", "\u{e9e9}", "\u{e823}", "\u{e975}", "\u{e895}", "\u{e713}",
];
pub(super) const OUTPUT: &str = "\u{e767}";
pub(super) const INPUT: &str = "\u{e720}";
pub(super) const MUSIC: &str = "\u{e8d6}";
pub(super) const APPS: &str = "\u{e71d}";
pub(super) const USB: &str = "\u{e88e}";
pub(super) const RELOAD: &str = "\u{e72c}";
pub(super) const CHECK: &str = "\u{e73e}";
pub(super) const PC: &str = "\u{e7f4}";
pub(super) const PROFILE: &str = "\u{e77b}";

pub(super) fn fonts(ctx: &Context) {
    let mut f = FontDefinitions::default();
    for (key, file) in [
        ("Segoe", "segoeui.ttf"),
        ("Semibold", "seguisb.ttf"),
        ("Icons", "segmdl2.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(std::path::Path::new(r"C:\Windows\Fonts").join(file)) {
            f.font_data
                .insert(key.into(), FontData::from_owned(bytes).into());
            if key == "Segoe" {
                f.families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, key.into());
            }
        }
    }
    for key in ["Semibold", "Icons"] {
        let mut family = f.families[&FontFamily::Proportional].clone();
        if f.font_data.contains_key(key) {
            family.insert(0, key.into())
        }
        f.families.insert(FontFamily::Name(key.into()), family);
    }
    ctx.set_fonts(f)
}
pub(super) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Semibold".into()))
}
pub(super) fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Icons".into()))
}
pub(super) fn title(s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s).font(bold(size))
}
pub(super) fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub(super) fn color(ui: &Ui, dark: u32, light: u32) -> Color32 {
    if ui.visuals().panel_fill == Color32::BLACK {
        Color32::WHITE
    } else if ui.visuals().dark_mode {
        rgb(dark)
    } else {
        rgb(light)
    }
}
pub(super) fn accent(ui: &Ui) -> Color32 {
    ui.visuals().selection.stroke.color
}
pub(super) fn subtle(ui: &Ui) -> Color32 {
    color(ui, 0xa1b0c6, 0x52637b)
}
pub(super) fn purple(ui: &Ui) -> Color32 {
    color(ui, 0xb9a3ff, 0x6b42be)
}
pub(super) fn mint(ui: &Ui) -> Color32 {
    color(ui, 0x52dec0, 0x00755e)
}
pub(super) fn warm(ui: &Ui) -> Color32 {
    color(ui, 0xffbe6c, 0x925009)
}
pub(super) fn surface(ui: &Ui) -> Color32 {
    ui.visuals().window_fill
}
pub(super) fn tint(ui: &Ui, c: Color32) -> Color32 {
    if ui.visuals().panel_fill == Color32::BLACK {
        Color32::BLACK
    } else {
        surface(ui).lerp_to_gamma(c, 0.12)
    }
}
pub(super) fn theme(ctx: &Context, name: &str) {
    let dark = name != "Light";
    let hc = name == "High contrast";
    let mode = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(mode);
    let mut style = (*ctx.style_of(mode)).clone();
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let pick = |d, l, h| {
        rgb(if hc {
            h
        } else if dark {
            d
        } else {
            l
        })
    };
    let text = pick(0xf2f6fd, 0x172439, 0xffffff);
    let secondary = pick(0xc9d5e6, 0x334661, 0xffffff);
    let accent = pick(0x6ec6ff, 0x0064ae, 0x7dfaff);
    let edge = pick(0x2a364a, 0xdce3ed, 0xffffff);
    let selected = pick(0x183854, 0xddeeff, 0x004398);
    v.panel_fill = pick(0x101620, 0xf1f4f8, 0);
    v.window_fill = pick(0x1a2230, 0xffffff, 0);
    v.extreme_bg_color = pick(0x101722, 0xf3f6fb, 0);
    v.faint_bg_color = pick(0x222e40, 0xeef3f9, 0);
    v.hyperlink_color = accent;
    v.selection.bg_fill = selected;
    v.selection.stroke = Stroke::new(1.0_f32, accent);
    v.window_stroke = Stroke::new(1.0_f32, edge);
    v.slider_trailing_fill = true;
    v.interact_cursor = Some(CursorIcon::PointingHand);
    let fill = pick(0x293548, 0xeff4fb, 0);
    let hover = pick(0x34475f, 0xe1edfb, 0x003072);
    let border = pick(0x36445a, 0xd3deeb, 0xffffff);
    for (w, bg, fg, line) in [
        (&mut v.widgets.noninteractive, v.window_fill, text, edge),
        (&mut v.widgets.inactive, fill, secondary, border),
        (&mut v.widgets.hovered, hover, text, accent),
        (&mut v.widgets.active, selected, text, accent),
        (&mut v.widgets.open, selected, accent, accent),
    ] {
        w.bg_fill = bg;
        w.weak_bg_fill = bg;
        w.fg_stroke = Stroke::new(1.5_f32, fg);
        w.bg_stroke = Stroke::new(1.0_f32, line);
        w.corner_radius = 7.into();
        w.expansion = 0.;
    }
    style.visuals = v;
    style.spacing.item_spacing = vec2(10., 9.);
    style.spacing.interact_size = vec2(36., 29.);
    style.spacing.button_padding = vec2(12., 5.);
    style.spacing.slider_width = 205.;
    style.spacing.icon_width = 17.;
    style.spacing.icon_width_inner = 12.;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.));
    style.text_styles.insert(TextStyle::Button, bold(13.5));
    style.text_styles.insert(TextStyle::Heading, bold(26.));
    ctx.set_style_of(mode, style);
}

pub(super) fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(surface(ui))
        .stroke(ui.visuals().window_stroke)
        .corner_radius(14)
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(9., 8.);
            body(ui)
        });
}
pub(super) fn heading(ui: &mut Ui, s: &str) {
    ui.label(title(s, 17.));
}
pub(super) fn caption(ui: &mut Ui, s: impl Into<String>) {
    ui.colored_label(subtle(ui), s.into());
}
pub(super) fn single(ui: &mut Ui, text: RichText, tip: &str, width: f32) {
    ui.allocate_ui_with_layout(
        vec2(width.max(8.), 22.),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(width.max(8.));
            ui.add(Label::new(text).truncate()).on_hover_text(tip);
        },
    );
}
pub(super) fn chip(ui: &mut Ui, s: &str, selected: bool) -> bool {
    let mut b = Button::new(title(s, 13.5).color(if selected { accent(ui) } else { subtle(ui) }))
        .selected(selected)
        .corner_radius(7)
        .min_size(vec2(0., 30.));
    if selected {
        b = b
            .fill(ui.visuals().selection.bg_fill)
            .stroke(Stroke::new(1.0_f32, accent(ui)))
    }
    ui.add(b).clicked()
}
pub(super) fn action(ui: &mut Ui, s: &str) -> bool {
    let fg = if ui.visuals().dark_mode {
        rgb(0x061b2c)
    } else {
        Color32::WHITE
    };
    let fill = accent(ui);
    ui.add(
        Button::new(title(s, 14.).color(fg))
            .fill(fill)
            .stroke(Stroke::NONE)
            .min_size(vec2(118., 34.)),
    )
    .clicked()
}
pub(super) fn glyph(ui: &mut Ui, s: &str, c: Color32, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size + 2.), Sense::hover());
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, s, icon_font(size), c);
}
pub(super) fn tile(ui: &mut Ui, s: &str, c: Color32, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(r, 10, tint(ui, c));
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        s,
        icon_font(size * 0.51),
        c,
    );
}
pub(super) fn section(ui: &mut Ui, icon: &str, name: &str) {
    ui.horizontal(|ui| {
        glyph(ui, icon, accent(ui), 18.);
        heading(ui, name);
    });
}
pub(super) fn link(ui: &mut Ui, s: &str) -> bool {
    ui.add(Button::new(title(s, 13.5).color(accent(ui))).frame(false))
        .clicked()
}
pub(super) fn icon_button(ui: &mut Ui, icon: &str, tip: &str, primary: bool) -> bool {
    let bg = if primary {
        accent(ui)
    } else {
        ui.visuals().widgets.inactive.bg_fill
    };
    let fg = if primary {
        if ui.visuals().dark_mode {
            rgb(0x051930)
        } else {
            Color32::WHITE
        }
    } else {
        ui.visuals().text_color()
    };
    let size = if primary { 40. } else { 34. };
    ui.add_sized(
        [size, size],
        Button::new(RichText::new(icon).font(icon_font(15.)).color(fg))
            .fill(bg)
            .stroke(Stroke::NONE)
            .corner_radius(22),
    )
    .on_hover_text(tip)
    .clicked()
}
pub(super) fn tabs(ui: &mut Ui, labels: &[&str], selected: &mut usize) {
    let width = (ui.available_width() - 4. * (labels.len() - 1) as f32) / labels.len() as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (i, name) in labels.iter().enumerate() {
            let active = *selected == i;
            let c = if active { accent(ui) } else { subtle(ui) };
            let b = Button::new(title(*name, 14.).color(c))
                .selected(active)
                .frame(active)
                .corner_radius(8);
            let r = ui.add_sized([width, 36.], b);
            if r.clicked() {
                *selected = i
            }
            if active {
                let line =
                    Rect::from_center_size(r.rect.center_bottom() - vec2(0., 1.), vec2(38., 3.));
                ui.painter().rect_filled(line, 2, c);
            }
        }
    });
}
pub(super) fn nav(ui: &mut Ui, icon: &str, s: &str, active: bool, narrow: bool) -> bool {
    let width = ui.available_width();
    let r = ui
        .add_sized([width, 39.], Button::new("").frame(false))
        .on_hover_text(s);
    r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), active, s));
    let rect = r.rect;
    let fg = if active {
        accent(ui)
    } else if r.hovered() || r.has_focus() {
        ui.visuals().text_color()
    } else {
        color(ui, 0xb8c6db, 0x42536c)
    };
    if active || r.hovered() || r.has_focus() {
        ui.painter().rect_filled(
            rect,
            9,
            if active {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().faint_bg_color
            },
        );
    }
    if active {
        ui.painter().rect_filled(
            Rect::from_center_size(rect.left_center() + vec2(2., 0.), vec2(3., 19.)),
            2,
            fg,
        );
    }
    let center = if narrow {
        rect.center()
    } else {
        rect.left_center() + vec2(24., 0.)
    };
    ui.painter()
        .text(center, Align2::CENTER_CENTER, icon, icon_font(17.), fg);
    if !narrow {
        ui.painter().text(
            rect.left_center() + vec2(47., 0.),
            Align2::LEFT_CENTER,
            s,
            bold(14.5),
            fg,
        );
    }
    r.clicked()
}
