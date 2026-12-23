"""
VuNMix GUI — System tray application with pystray.

Provides:
- Tray icon with connection status indicator
- Menu: Settings, Reconnect, Exit
- Simple settings dialog via tkinter
"""

import logging
import math
import os
import queue
import sys
import time
import threading
import tkinter as tk
import traceback
from tkinter import ttk, messagebox, filedialog, colorchooser
import customtkinter as ctk
from typing import Optional
import serial.tools.list_ports

from app_branding import resource_path, load_logo, create_tray_icon, apply_window_icon
from build_info import APP_VERSION
import fluent_theme as style
from fluent_theme import FONT_FAMILY, SECTIONS, calculate_geometry, MINIMUM_SIZE, apply_windows_theme
from ui_sections import SectionStack
from fluent_views import FluentViewsMixin
from fluent_audio import AudioActionDispatcher
from app_updater import AppUpdater, UpdateInfo, version_tuple
from firmware_release import (
    FirmwareReleaseClient,
    FirmwareReleaseInfo,
    should_auto_update_firmware,
)
from update_center import describe_device_update

log = logging.getLogger(__name__)


def set_run_on_startup(enable: bool):
    """Enable or disable Windows startup via the registry."""
    try:
        import winreg
        key_path = r"Software\Microsoft\Windows\CurrentVersion\Run"
        app_name = "VuNMix"
        
        # Determine executable path
        if getattr(sys, 'frozen', False):
            # Running as a PyInstaller executable
            exe_path = sys.executable
            cmd = f'"{exe_path}"'
        else:
            # Running as a Python script
            exe_path = os.path.abspath(sys.argv[0])
            pythonw = sys.executable.replace("python.exe", "pythonw.exe")
            if not os.path.exists(pythonw):
                pythonw = sys.executable
            cmd = f'"{pythonw}" "{exe_path}"'
            
        key = winreg.OpenKey(winreg.HKEY_CURRENT_USER, key_path, 0, winreg.KEY_ALL_ACCESS)
        
        if enable:
            winreg.SetValueEx(key, app_name, 0, winreg.REG_SZ, cmd)
            log.info("Startup enabled: %s", cmd)
        else:
            try:
                winreg.DeleteValue(key, app_name)
                log.info("Startup disabled")
            except FileNotFoundError:
                pass
                
        winreg.CloseKey(key)
    except Exception as e:
        log.error("Failed to update registry for startup: %s", e)


class SettingsDialog(FluentViewsMixin):
    """Simple tkinter settings dialog."""

    def __init__(
        self,
        config,
        controller,
        on_save,
        on_close=None,
        on_check_app_update=None,
        on_install_app_update=None,
    ):
        self.config = config
        self.controller = controller
        self.on_save = on_save
        self.on_close = on_close
        self.on_check_app_update = on_check_app_update
        self.on_install_app_update = on_install_app_update
        self._window: Optional[tk.Tk] = None
        self._ui_thread_id: Optional[int] = None
        self._window_commands = queue.Queue()
        self._drag_x = 0
        self._drag_y = 0
        self._firmware_release_client = FirmwareReleaseClient()
        self._firmware_release_loading = False
        self._connection_action_thread = None
        self._favorite_loader_thread = None
        self._last_ui_pump = time.monotonic()
        self._last_overview_snapshot = 0.0
        self._last_audio_snapshot = 0.0
        self._audio_render_signature = None
        self._audio_dispatcher = AudioActionDispatcher(controller.audio)
        self._audio_slider_jobs = {}
        self._last_audio_interaction = 0.0

    def initialize(self):
        """Create the single Tcl/Tk interpreter on the process main thread."""
        if self._window is not None:
            return
        if threading.current_thread() is not threading.main_thread():
            raise RuntimeError("VuNMix Tk UI must be initialized on MainThread")
        self._ui_thread_id = threading.get_ident()
        self._create_window()

    def run_loop(self):
        """Run the Tk main loop on the same thread that created the interpreter."""
        self.initialize()
        if threading.get_ident() != self._ui_thread_id:
            raise RuntimeError("VuNMix Tk mainloop must run on its owning thread")

        # Tk's mainloop can occasionally return after a Windows power/display
        # transition even though VuNMix did not request shutdown. Treat that as
        # a recoverable loop exit so sleeping the PC cannot silently terminate
        # the desktop companion.
        while self._window is not None:
            window = self._window
            log.info("Starting Tk UI loop on MainThread")
            window.mainloop()

            if self._window is None:
                break

            try:
                window_exists = bool(window.winfo_exists())
            except tk.TclError:
                window_exists = False

            if not window_exists:
                log.error("Tk root was destroyed without a VuNMix shutdown request")
                self._window = None
                break

            log.warning(
                "Tk UI loop returned without shutdown; restarting after power/display event"
            )

        log.info("Tk UI loop stopped")

    def show(self):
        """Thread-safe request to show the persistent settings window."""
        self._window_commands.put(("show", None))

    def request_shutdown(self):
        """Thread-safe request to tear Tcl/Tk down on its owning thread."""
        self._window_commands.put(("shutdown", None))

    def _create_window(self):
        ctk.set_appearance_mode("dark")
        ctk.set_default_color_theme("blue")
        apply_windows_theme(ctk, self.config.desktop_palette)

        # Use native Windows chrome for real minimize/resize/maximize behavior.
        # A single CTk interpreter remains alive across tray show/hide cycles.
        self._window = ctk.CTk(fg_color=style.BG)
        self._window.title(f"VuNMix · Desktop {APP_VERSION}")
        apply_window_icon(self._window)
        geometry = calculate_geometry(
            self._window.winfo_screenwidth(),
            self._window.winfo_screenheight(),
            scale=ctk.ScalingTracker.get_window_scaling(self._window),
        )
        self._window.geometry(
            f"{geometry.width}x{geometry.height}+{geometry.x}+{geometry.y}"
        )
        if geometry.width >= MINIMUM_SIZE[0] and geometry.height >= MINIMUM_SIZE[1]:
            self._window.minsize(*MINIMUM_SIZE)
        self._window.attributes('-topmost', False)

        # Handle window close to notify TrayApp
        self._window.protocol("WM_DELETE_WINDOW", self._on_window_close)

        # Main container
        main_frame = ctk.CTkFrame(self._window, fg_color=style.BG, corner_radius=0)
        main_frame.pack(fill='both', expand=True)

        header = ctk.CTkFrame(main_frame, fg_color="transparent", height=60)
        header.pack(fill="x", padx=20)
        header.pack_propagate(False)
        logo = load_logo(80)
        self._header_logo_image = ctk.CTkImage(
            light_image=logo, dark_image=logo, size=(40, 40),
        )
        self._header_logo_label = ctk.CTkLabel(
            header, text="", image=self._header_logo_image, width=40, height=40,
        )
        self._header_logo_label.pack(side="left", padx=(0, 10))
        title_lbl = ctk.CTkLabel(
            header, text="VuNMix", text_color=style.TEXT,
            font=ctk.CTkFont(family=FONT_FAMILY, size=20, weight="bold"),
        )
        title_lbl.pack(side="left", padx=(0, 18))
        self._header_status_var = tk.StringVar(value="Disconnected")
        self._header_status_label = ctk.CTkLabel(
            header, textvariable=self._header_status_var, text_color=style.MUTED,
            font=ctk.CTkFont(size=12),
        )
        self._header_status_label.pack(side="left", padx=(0, 12))
        ctk.CTkLabel(
            header, text=f"v{APP_VERSION.lstrip('v')}",
            text_color=style.MUTED, font=ctk.CTkFont(size=12),
        ).pack(side="left")
        
        self._com_var = tk.StringVar(value=self.config.com_port)
        self._com_selection_pending = False
        ports = [port.device for port in serial.tools.list_ports.comports()]
        if self.config.com_port not in ports and self.config.com_port:
            ports.append(self.config.com_port)
        
        self.btn_toggle_conn = ctk.CTkButton(
            header, text="Connect", command=self._toggle_connect,
            width=104, height=32, text_color=style.ACCENT,
        )
        self.btn_toggle_conn.pack(side='right')
        ctk.CTkOptionMenu(
            header, variable=self._com_var, values=ports if ports else ["None"],
            width=126, height=32, command=self._on_com_selected,
        ).pack(side='right', padx=(12, 8))

        # Reserve the footer before packing the settings body. This keeps Save
        # visible even when more settings or status rows are added later.
        footer = ctk.CTkFrame(main_frame, fg_color="transparent", height=52)
        footer.pack(side="bottom", fill="x", padx=20)
        footer.pack_propagate(False)
        self._save_status_var = tk.StringVar(value="All changes saved")
        ctk.CTkLabel(
            footer, textvariable=self._save_status_var, text_color=style.MUTED,
            font=ctk.CTkFont(size=12),
        ).pack(side="left")
        self._save_button = ctk.CTkButton(
            footer,
            text="Save settings",
            command=self._save,
            width=140, height=32, fg_color=style.ACCENT, hover_color=style.ACCENT_HOVER,
            text_color=style.ACCENT_TEXT, border_width=0,
            font=ctk.CTkFont(size=13, weight="bold"),
        )
        self._save_button.pack(side="right")

        # Persistent pages use the full body; no hidden tab header or spacer.
        shell = ctk.CTkFrame(main_frame, fg_color="transparent")
        shell.pack(fill="both", expand=True, padx=(10, 16))
        self._tabs = SectionStack(shell, fg_color=style.SURFACE, corner_radius=8)
        for name in SECTIONS:
            self._tabs.add(name)
        self._tabs.set("Overview")
        self._build_fluent_sidebar(shell)
        self._set_fluent_sidebar_collapsed(geometry.compact)
        self._window.bind("<Configure>", self._fluent_window_resized)
        self._tabs.pack(side="left", fill="both", expand=True)

        # Settings forms are short. Fixed frames remove unnecessary
        # nested scrollbars and keep every field visible on compact displays.
        content = self._build_device_views(self._tabs.tab("Device"))
        clock_content = ctk.CTkFrame(
            self._tabs.tab("Clock"), fg_color="transparent"
        )
        clock_content.pack(fill='both', expand=True)
        preferences_content = ctk.CTkFrame(
            self._tabs.tab("Settings"), fg_color="transparent"
        )
        preferences_content.pack(fill='both', expand=True)
        self._build_overview_tab(self._tabs.tab("Overview"))
        self._build_audio_tab(self._tabs.tab("Audio"))
        self._build_update_heading(self._tabs.tab("Updates"))

        def form_card(parent, title, description):
            ctk.CTkLabel(
                parent, text=title, anchor="w",
                font=ctk.CTkFont(size=22, weight="bold"),
            ).pack(fill="x", padx=18, pady=(14, 0))
            ctk.CTkLabel(
                parent, text=description, anchor="w", text_color=style.MUTED,
                font=ctk.CTkFont(size=12),
            ).pack(fill="x", padx=18, pady=(0, 12))
            card = ctk.CTkFrame(parent, fg_color=style.CARD, corner_radius=6)
            card.pack(fill="x", padx=18)
            return card

        device_card = ctk.CTkFrame(content, fg_color=style.CARD, corner_radius=6)
        device_card.pack(fill="x", padx=16)
        preferences_card = form_card(preferences_content, "Settings", "Choose how VuNMix works on this PC.")

        def add_row(parent, label_text, widget_builder, description=""):
            row = ctk.CTkFrame(parent, fg_color="transparent", height=49 if parent is preferences_card else 56)
            row.pack(fill='x', padx=14, pady=1)
            row.pack_propagate(False)
            labels = ctk.CTkFrame(row, fg_color="transparent")
            labels.pack(side="left", fill="y")
            ctk.CTkLabel(
                labels, text=label_text, anchor="w", height=24,
                font=ctk.CTkFont(size=13),
            ).pack(anchor="w", pady=(4 if description else 14, 0))
            if description:
                ctk.CTkLabel(
                    labels, text=description, anchor="w", height=18,
                    text_color=style.MUTED, font=ctk.CTkFont(size=12),
                ).pack(anchor="w")
            widget = widget_builder(row)
            widget.pack(side='right')
            return row

        # Standby LED
        from protocol import STANDBY_LED_NAMES
        current_led_name = STANDBY_LED_NAMES[self.config.device_settings.standby_led_mode] if self.config.device_settings.standby_led_mode < len(STANDBY_LED_NAMES) else STANDBY_LED_NAMES[0]
        self._led_mode_var = tk.StringVar(value=current_led_name)
        add_row(device_card, "Standby lighting", lambda r: ctk.CTkOptionMenu(r, variable=self._led_mode_var, values=STANDBY_LED_NAMES, width=164, height=32), "LED animation while the device is idle")

        # LED Brightness
        self._brightness_var = tk.DoubleVar(value=self.config.device_settings.led_brightness)
        add_row(device_card, "LED brightness", lambda r: ctk.CTkSlider(r, from_=0, to=255, variable=self._brightness_var, width=164, height=18, command=self._on_brightness_change), "Live preview needs firmware v0.5.1+")

        # Runtime color controls. Keep all four existing protocol colors but
        # expose them in one compact row so the settings window stays usable.
        self._led_color_values = {
            "volume_min_color": self.config.device_settings.volume_min_color.to_list(),
            "volume_max_color": self.config.device_settings.volume_max_color.to_list(),
            "mix_channel_a_color": self.config.device_settings.mix_channel_a_color.to_list(),
            "mix_channel_b_color": self.config.device_settings.mix_channel_b_color.to_list(),
        }
        self._led_color_buttons = {}

        def build_led_color_row(parent):
            frame = ctk.CTkFrame(parent, fg_color="transparent")
            for key, label in (
                ("volume_min_color", "Low"),
                ("volume_max_color", "High"),
                ("mix_channel_a_color", "A"),
                ("mix_channel_b_color", "B"),
            ):
                rgb = self._led_color_values[key]
                hex_color = "#{:02x}{:02x}{:02x}".format(*rgb)
                button = ctk.CTkButton(
                    frame,
                    text=label,
                    width=38,
                    height=30,
                    fg_color=hex_color,
                    hover_color=hex_color,
                    text_color=self._led_text_color(rgb),
                    font=ctk.CTkFont(size=12, weight="bold"),
                    command=lambda selected=key: self._choose_led_color(selected),
                )
                button.pack(side="left", padx=1)
                self._led_color_buttons[key] = button
            return frame

        add_row(device_card, "LED colors", build_led_color_row, "Volume low / high · Mix channels A / B")

        # Sleep Timeout is shown in minutes; the wire/config representation
        # remains seconds for compatibility with existing firmware/configs.
        sleep_seconds = max(0, int(self.config.device_settings.sleep_after_seconds))
        sleep_minutes = math.ceil(sleep_seconds / 60) if sleep_seconds else 0
        self._sleep_var = tk.StringVar(value=str(sleep_minutes))
        add_row(device_card, "Sleep after", lambda r: ctk.CTkEntry(r, textvariable=self._sleep_var, width=72, height=32, justify="center"), "Minutes of inactivity · Enable auto sleep in Settings")

        # Clock Standby Timeout (minutes, 0=disabled, default=10)
        self._clock_standby_var = tk.StringVar(value=str(self.config.device_settings.clock_standby_minutes))

        # Clock visual style
        from protocol import CLOCK_STYLE_NAMES
        clock_style_index = max(0, min(len(CLOCK_STYLE_NAMES) - 1, int(self.config.device_settings.clock_style)))
        self._clock_style_var = tk.StringVar(value=CLOCK_STYLE_NAMES[clock_style_index])

        self._build_clock_preview(clock_content)
        self.build_fluent_update_clock_shortcuts()

        # Continuous Scroll
        self._scroll_var = tk.BooleanVar(value=self.config.device_settings.continuous_scroll)
        add_row(preferences_card, "Continuous scroll", lambda r: ctk.CTkSwitch(r, text="", width=40, variable=self._scroll_var, switch_width=40, switch_height=20), "Wrap around when navigating device lists")

        # Run on Startup
        self._palette_var = tk.StringVar(value=self.config.desktop_palette)
        add_row(preferences_card, "Desktop colors", lambda r: ctk.CTkOptionMenu(
            r, variable=self._palette_var, values=list(style.DESKTOP_PALETTES), width=156, height=32),
            "Applies on this PC when you save")

        self._startup_var = tk.BooleanVar(value=self.config.run_on_startup)
        add_row(preferences_card, "Run on startup", lambda r: ctk.CTkSwitch(r, text="", width=40, variable=self._startup_var, switch_width=40, switch_height=20), "Start VuNMix when you sign in to Windows")

        # Automatic desktop app release checks
        self._auto_update_var = tk.BooleanVar(value=self.config.auto_update_enabled)
        add_row(preferences_card, "Check for app updates", lambda r: ctk.CTkSwitch(r, text="", width=40, variable=self._auto_update_var, switch_width=40, switch_height=20), "Notify you when a new desktop release is available")

        # Automatic firmware sync to the exact Desktop App release version.
        self._auto_firmware_update_var = tk.BooleanVar(
            value=self.config.auto_firmware_update_enabled
        )
        add_row(preferences_card, "Sync firmware automatically", lambda r: ctk.CTkSwitch(
            r,
            text="",
            variable=self._auto_firmware_update_var,
            width=40, switch_width=40, switch_height=20,
        ), "Keep device firmware aligned with this desktop version")

        # Auto Sleep (default off)
        self._sleep_enabled_var = tk.BooleanVar(value=self.config.device_settings.sleep_enabled)
        add_row(preferences_card, "Auto sleep", lambda r: ctk.CTkSwitch(r, text="", width=40, variable=self._sleep_enabled_var, switch_width=40, switch_height=20), "Use the inactivity timeout configured under Device")

        # Favorite apps
        # Favorites belong to the Audio / Profiles page; otherwise they
        # occupy the footer area even when the mixer is selected.
        favorites_frame = ctk.CTkFrame(self._audio_profiles_page, fg_color=style.CARD, corner_radius=6)
        favorites_frame.pack(fill='x', pady=(8, 0))
        favorites_top = ctk.CTkFrame(favorites_frame, fg_color="transparent")
        favorites_top.pack(fill='x', padx=12, pady=(10, 2))
        ctk.CTkLabel(
            favorites_top,
            text="Favorite apps",
            font=ctk.CTkFont(size=13),
        ).pack(side='left')
        ctk.CTkButton(
            favorites_top,
            text="Choose",
            width=78,
            height=32,
            command=self._choose_favorite_apps,
        ).pack(side='right')
        self._favorites_status_var = tk.StringVar()
        self._refresh_favorites_label()
        ctk.CTkLabel(
            favorites_frame,
            textvariable=self._favorites_status_var,
            font=ctk.CTkFont(size=12),
            text_color=style.MUTED,
            anchor="w",
        ).pack(fill='x', padx=12, pady=(0, 10))

        # Desktop app update
        update_frame = ctk.CTkFrame(self._updates_left, fg_color=style.CARD, corner_radius=6)
        update_frame.pack(fill='x', pady=(0, 10))
        update_top = ctk.CTkFrame(update_frame, fg_color="transparent")
        update_top.pack(fill='x', padx=12, pady=(10, 2))
        ctk.CTkLabel(
            update_top,
            text=f"Desktop app  ·  {APP_VERSION}",
            font=ctk.CTkFont(size=13),
        ).pack(side='left')
        self.btn_app_update = ctk.CTkButton(
            update_top,
            text="Check",
            width=74,
            height=32,
            command=self._manual_check_app_update,
        )
        self.btn_app_update.pack(side='right')
        self._app_update_status_var = tk.StringVar(value="Ready to check for updates")
        update_status = ctk.CTkLabel(
            update_frame,
            textvariable=self._app_update_status_var,
            font=ctk.CTkFont(size=12),
            text_color=style.MUTED,
            anchor="w", justify="left", height=36, wraplength=300,
        )
        update_status.pack(fill='x', padx=12, pady=(0, 8))
        update_status.bind("<Configure>", lambda event: update_status.configure(
            wraplength=max(80, event.width)))

        # Firmware update
        firmware_frame = ctk.CTkFrame(self._updates_left, fg_color=style.CARD, corner_radius=6)
        firmware_frame.pack(fill='x', pady=(0, 10))
        firmware_top = ctk.CTkFrame(firmware_frame, fg_color="transparent")
        firmware_top.pack(fill='x', padx=12, pady=(10, 6))
        ctk.CTkLabel(
            firmware_top,
            text="Firmware",
            font=ctk.CTkFont(size=13),
        ).pack(side='left')
        firmware_actions = ctk.CTkFrame(firmware_top, fg_color="transparent")
        firmware_actions.pack(side='right')
        self.btn_firmware_versions = ctk.CTkButton(
            firmware_actions,
            text="Versions",
            width=80,
            height=32,
            command=self._choose_firmware_release,
        )
        self.btn_firmware_versions.pack(side='left', padx=(0, 4))
        self.btn_firmware = ctk.CTkButton(
            firmware_actions,
            text="Browse…",
            width=80,
            height=32,
            command=self._select_firmware,
        )
        self.btn_firmware.pack(side='left')

        self._firmware_progress = ctk.CTkProgressBar(
            firmware_frame,
            height=4,
            progress_color=style.ACCENT,
        )
        self._firmware_progress.pack(fill='x', padx=12, pady=(2, 4))
        self._firmware_progress.set(0)
        self._firmware_status_var = tk.StringVar(value="Ready")
        firmware_status = ctk.CTkLabel(
            firmware_frame,
            textvariable=self._firmware_status_var,
            font=ctk.CTkFont(size=12),
            text_color=style.MUTED, anchor="w", justify="left", height=36,
            wraplength=300,
        )
        firmware_status.pack(fill="x", padx=12, pady=(0, 8))
        firmware_status.bind("<Configure>", lambda event: firmware_status.configure(
            wraplength=max(80, event.width)))

        # Keep the interpreter alive from process start, but do not show
        # Settings until the tray callback asks for it.  This avoids creating
        # or destroying Tcl interpreters from worker/pystray threads.
        self.build_fluent_update_actions()
        self.build_fluent_updates_settings()
        self._fluent_highlight_nav()
        self._track_settings_changes()
        self._window.withdraw()
        self._update_status_loop()
        self._process_window_commands()

    def _build_overview_tab(self, parent):
        self.build_fluent_overview(parent)

    def _build_audio_tab(self, parent):
        self.build_fluent_audio(parent)

    def _build_update_heading(self, parent):
        self.build_fluent_update_heading(parent)

    def _clock_style_name(self):
        from protocol import CLOCK_STYLE_NAMES
        return CLOCK_STYLE_NAMES[max(0, min(
            len(CLOCK_STYLE_NAMES) - 1, int(self.config.device_settings.clock_style)
        ))]

    def _build_clock_preview(self, parent):
        self.build_fluent_clock_gallery(parent, include_preview=True)

    def _refresh_control_center(self):
        self.refresh_fluent_content()

    def _process_window_commands(self):
        """Drain UI work exclusively on the Tcl/Tk owning thread."""
        self._last_ui_pump = time.monotonic()
        if self._ui_thread_id is not None and threading.get_ident() != self._ui_thread_id:
            raise RuntimeError("Tk command pump executed on the wrong thread")

        try:
            while True:
                command, payload = self._window_commands.get_nowait()
                if command == "show" and self._window:
                    self._window.deiconify()
                    self._window.lift()
                    self._window.focus_force()
                elif command == "call" and payload is not None:
                    try:
                        payload()
                    except Exception:
                        log.exception("Queued Tk callback failed")
                elif command == "shutdown":
                    self._shutdown_from_ui()
                    return
        except queue.Empty:
            pass

        if self._window is not None:
            try:
                self._window.after(50, self._process_window_commands)
            except tk.TclError:
                pass

    def _shutdown_from_ui(self):
        """Destroy Tcl/Tk only from its owner thread."""
        window = self._window
        self._window = None
        if window is None:
            return
        log.info("Destroying Tk UI on MainThread")
        self._audio_dispatcher.close()
        try:
            window.quit()
        except tk.TclError:
            pass
        try:
            window.destroy()
        except tk.TclError:
            pass

    def _start_drag(self, event):
        self._drag_x = event.x
        self._drag_y = event.y

    def _do_drag(self, event):
        x = self._window.winfo_x() + event.x - self._drag_x
        y = self._window.winfo_y() + event.y - self._drag_y
        self._window.geometry(f"+{x}+{y}")

    def _on_window_close(self):
        self._cancel_led_preview()
        if self._window:
            # Keep one Tcl interpreter alive. Recreating Tk roots on new
            # threads is unstable after repeated/long-lived tray sessions.
            self._window.withdraw()
        if self.on_close:
            self.on_close()

    def _update_status_loop(self):
        if not self._window or not self._window.winfo_exists():
            return
        self.btn_toggle_conn.configure(
            text="Disconnect" if self.controller._device_connected else "Connect",
            fg_color=style.INPUT, hover_color=style.CARD_HOVER,
            text_color=style.TEXT if self.controller._device_connected else style.ACCENT,
            state="disabled" if self.controller.firmware_updating else "normal"
        )
        if hasattr(self, "btn_firmware"):
            firmware_ready = (
                self.controller.can_update_firmware
                and not self._firmware_release_loading
            )
            state = "normal" if firmware_ready else "disabled"
            self.btn_firmware.configure(state=state)
            if hasattr(self, "btn_firmware_versions"):
                self.btn_firmware_versions.configure(state=state)

            if (
                not self.controller.firmware_updating
                and not self._firmware_release_loading
                and hasattr(self, "_firmware_status_var")
                and (
                    self._firmware_status_var.get() == "Ready"
                    or self._firmware_status_var.get().startswith("FW ")
                )
            ):
                current_fw = getattr(self.controller, "firmware_version", "unknown")
                self._firmware_status_var.set(
                    f"FW {current_fw} · PC {APP_VERSION}"
                )
        self._refresh_control_center()
        self._window.after(500, self._update_status_loop)

    def _ui_call(self, callback):
        # Worker threads must never call Tk methods directly.  Queue the
        # callback and let _process_window_commands execute it on MainThread.
        self._window_commands.put(("call", callback))

    def _manual_check_app_update(self):
        if not self.on_check_app_update:
            return
        if hasattr(self, "btn_app_update"):
            self.btn_app_update.configure(state="disabled")
        if hasattr(self, "_app_update_status_var"):
            self._app_update_status_var.set("Checking GitHub release...")
        self.on_check_app_update(True)

    def set_app_update_checking(self, checking: bool):
        if hasattr(self, "btn_app_update"):
            self.btn_app_update.configure(
                state="disabled" if checking else "normal"
            )

    def set_app_update_status(self, text: str):
        if hasattr(self, "_app_update_status_var"):
            self._app_update_status_var.set(text)
        self.set_app_update_checking(False)

    def prompt_app_update(self, info: UpdateInfo, automatic: bool = False):
        self.set_app_update_status(f"New version available: {info.tag}")
        title = "VuNMix Update Available"
        message = (
            f"Current version: {APP_VERSION}\n"
            f"New version: {info.tag}\n\n"
            "Download the official installer, verify SHA-256, and update now?"
        )
        if messagebox.askyesno(title, message, parent=self._window):
            self.start_app_update(info)
        elif automatic:
            log.info("Automatic app update prompt dismissed for %s", info.tag)

    def start_app_update(self, info: UpdateInfo):
        if not self.on_install_app_update:
            return
        self.set_app_update_checking(True)
        self._app_update_status_var.set(f"Preparing {info.tag}...")
        self.on_install_app_update(info)

    def set_app_update_progress(self, value: float, text: str):
        # Keep the settings UI compact: the download percentage is shown in
        # the status line while the updater performs checksum verification.
        percent = max(0, min(100, int(round(float(value) * 100))))
        self._app_update_status_var.set(f"{text} {percent}%")

    def _choose_firmware_release(self):
        if not self.controller.can_update_firmware:
            messagebox.showwarning("Firmware Update", "Connect VuNMix first.")
            return
        if self._firmware_release_loading:
            return

        self._firmware_release_loading = True
        self._firmware_progress.set(0)
        self._firmware_status_var.set("Loading firmware versions...")

        def worker():
            try:
                releases = self._firmware_release_client.list_releases(limit=30)
                self._ui_call(
                    lambda found=releases: self._show_firmware_release_picker(found)
                )
            except Exception as exc:
                log.exception("Firmware release list failed")
                self._ui_call(
                    lambda error=str(exc): self._firmware_release_list_failed(error)
                )

        threading.Thread(
            target=worker,
            daemon=True,
            name="FirmwareReleaseList",
        ).start()

    def _firmware_release_list_failed(self, message: str):
        self._firmware_release_loading = False
        self._firmware_progress.set(0)
        self._firmware_status_var.set(f"Release check failed: {message}")

    def _show_firmware_release_picker(self, releases):
        self._firmware_release_loading = False
        if not releases:
            self._firmware_status_var.set("No firmware releases found.")
            messagebox.showwarning(
                "Firmware Versions",
                "No stable release with a firmware image and SHA256SUMS.txt was found.",
                parent=self._window,
            )
            return

        picker = ctk.CTkToplevel(self._window)
        picker.title("Firmware Versions")
        apply_window_icon(picker)
        picker.geometry("290x190")
        picker.attributes("-topmost", True)
        picker.transient(self._window)
        picker.grab_set()

        current = getattr(self.controller, "firmware_version", "unknown")
        ctk.CTkLabel(
            picker,
            text=f"Device: {current}    Desktop: {APP_VERSION}",
            font=ctk.CTkFont(size=11),
        ).pack(fill="x", padx=12, pady=(14, 8))

        by_tag = {info.tag: info for info in releases}
        preferred = next(
            (info.tag for info in releases if info.version == APP_VERSION.lstrip("v")),
            releases[0].tag,
        )
        selected = tk.StringVar(value=preferred)
        ctk.CTkOptionMenu(
            picker,
            variable=selected,
            values=list(by_tag),
            width=180,
            height=28,
        ).pack(padx=12, pady=6)

        ctk.CTkLabel(
            picker,
            text="Official GitHub release · SHA-256 verified",
            font=ctk.CTkFont(size=10),
            text_color="#a0a0a0",
        ).pack(pady=(2, 8))

        buttons = ctk.CTkFrame(picker, fg_color="transparent")
        buttons.pack(fill="x", padx=12, pady=(0, 10))

        def install_selected():
            info = by_tag.get(selected.get())
            if info is None:
                return
            confirmed = messagebox.askyesno(
                "Firmware Update",
                f"Flash firmware {info.tag}?\n\n"
                f"Current device: {current}\n"
                f"Desktop App: {APP_VERSION}",
                parent=picker,
            )
            if not confirmed:
                return
            picker.grab_release()
            picker.destroy()
            self.start_firmware_release_update(info, automatic=False)

        ctk.CTkButton(
            buttons,
            text="Install",
            command=install_selected,
            width=90,
            height=28,
        ).pack(side="right")
        ctk.CTkButton(
            buttons,
            text="Cancel",
            command=picker.destroy,
            width=80,
            height=28,
            fg_color="#444444",
        ).pack(side="right", padx=6)

        self._firmware_status_var.set(
            f"{len(releases)} firmware version(s) available"
        )

    def start_firmware_release_update(
        self,
        info: FirmwareReleaseInfo,
        automatic: bool = False,
    ):
        def still_enabled():
            return not automatic or bool(
                getattr(self.config, "auto_firmware_update_enabled", True)
            )

        if not still_enabled() or self._firmware_release_loading:
            return
        if not self.controller.can_update_firmware:
            if not automatic:
                messagebox.showwarning(
                    "Firmware Update",
                    "Connect VuNMix first.",
                    parent=self._window,
                )
            return

        self._firmware_release_loading = True
        self._firmware_progress.set(0)
        prefix = "Auto " if automatic else ""
        self._firmware_status_var.set(
            f"{prefix}downloading firmware {info.tag}..."
        )

        def worker():
            try:
                def on_download(value, text):
                    self._ui_call(
                        lambda v=value, t=text:
                            self._set_firmware_progress(v * 0.20, t)
                    )

                firmware = self._firmware_release_client.download(
                    info,
                    progress=on_download,
                )
                if not still_enabled():
                    self._ui_call(lambda: self._firmware_release_start_failed(
                        "Automatic firmware update cancelled."
                    ))
                    return

                def on_flash(value, text):
                    self._ui_call(
                        lambda v=value, t=text:
                            self._set_firmware_progress(0.20 + (v * 0.80), t)
                    )

                def on_complete(success, message):
                    self._ui_call(
                        lambda ok=success, msg=message:
                            self._firmware_complete(
                                ok,
                                msg,
                                automatic=automatic,
                                target_version=info.version,
                            )
                    )

                started = self.controller.start_firmware_update(
                    str(firmware),
                    on_progress=on_flash,
                    on_complete=on_complete,
                    should_start=still_enabled,
                )
                if not started:
                    message = (
                        "Another update is already running."
                        if still_enabled() else "Automatic firmware update cancelled."
                    )
                    self._ui_call(
                        lambda text=message: self._firmware_release_start_failed(text)
                    )
            except Exception as exc:
                log.exception("Firmware release update failed")
                self._ui_call(
                    lambda error=str(exc):
                        self._firmware_release_start_failed(error)
                )

        threading.Thread(
            target=worker,
            daemon=True,
            name="FirmwareReleaseInstall",
        ).start()

    def _firmware_release_start_failed(self, message: str):
        self._firmware_release_loading = False
        self._firmware_progress.set(0)
        self._firmware_status_var.set(
            "Auto FW update cancelled" if message == "Automatic firmware update cancelled."
            else f"Firmware update failed: {message}"
        )

    def _select_firmware(self):
        if not self.controller.can_update_firmware:
            messagebox.showwarning("Firmware Update", "Connect VuNMix first.")
            return

        path = filedialog.askopenfilename(
            parent=self._window,
            title="Select VuNMix firmware.bin",
            filetypes=[("ESP32 firmware", "*.bin")],
        )
        if not path:
            return

        try:
            from firmware_updater import validate_firmware
            firmware = validate_firmware(path)
        except Exception as exc:
            messagebox.showerror("Invalid Firmware", str(exc))
            return

        confirmed = messagebox.askyesno(
            "Update Firmware",
            "The device will disconnect for about one minute.\n\n"
            f"Flash {firmware.name} now?",
            parent=self._window,
        )
        if not confirmed:
            return

        self._firmware_release_loading = True
        self._firmware_progress.set(0)
        self._firmware_status_var.set("Preparing device...")

        def on_progress(value, text):
            self._ui_call(
                lambda: self._set_firmware_progress(value, text)
            )

        def on_complete(success, message):
            self._ui_call(
                lambda: self._firmware_complete(success, message)
            )

        if not self.controller.start_firmware_update(
            str(firmware),
            on_progress=on_progress,
            on_complete=on_complete,
        ):
            self._firmware_release_loading = False
            self._firmware_status_var.set("Another update is already running.")

    def _set_firmware_progress(self, value, text):
        self._firmware_progress.set(max(0.0, min(1.0, float(value))))
        self._firmware_status_var.set(text)

    def _refresh_favorites_label(self):
        favorites = sorted(set(getattr(self, "_draft_favorites", self.config.favorite_apps)))
        if favorites:
            text = ", ".join(favorites[:4])
            if len(favorites) > 4:
                text += f" +{len(favorites) - 4}"
        else:
            text = "No favorite apps selected"
        if hasattr(self, "_favorites_status_var"):
            self._favorites_status_var.set(text)

    def _choose_favorite_apps(self):
        if not self._window or not self._window.winfo_exists():
            return
        current = self._favorite_loader_thread
        if current is not None and current.is_alive():
            return

        favorites = list(getattr(self, "_draft_favorites", self.config.favorite_apps))

        def load():
            try:
                self.controller.audio.refresh()
            except Exception:
                log.exception("Failed to refresh app list for favorites")

            from protocol import DisplayMode
            apps = self.controller.audio.get_sessions_for_mode(
                DisplayMode.MODE_APPLICATION
            )
            names = sorted(
                {
                    item.name.lower().removesuffix(".exe")
                    for item in apps
                    if item.name
                }
            )
            for existing in favorites:
                if existing not in names:
                    names.append(existing)
            self._ui_call(
                lambda loaded=names: self._show_favorite_apps_picker(loaded)
            )

        worker = threading.Thread(
            target=load,
            daemon=True,
            name="FavoriteAppsLoad",
        )
        self._favorite_loader_thread = worker
        worker.start()

    def _show_favorite_apps_picker(self, names):
        if not self._window or not self._window.winfo_exists():
            return

        picker = ctk.CTkToplevel(self._window)
        picker.title("App Favorites")
        apply_window_icon(picker)
        picker.geometry("260x360")
        picker.attributes("-topmost", True)
        picker.transient(self._window)
        frame = ctk.CTkScrollableFrame(picker)
        frame.pack(fill="both", expand=True, padx=10, pady=10)

        vars_by_name = {}
        selected = set(getattr(self, "_draft_favorites", self.config.favorite_apps))
        if not names:
            ctk.CTkLabel(
                frame,
                text="No active audio apps found.",
            ).pack(anchor="w", pady=4)
        for name in names:
            var = tk.BooleanVar(value=name in selected)
            vars_by_name[name] = var
            ctk.CTkCheckBox(
                frame,
                text=name,
                variable=var,
            ).pack(anchor="w", pady=3)

        buttons = ctk.CTkFrame(picker, fg_color="transparent")
        buttons.pack(fill="x", padx=10, pady=(0, 10))

        def apply_selection():
            self._draft_favorites = sorted(
                name for name, var in vars_by_name.items() if var.get()
            )
            self._refresh_favorites_label()
            self._mark_settings_dirty()
            picker.destroy()

        ctk.CTkButton(
            buttons,
            text="Apply",
            command=apply_selection,
            height=28,
        ).pack(side="right")
        ctk.CTkButton(
            buttons,
            text="Cancel",
            command=picker.destroy,
            height=28,
            fg_color="#444444",
        ).pack(side="right", padx=6)

    def _firmware_complete(
        self,
        success,
        message,
        automatic: bool = False,
        target_version: str = "",
    ):
        self._firmware_release_loading = False
        self._firmware_progress.set(1.0 if success else 0.0)
        if success:
            version = target_version or getattr(
                self.controller,
                "firmware_version",
                "",
            )
            display_version = str(version or "")
            if display_version and not display_version.startswith("v"):
                display_version = f"v{display_version}"
            self._firmware_status_var.set(
                f"Firmware {display_version} updated"
                if display_version
                else "Update complete"
            )
            if not automatic:
                messagebox.showinfo(
                    "Firmware Update",
                    message,
                    parent=self._window,
                )
        else:
            self._firmware_status_var.set(
                "Auto FW update cancelled" if message == "Automatic firmware update cancelled."
                else "Auto FW update failed" if automatic else "Update failed"
            )
            if not automatic:
                messagebox.showerror(
                    "Firmware Update",
                    message,
                    parent=self._window,
                )

    def _toggle_connect(self):
        if self.controller.firmware_updating:
            return
        current = self._connection_action_thread
        if current is not None and current.is_alive():
            return

        if self.controller._device_connected:
            action = self.controller.stop
            thread_name = "ConnectionStop"
        else:
            port = self._com_var.get().strip()
            if not port:
                return
            import copy
            staged = copy.copy(self.config)
            staged.com_port = port
            try:
                staged.save()
            except OSError as exc:
                messagebox.showerror("Save failed", str(exc), parent=self._window)
                return
            self.config.com_port = port

            def action():
                self.controller.stop()
                self.controller.serial.port = port
                self.controller.start()

            thread_name = "ConnectionRestart"

        self.btn_toggle_conn.configure(state="disabled")

        def worker():
            try:
                action()
            except Exception:
                log.exception("Connection lifecycle action failed")
            finally:
                self._ui_call(
                    lambda: self.btn_toggle_conn.configure(state="normal")
                )

        thread = threading.Thread(
            target=worker,
            daemon=True,
            name=thread_name,
        )
        self._connection_action_thread = thread
        thread.start()

    def _choose_led_color(self, key):
        values = self._led_color_values.get(key)
        if not values:
            return

        initial = "#{:02x}{:02x}{:02x}".format(*values)
        rgb, hex_color = colorchooser.askcolor(
            color=initial,
            parent=self._window,
            title="Choose LED color",
        )
        if rgb is None or hex_color is None:
            return

        selected = [max(0, min(255, int(round(channel)))) for channel in rgb]
        self._led_color_values[key] = selected
        button = self._led_color_buttons.get(key)
        if button is not None:
            button.configure(fg_color=hex_color, hover_color=hex_color,
                             text_color=self._led_text_color(selected))
        self._mark_settings_dirty()

        self._send_led_preview()

    def _send_led_preview(self):
        from protocol import Color, Command
        serial = self.controller.serial
        if not (self.controller._device_connected and getattr(serial, "led_preview_supported", False)):
            return
        # LED-only, volatile, and scoped to this verified USB connection.
        generation = serial.connection_generation
        colors = b"".join(Color.from_list(self._led_color_values[key]).pack()
                          for key in ("volume_min_color", "volume_max_color",
                                      "mix_channel_a_color", "mix_channel_b_color"))
        payload = colors + bytes([int(self._brightness_var.get())])
        if serial.send_command(Command.LED_PREVIEW, payload, expected_generation=generation):
            self._preview_generation = generation

    def _cancel_led_preview(self):
        from protocol import Command
        generation = getattr(self, "_preview_generation", None)
        if generation is not None:
            self.controller.serial.send_command(Command.LED_PREVIEW, b"", expected_generation=generation)
            self._preview_generation = None

    @staticmethod
    def _led_text_color(rgb):
        return "#171717" if sum(value * weight for value, weight in
            zip(rgb, (0.2126, 0.7152, 0.0722))) > 145 else "#FFFFFF"

    def _track_settings_changes(self):
        self._settings_vars = (
            self._startup_var, self._auto_update_var, self._auto_firmware_update_var,
            self._sleep_var, self._sleep_enabled_var, self._clock_standby_var,
            self._clock_style_var, self._led_mode_var, self._scroll_var,
            self._brightness_var,
        ) + ((self._device_theme_var,) if hasattr(self, "_device_theme_var") else ())
        if hasattr(self, "_palette_var"):
            self._settings_vars += (self._palette_var,)
        self._saved_form_snapshot = self._settings_form_snapshot()
        # The three leading preferences are PC-only; theme is also separate.
        self._device_settings_vars = self._settings_vars[3:10]
        self._saved_device_form = (tuple(var.get() for var in self._device_settings_vars),
                                   self._saved_form_snapshot[1])
        for variable in self._settings_vars:
            variable.trace_add("write", self._mark_settings_dirty)

    def _settings_form_snapshot(self):
        return (
            tuple(variable.get() for variable in self._settings_vars),
            tuple((key, tuple(value)) for key, value in self._led_color_values.items()),
            tuple(sorted(set(getattr(self, "_draft_favorites", self.config.favorite_apps)))),
            self._com_var.get() if self._com_selection_pending else self.config.com_port,
        )

    def _on_com_selected(self, _value):
        # An explicit target stays visible even if discovery or a previous
        # asynchronous restart still reports another active port.
        self._com_selection_pending = True
        self._mark_settings_dirty()

    def _mark_settings_dirty(self, *_args):
        if not hasattr(self, "_saved_form_snapshot"):
            return
        changed = self._settings_form_snapshot() != self._saved_form_snapshot
        self._save_status_var.set("Unsaved changes" if changed else "All changes saved")

    def _save(self):
        try:
            old_port = self.config.com_port
            old_device_settings = self.config.device_settings.pack()
            old_favorites = self._saved_form_snapshot[2]
            old_startup = self.config.run_on_startup
            device_form = (tuple(var.get() for var in self._device_settings_vars),
                           self._settings_form_snapshot()[1])
            device_form_changed = device_form != self._saved_device_form
            new_port = self._com_var.get().strip() if self._com_selection_pending else old_port
            # Validate editable numbers before changing any configuration.
            sleep_minutes = max(0, int(self._sleep_var.get()))
            clock_minutes = max(0, min(255, int(self._clock_standby_var.get())))
            theme_id = self.config.device_theme_id
            if hasattr(self, "_device_theme_var"):
                from protocol import DeviceTheme
                theme_value = self._device_theme_var.get()
                theme_id = int(DeviceTheme(int(theme_value))) if theme_value else None
            
            import copy
            candidate = copy.copy(self.config)
            candidate.device_settings = copy.deepcopy(self.config.device_settings)
            candidate.com_port = new_port
            candidate.run_on_startup = self._startup_var.get()
            candidate.auto_update_enabled = self._auto_update_var.get()
            candidate.auto_firmware_update_enabled = (
                self._auto_firmware_update_var.get()
            )
            candidate.favorite_apps = list(self._settings_form_snapshot()[2])
            candidate.device_theme_id = theme_id
            if hasattr(self, "_palette_var"):
                candidate.desktop_palette = self._palette_var.get()
            palette_changed = candidate.desktop_palette != self.config.desktop_palette
            if device_form_changed:
                # Preserve exact seconds when an unchanged minutes display was
                # rounded up (for example a stored 301 seconds displays as 6).
                if self._sleep_var.get() != self._saved_device_form[0][0]:
                    candidate.device_settings.sleep_after_seconds = min(65535, sleep_minutes * 60)
                candidate.device_settings.sleep_enabled = self._sleep_enabled_var.get()
                candidate.device_settings.clock_standby_minutes = clock_minutes
                from protocol import CLOCK_STYLE_NAMES, STANDBY_LED_NAMES
                clock_style_name = self._clock_style_var.get()
                candidate.device_settings.clock_style = (
                    CLOCK_STYLE_NAMES.index(clock_style_name)
                    if clock_style_name in CLOCK_STYLE_NAMES
                    else 0
                )
                led_name = self._led_mode_var.get()
                candidate.device_settings.standby_led_mode = STANDBY_LED_NAMES.index(led_name) if led_name in STANDBY_LED_NAMES else 0
                candidate.device_settings.continuous_scroll = self._scroll_var.get()
                candidate.device_settings.led_brightness = int(self._brightness_var.get())

                from protocol import Color
                for key, values in self._led_color_values.items():
                    setattr(candidate.device_settings, key, Color.from_list(values))

            candidate.save()
            # Publish the staged values only after atomic file replacement.
            vars(self.config).update(vars(candidate))
            if getattr(self, "_preview_generation", None) is not None:
                self._cancel_led_preview()
            port_changed = (old_port != new_port)
            if (port_changed or old_device_settings != self.config.device_settings.pack()
                    or old_favorites != tuple(self.config.favorite_apps)):
                self.controller.audio.set_favorite_apps(self.config.favorite_apps)
            
            if self.config.run_on_startup != old_startup:
                set_run_on_startup(self.config.run_on_startup)
            
            if self.on_save:
                self.on_save(port_changed)
                
            self._clock_standby_var.set(str(clock_minutes))
            self._sleep_var.set(str(math.ceil(self.config.device_settings.sleep_after_seconds / 60)))
            self._saved_form_snapshot = self._settings_form_snapshot()
            self._saved_device_form = (tuple(var.get() for var in self._device_settings_vars),
                                       self._saved_form_snapshot[1])
            if palette_changed:
                self._apply_desktop_palette()
            self._save_status_var.set("Settings saved")
        except OSError as e:
            self._save_status_var.set("Save failed · Retry")
            messagebox.showerror("Save failed", str(e), parent=self._window)
        except ValueError as e:
            messagebox.showerror("Invalid setting", f"Enter whole numbers for the timeouts.\n\n{e}", parent=self._window)

    def _on_brightness_change(self, value):
        self._send_led_preview()


class TrayApp:
    """System tray application using pystray."""

    def __init__(self, config, controller):
        self.config = config
        self.controller = controller
        self._icon = None
        self._settings_open = False
        self._settings_dialog = None
        self._last_device_settings_signature = (
            config.device_settings.pack(), tuple(sorted(set(config.favorite_apps))))
        self._app_updater = AppUpdater(APP_VERSION)
        self._update_check_lock = threading.Lock()
        self._update_stop = threading.Event()
        self._latest_app_update = None
        self._notified_update_tag = None
        self._update_watcher_started = False
        self._firmware_release_client = FirmwareReleaseClient()
        self._firmware_auto_lock = threading.Lock()
        self._auto_firmware_attempted = set()
        self._firmware_auto_thread = None
        self._controller_restart_thread = None
        self._controller_restart_lock = threading.Lock()
        self._pending_port_restart = None
        self._ui_watchdog_stop = threading.Event()
        self._ui_watchdog_thread = None
        self.controller.on_device_ready = self._on_device_ready

    def _create_settings_dialog(self):
        return SettingsDialog(
            self.config,
            self.controller,
            on_save=self._on_settings_saved,
            on_close=self._on_settings_closed,
            on_check_app_update=self._request_app_update_check,
            on_install_app_update=self._start_app_update_install,
        )

    def _ensure_settings_dialog(self):
        if self._settings_dialog is None:
            self._settings_dialog = self._create_settings_dialog()
        return self._settings_dialog

    def _dispatch_ui(self, callback):
        """Marshal tray/worker UI updates onto the Tk main thread."""
        self._ensure_settings_dialog()._ui_call(callback)

    def _dump_thread_stacks(self, reason: str):
        """Write one bounded all-thread snapshot to the normal VuNMix log."""
        try:
            frames = sys._current_frames()
            names = {
                thread.ident: thread.name
                for thread in threading.enumerate()
                if thread.ident is not None
            }
            log.error("Hang watchdog snapshot: %s", reason)
            for ident, frame in frames.items():
                name = names.get(ident, f"thread-{ident}")
                stack = "".join(traceback.format_stack(frame))
                if len(stack) > 12000:
                    stack = stack[-12000:]
                log.error("Thread %s (%s)\n%s", name, ident, stack)
        except Exception:
            log.exception("Failed to capture hang watchdog snapshot")

    def _start_ui_hang_watchdog(self, dialog):
        current = self._ui_watchdog_thread
        if current is not None and current.is_alive():
            return
        self._ui_watchdog_stop.clear()

        def watch():
            reported = False
            while not self._ui_watchdog_stop.wait(1.0):
                last_pump = getattr(dialog, "_last_ui_pump", 0.0)
                age = time.monotonic() - last_pump if last_pump else 0.0
                if age >= 5.0 and not reported:
                    reported = True
                    self._dump_thread_stacks(
                        f"Tk command pump stalled for {age:.1f}s"
                    )
                elif age < 2.0:
                    reported = False

        worker = threading.Thread(
            target=watch,
            daemon=True,
            name="UiHangWatchdog",
        )
        self._ui_watchdog_thread = worker
        worker.start()

    def run(self):
        """Start the tray application (blocking)."""
        import pystray
        from pystray import MenuItem, Menu

        is_conn = bool(self.controller._device_connected)
        icon_image = create_tray_icon(is_conn)
        status_text = f"VuNMix - {'Connected' if is_conn else 'Disconnected'}"

        def make_preset_action(p_name):
            return lambda icon, item: self.controller.preset_service.apply_preset(p_name)

        preset_items = [
            MenuItem(name, make_preset_action(name))
            for name in self.controller.preset_service.get_preset_names()
        ]

        menu = Menu(
            MenuItem('VuNMix', None, enabled=False),
            Menu.SEPARATOR,
            MenuItem(lambda item: f"Status: {'Connected' if self.controller._device_connected else 'Disconnected'}", None, enabled=False),
            Menu.SEPARATOR,
            MenuItem('🎵 Audio Presets', Menu(*preset_items)),
            Menu.SEPARATOR,
            MenuItem('Settings', self._on_settings, default=True),
            MenuItem('Check app update', self._on_check_app_update),
            MenuItem('Reconnect', self._on_reconnect),
            Menu.SEPARATOR,
            MenuItem('Exit', self._on_exit),
        )

        # Tcl/Tk must exist on MainThread before detached tray callbacks can
        # request Settings or enqueue other UI work.
        dialog = self._ensure_settings_dialog()
        dialog.initialize()
        self._start_ui_hang_watchdog(dialog)

        self._icon = pystray.Icon('VuNMix', icon_image, status_text, menu)

        # Wire connection status updates
        self.controller.on_connection_changed = self._on_connection_status

        # If already connected before icon.run() was reached
        if self.controller._device_connected:
            self._on_connection_status(True)
            self._on_device_ready()

        # pystray documents run_detached() specifically for integration with
        # another library that owns the process main loop (Tk in our case).
        self._icon.run_detached()
        self._start_app_update_watcher()
        dialog.run_loop()

    def _on_device_ready(self):
        """Check firmware only after the normal protocol handshake is complete.

        Connection flapping can emit several ready events in a few seconds.
        Coalesce them into one delayed firmware check so reconnect storms do
        not create dozens of sleeping FirmwareAutoCheck threads.
        """
        with self._firmware_auto_lock:
            current = getattr(self, "_firmware_auto_thread", None)
            if current is not None and current.is_alive():
                return
            worker = threading.Thread(
                target=self._auto_firmware_update_worker,
                daemon=True,
                name="FirmwareAutoCheck",
            )
            self._firmware_auto_thread = worker
            worker.start()

    def _auto_firmware_update_worker(self):
        if not getattr(self.config, "auto_firmware_update_enabled", True):
            return

        # Do not tear down a connection immediately after it becomes ready.
        # Give the normal protocol/USB link time to prove it is stable first;
        # otherwise an automatic firmware flash is indistinguishable from the
        # "connect for ~2 seconds, then Waiting" failure seen by users.
        if self._update_stop.wait(10.0):
            return
        if not getattr(self.config, "auto_firmware_update_enabled", True):
            return
        if (
            not self.controller.is_connected
            or getattr(self.controller, "firmware_updating", False)
        ):
            return

        current = str(
            getattr(self.controller, "firmware_version", "unknown") or "unknown"
        )
        if not should_auto_update_firmware(
            current,
            APP_VERSION,
            enabled=True,
        ):
            return

        attempt_key = (current, APP_VERSION)
        with self._firmware_auto_lock:
            if attempt_key in self._auto_firmware_attempted:
                return

        try:
            info = self._firmware_release_client.get_version(APP_VERSION)
            if (
                self._update_stop.is_set()
                or not getattr(self.config, "auto_firmware_update_enabled", True)
            ):
                return
            if info is None:
                log.warning(
                    "No firmware asset matches Desktop App %s",
                    APP_VERSION,
                )
                self._dispatch_ui(
                    lambda: self._ensure_settings_dialog()._firmware_status_var.set(
                        f"No firmware matches PC {APP_VERSION}"
                    )
                )
                self._schedule_firmware_retry()
                return

            log.info(
                "Auto firmware sync: device=%s desktop=%s release=%s",
                current,
                APP_VERSION,
                info.tag,
            )
            with self._firmware_auto_lock:
                self._auto_firmware_attempted.add(attempt_key)
                self._firmware_retry_delay = 60.0
            def start_if_enabled(found=info):
                if (
                    self._update_stop.is_set()
                    or not getattr(self.config, "auto_firmware_update_enabled", True)
                ):
                    with self._firmware_auto_lock:
                        self._auto_firmware_attempted.discard(attempt_key)
                    return
                self._ensure_settings_dialog().start_firmware_release_update(
                    found, automatic=True,
                )

            self._dispatch_ui(start_if_enabled)
        except Exception as exc:
            log.warning("Automatic firmware check failed: %s", exc)
            self._schedule_firmware_retry()
            self._dispatch_ui(
                lambda error=str(exc):
                    self._ensure_settings_dialog()._firmware_status_var.set(
                        f"Auto FW check failed: {error}"
                    )
            )

    def _schedule_firmware_retry(self):
        with self._firmware_auto_lock:
            previous = getattr(self, "_firmware_retry_timer", None)
            if previous is not None and previous.is_alive():
                return
            delay = getattr(self, "_firmware_retry_delay", 60.0)
            self._firmware_retry_delay = min(delay * 2.0, 900.0)

            def retry():
                with self._firmware_auto_lock:
                    self._firmware_retry_timer = None
                if not self._update_stop.is_set() and self.controller.is_connected:
                    self._on_device_ready()

            timer = threading.Timer(delay, retry)
            timer.daemon = True
            self._firmware_retry_timer = timer
            timer.start()

    def _start_app_update_watcher(self):
        if self._update_watcher_started:
            return
        if not self.config.auto_update_enabled:
            return
        if version_tuple(APP_VERSION) is None:
            log.info("Automatic app update disabled for non-release build %s", APP_VERSION)
            return

        self._update_watcher_started = True

        def watcher():
            # Let startup/serial discovery settle before the first network call.
            if self._update_stop.wait(8.0):
                return
            while not self._update_stop.is_set():
                if self.config.auto_update_enabled:
                    self._check_app_update_worker(manual=False)
                if self._update_stop.wait(6 * 60 * 60):
                    return

        threading.Thread(
            target=watcher,
            daemon=True,
            name="AppUpdateWatch",
        ).start()

    def _request_app_update_check(self, manual: bool = True):
        threading.Thread(
            target=self._check_app_update_worker,
            args=(manual,),
            daemon=True,
            name="AppUpdateCheck",
        ).start()

    def _check_app_update_worker(self, manual: bool):
        if self.controller.updates.busy:
            if manual:
                self._dispatch_ui(
                    lambda: self._ensure_settings_dialog().set_app_update_status(
                        "Another update is already running."
                    )
                )
            return
        if not self._update_check_lock.acquire(blocking=False):
            if manual:
                self._dispatch_ui(
                    lambda: self._ensure_settings_dialog().set_app_update_status(
                        "Update check already running."
                    )
                )
            return
        try:
            info = self._app_updater.check_latest()
            self._latest_app_update = info

            if info is None:
                if manual:
                    self._dispatch_ui(
                        lambda: self._ensure_settings_dialog().set_app_update_status(
                            f"Up to date: {APP_VERSION}"
                        )
                    )
                return

            should_prompt = manual or self._notified_update_tag != info.tag
            self._notified_update_tag = info.tag
            if should_prompt:
                self._dispatch_ui(
                    lambda found=info, auto=not manual:
                        self._ensure_settings_dialog().prompt_app_update(found, auto)
                )
        except Exception as exc:
            log.warning("App update check failed: %s", exc)
            if manual:
                self._dispatch_ui(
                    lambda error=str(exc):
                        self._ensure_settings_dialog().set_app_update_status(
                            f"Check failed: {error}"
                        )
                )
        finally:
            self._update_check_lock.release()

    def _start_app_update_install(self, info: UpdateInfo):
        # Reserve before the download, not just before launch: otherwise a
        # firmware flash could start while the installer is being fetched.
        reservation = self.controller.updates.try_begin("app")
        if reservation is None:
            self._dispatch_ui(
                lambda: self._ensure_settings_dialog().set_app_update_status(
                    "Another update is already running."
                )
            )
            return False

        def worker():
            handed_off = False
            try:
                def on_progress(value, text):
                    self._dispatch_ui(
                        lambda v=value, t=text:
                            self._ensure_settings_dialog().set_app_update_progress(v, t)
                    )

                path = self._app_updater.download_and_install(
                    info,
                    progress=on_progress,
                )
                handed_off = True
                log.info("App update installer started: %s", path)
                self._dispatch_ui(
                    lambda found=info: self._finish_app_update_launch(found)
                )
            except Exception as exc:
                log.exception("App update failed")
                self._dispatch_ui(
                    lambda error=str(exc):
                        self._ensure_settings_dialog().set_app_update_status(
                            f"Update failed: {error}"
                        )
                )
            finally:
                # A launched installer may still force-close this process.
                # Keep its reservation until exit so no firmware write can
                # begin during that handoff.
                if not handed_off:
                    self.controller.updates.finish(reservation)

        try:
            threading.Thread(
                target=worker,
                daemon=True,
                name="AppUpdateInstall",
            ).start()
        except Exception:
            self.controller.updates.finish(reservation)
            raise
        return True

    def _finish_app_update_launch(self, info: UpdateInfo):
        """Show the handoff briefly, then release the running executable."""
        dialog = self._ensure_settings_dialog()
        dialog.set_app_update_status(
            f"Installing {info.tag}. VuNMix is closing..."
        )
        if dialog._window is not None:
            dialog._window.after(250, self._shutdown_for_app_update)
        else:
            self._shutdown_for_app_update()

    def _shutdown_for_app_update(self):
        """Exit cleanly so Inno Setup can replace VuNMix.exe and restart it."""
        log.info("Closing VuNMix for desktop app update")
        self._update_stop.set()
        watchdog_stop = getattr(self, "_ui_watchdog_stop", None)
        if watchdog_stop is not None:
            watchdog_stop.set()
        if self._settings_dialog is not None:
            self._settings_dialog.request_shutdown()
        if self._icon is not None:
            self._icon.stop()

    def _on_connection_status(self, connected: bool):
        """Update tray state through the main-thread UI dispatcher."""
        log.info("Tray connection state changed: %s", "connected" if connected else "disconnected")

        def apply():
            if self._icon is not None:
                try:
                    self._icon.icon = create_tray_icon(connected)
                    self._icon.title = f"VuNMix - {'Connected' if connected else 'Disconnected'}"
                    self._icon.update_menu()
                except Exception as exc:
                    log.warning("Failed to update tray icon state: %s", exc)

        self._dispatch_ui(apply)

    def _on_settings(self, icon, item):
        if self._settings_open:
            return
        self._settings_open = True
        self._ensure_settings_dialog().show()

    def _on_settings_closed(self):
        self._settings_open = False

    def _on_settings_saved(self, port_changed: bool):
        log.info("Settings saved. Port changed: %s", port_changed)
        if getattr(self.controller, "theme_sync", None) is not None:
            if port_changed:
                # A waiting worker must not issue the new SET to the old port.
                self.controller.theme_sync.disconnected()
            self.controller.theme_sync.set_desired(self.config.device_theme_id)
        signature = (self.config.device_settings.pack(), tuple(sorted(set(self.config.favorite_apps))))
        device_changed = signature != getattr(self, "_last_device_settings_signature", None)
        self._last_device_settings_signature = signature
        if port_changed:
            with self._controller_restart_lock:
                self._pending_port_restart = self.config.com_port
                current = self._controller_restart_thread
                if current is None or not current.is_alive():
                    worker = threading.Thread(
                        target=self._apply_pending_port_changes,
                        daemon=True,
                        name="ControllerPortRestart",
                    )
                    self._controller_restart_thread = worker
                    worker.start()
        elif device_changed:
            def push_settings():
                try:
                    if self.controller._device_connected:
                        self.controller.serial.send_settings(self.config.device_settings)
                        self.controller._push_updated_state()
                except Exception:
                    log.exception("Settings state push failed")

            threading.Thread(
                target=push_settings,
                daemon=True,
                name="SettingsStatePush",
            ).start()

        if self.config.auto_update_enabled:
            self._start_app_update_watcher()

    def _apply_pending_port_changes(self):
        """Serialize restarts and retain the newest target from repeated saves."""
        while True:
            with self._controller_restart_lock:
                target_port = self._pending_port_restart
                self._pending_port_restart = None
                if target_port is None:
                    # Clear while holding the lock: a concurrent Save either
                    # wakes this worker or creates the next one, never neither.
                    self._controller_restart_thread = None
                    return
            try:
                self.controller.stop()
                with self._controller_restart_lock:
                    if self._pending_port_restart is not None:
                        target_port = self._pending_port_restart
                        self._pending_port_restart = None
                self.controller.serial.port = target_port
                self.controller.start()
            except Exception:
                log.exception("Controller restart after COM change failed")

    def _on_check_app_update(self, icon=None, item=None):
        dialog = self._ensure_settings_dialog()
        self._dispatch_ui(lambda: dialog.set_app_update_checking(True))
        self._request_app_update_check(manual=True)

    def _on_reconnect(self, icon, item):
        log.info("Manual reconnect requested")
        self.controller.serial.disconnect()
        self.controller.serial.connect()

    def _on_exit(self, icon, item):
        log.info("Exit requested")
        self._update_stop.set()
        self._ui_watchdog_stop.set()
        if self._settings_dialog is not None:
            self._settings_dialog.request_shutdown()
        if self._icon is not None:
            self._icon.stop()
