"""Device appearance controls. All methods run on the existing Tk UI thread."""
import tkinter as tk
import customtkinter as ctk

from device_theme import ThemeSyncSnapshot
from device_theme_preview import THEME_SCENES, load_theme_preview
import fluent_theme as style
from protocol import DeviceTheme, DEVICE_THEME_NAMES


class DeviceThemeViewsMixin:
    def _build_device_views(self, parent):
        self._fluent_header(parent, "Device")
        self._device_page_var = tk.StringVar(value="Appearance")
        self._device_switcher = ctk.CTkSegmentedButton(
            parent, values=["Appearance", "Lighting & standby"],
            variable=self._device_page_var, command=self._show_device_page,
            height=32, font=ctk.CTkFont(size=13),
        )
        self._device_switcher.pack(fill="x", padx=16, pady=(0, 10))
        self._device_pages_host = ctk.CTkFrame(parent, fg_color="transparent")
        self._device_pages_host.pack(fill="both", expand=True)
        self._device_appearance_page = ctk.CTkFrame(self._device_pages_host, fg_color="transparent")
        self._device_lighting_page = ctk.CTkFrame(self._device_pages_host, fg_color="transparent")
        self._build_device_theme_selector(self._device_appearance_page)
        self._show_device_page("Appearance")
        return self._device_lighting_page

    def _show_device_page(self, name):
        for key, page in (("Appearance", self._device_appearance_page),
                          ("Lighting & standby", self._device_lighting_page)):
            if name == key:
                page.pack(fill="both", expand=True)
            else:
                page.pack_forget()

    def _build_device_theme_selector(self, parent):
        desired = getattr(self.config, "device_theme_id", None)
        # Empty preserves an unset preference; the visible choice can follow
        # the queried device without turning that observation into user intent.
        self._device_theme_var = tk.StringVar(value="" if desired is None else str(desired))
        self._device_theme_choice_var = tk.StringVar(value=str(desired or 0))
        self._device_theme_name_var = tk.StringVar(value=DEVICE_THEME_NAMES[desired or 0])
        self._device_theme_summary_var = tk.StringVar()
        self._device_theme_status_var = tk.StringVar()
        self._device_theme_image_key = None
        self._device_theme_preview_size = (320, 240)

        status = ctk.CTkFrame(parent, fg_color="transparent")
        status.pack(side="bottom", fill="x", padx=16, pady=(4, 8))
        ctk.CTkLabel(status, textvariable=self._device_theme_summary_var, anchor="w",
                     height=20, font=ctk.CTkFont(size=12), text_color=style.TEXT).pack(fill="x")
        detail = ctk.CTkFrame(status, fg_color="transparent")
        detail.pack(fill="x")
        self._device_theme_retry_button = ctk.CTkButton(
            detail, text="Retry", width=66, height=32,
            command=self._retry_device_theme,
        )
        self._device_theme_retry_button.pack(side="right", padx=(10, 0))
        self._device_theme_status_label = ctk.CTkLabel(
            detail, textvariable=self._device_theme_status_var, anchor="w", justify="left",
            height=32, wraplength=390, font=ctk.CTkFont(size=12), text_color=style.MUTED,
        )
        self._device_theme_status_label.pack(side="left", fill="x", expand=True)
        self._device_theme_status_width = None
        def resize_status(_event):
            # CTkLabel.bind targets the text child, whose requested width can
            # shrink after wrapping. Measure the stable containing row instead.
            scale = ctk.ScalingTracker.get_widget_scaling(detail)
            width = max(160, int(detail.winfo_width() / scale) - 80)
            if width != self._device_theme_status_width:
                self._device_theme_status_width = width
                self._device_theme_status_label.configure(wraplength=width)
        detail.bind("<Configure>", resize_status)

        self._device_theme_detail = False
        self._device_theme_page = None
        self._device_gallery_key = None
        self._device_theme_scene = tk.StringVar(value=THEME_SCENES[0])
        nav = ctk.CTkFrame(parent, fg_color="transparent")
        nav.pack(fill="x", padx=16, pady=(0, 4))

        def nav_button(label, command, width):
            button = ctk.CTkButton(nav, text=label, command=command, width=width, height=30)
            button.pack(side="left", padx=(0, 5))
            self._enable_theme_keys(button)
            return button

        self._device_back = nav_button("All", self._show_theme_gallery, 56)
        nav_button("<", lambda: self._turn_theme_page(-1), 34)
        self._device_page_label = ctk.CTkLabel(nav, text="", width=97, font=ctk.CTkFont(size=12))
        self._device_page_label.pack(side="left")
        nav_button(">", lambda: self._turn_theme_page(1), 34)
        self._follow_theme_button = nav_button("Follow device", self._follow_device_theme, 108)
        self._scene_menu = ctk.CTkOptionMenu(
            nav, values=list(THEME_SCENES), width=98, height=30, variable=self._device_theme_scene,
            command=lambda _scene: self._refresh_device_theme())
        self._device_theme_content = content = ctk.CTkFrame(parent, fg_color="transparent")
        content.pack(fill="both", expand=True, padx=16)
        self._device_theme_image_label = ctk.CTkLabel(content, text="", width=1, height=1)
        self._device_theme_buttons = []
        for pos in range(8):
            tile = ctk.CTkButton(
                content, text="", compound="top", fg_color=style.CARD, border_color=style.BORDER,
                border_width=2, border_spacing=3, corner_radius=7,
                font=ctk.CTkFont(size=12), command=lambda i=pos: self._open_theme_tile(i),
            )
            self._enable_theme_keys(tile)
            self._device_theme_buttons.append(tile)
        content.bind("<Configure>", self._resize_device_theme_preview)
        self._refresh_device_theme()

    @staticmethod
    def _enable_theme_keys(button):
        # CTk buttons use a frame, canvas and label. Put the outer frame in
        # the native Tk focus chain and invoke the same action for keyboard users.
        button.tk.call(button._w, "configure", "-takefocus", 1)
        for key in ("<Return>", "<space>"):
            tk.Misc.bind(button, key, lambda _event: button.invoke())
        tk.Misc.bind(button, "<FocusIn>", lambda _event: button.configure(border_color=style.TEXT))
        tk.Misc.bind(button, "<FocusOut>", lambda _event: button.configure(
            border_color=style.ACCENT if getattr(button, "_chosen", False) else style.BORDER))

    def _resize_device_theme_preview(self, _event=None):
        self._refresh_device_theme()

    def _open_theme_tile(self, pos):
        self._choose_device_theme(self._device_theme_page * self._device_page_size + pos)

    def _turn_theme_page(self, step):
        if self._device_theme_detail:
            self._choose_device_theme((int(self._device_theme_choice_var.get()) + step)
                                      % len(DEVICE_THEME_NAMES))
        else:
            count = len(DEVICE_THEME_NAMES) // self._device_page_size
            self._device_theme_page = (self._device_theme_page + step) % count
            self._refresh_device_theme()

    def _show_theme_gallery(self):
        self._device_theme_page = None
        self._device_theme_detail = False
        self._refresh_device_theme()

    def _follow_device_theme(self):
        self._device_theme_var.set("")
        self._show_theme_gallery()

    def _choose_device_theme(self, theme_id):
        self._device_theme_var.set(str(int(DeviceTheme(theme_id))))
        self._device_theme_detail = True
        self._refresh_device_theme()

    def _render_device_gallery(self, shown):
        content = self._device_theme_content
        scale = ctk.ScalingTracker.get_widget_scaling(content)
        w = max(1, int(content.winfo_width() / scale))
        h = max(1, int(content.winfo_height() / scale))
        cols = 4 if w >= 625 and h >= 270 else 2
        page_size = cols * 2
        if self._device_theme_page is None or page_size != getattr(self, "_device_page_size", None):
            self._device_theme_page = shown // page_size
        self._device_page_size = page_size
        page = self._device_theme_page
        scene = self._device_theme_scene.get()
        key = (shown, page, w, h, self._device_theme_detail, scene, scale)
        if key == self._device_gallery_key:
            return
        self._device_gallery_key = key
        width = max(4, min(320, w-10, (h-8)*4//3)//4*4)
        self._device_theme_preview_size = (width, width*3//4)
        self._device_theme_image_key = (shown, self._device_theme_preview_size, scene)
        self._device_back.configure(state="normal" if self._device_theme_detail else "disabled")
        if self._device_theme_detail:
            for tile in self._device_theme_buttons:
                tile.place_forget()
            self._scene_menu.pack(side="right")
            self._device_page_label.configure(text=DEVICE_THEME_NAMES[shown])
            raster = load_theme_preview(shown, scene)
            self._device_theme_image = ctk.CTkImage(
                light_image=raster, dark_image=raster, size=self._device_theme_preview_size)
            self._device_theme_image_label.configure(
                image=self._device_theme_image, width=width, height=width*3//4)
            self._device_theme_image_label.place(relx=.5, rely=.5, anchor="center")
            return
        self._device_theme_image_label.place_forget()
        self._scene_menu.pack_forget()
        self._device_page_label.configure(text=f"{page+1} / {len(DEVICE_THEME_NAMES)//page_size}")
        thumb = max(4, min(160, w//cols-24, (h//2-44)*4//3)//4*4)
        for pos, tile in enumerate(self._device_theme_buttons):
            if pos >= page_size or w < 50 or h < 50:
                tile.place_forget()
                continue
            index = page*page_size + pos
            selected = index == shown
            raster = load_theme_preview(index)
            image = ctk.CTkImage(light_image=raster, dark_image=raster, size=(thumb, thumb*3//4))
            tile._chosen = selected
            tile.configure(image=image, text=("✓ " if selected else "") + DEVICE_THEME_NAMES[index],
                           text_color=style.ACCENT if selected else style.TEXT, fg_color=style.INPUT if selected else style.CARD,
                           border_color=style.ACCENT if selected else style.BORDER)
            tile.place(relx=(pos % cols + .5)/cols, rely=(pos//cols + .5)/2, anchor="center",
                       relwidth=1/cols - 8/w, relheight=.5 - 8/h)

    def _retry_device_theme(self):
        coordinator = getattr(self.controller, "theme_sync", None)
        if coordinator is not None:
            coordinator.retry()
        self._refresh_device_theme()

    def _refresh_device_theme(self):
        if not hasattr(self, "_device_theme_var"):
            return
        coordinator = getattr(self.controller, "theme_sync", None)
        state = coordinator.snapshot() if coordinator is not None else None
        if not isinstance(state, ThemeSyncSnapshot):
            state = None
        confirmed = state.confirmed_id if state else None
        draft = self._device_theme_var.get()
        shown = int(draft) if draft else confirmed if confirmed is not None else 0
        self._device_theme_choice_var.set(str(shown))
        self._device_theme_name_var.set(DEVICE_THEME_NAMES[shown])
        self._render_device_gallery(shown)
        desired = getattr(self.config, "device_theme_id", None)
        saved = DEVICE_THEME_NAMES[desired] if desired is not None else "Follow device"
        device = DEVICE_THEME_NAMES[confirmed] if confirmed is not None else "Not verified"
        choice = DEVICE_THEME_NAMES[shown] if draft else "Follow device"
        self._device_theme_summary_var.set(f"Draft: {choice}    ·    PC: {saved}    ·    Device: {device}")
        message = state.message if state else "Connect VuNMix to verify its display theme."
        if draft and state and state.supported_mask is not None and not state.supported_mask & (1 << shown):
            message = "Preview only. Update device firmware to use this theme."
        self._device_theme_status_var.set(message)
        refresh = state is not None and state.phase in ("applied", "deferred")
        retry = state is not None and state.connected and (refresh or state.phase in ("error", "timeout", "unsupported"))
        self._device_theme_retry_button.configure(state="normal" if retry else "disabled",
                                                 text="Refresh" if refresh else "Retry")
