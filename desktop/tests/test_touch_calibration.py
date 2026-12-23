"""Compile production CST816S, key, routing, fitting and persistence code on the host."""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[2]
FIXTURES = REPO / "desktop/tests/fixtures"


class CalibrationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        compiler = shutil.which("g++")
        if not compiler:
            raise unittest.SkipTest("Host C++ compiler unavailable")
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        root = Path(temp.name)
        for header in ("Arduino.h", "Keypad.h", "Wire.h"):
            (root / header).write_text('#include "touch_input_stub.hpp"\n', encoding="utf-8")
        main = (REPO / "src/main.cpp").read_text(encoding="utf-8")
        blocks = [
            ("static TouchUI::Screen CurrentTouchScreen()\n", "static bool ValidTouchSession"),
            ("bool ProcessTouch()\n", "bool RefreshDisplaySleepState()\n"),
            ("static bool CalibrationTap(", "bool ProcessSleep()\n"),
        ]
        (root / "routing.inc").write_text(
            "\n".join(main[main.index(a):main.index(b, main.index(a))] for a, b in blocks),
            encoding="utf-8",
        )
        cls.binary = root / ("calibration.exe" if os.name == "nt" else "calibration")
        build = subprocess.run(
            [compiler, "-std=gnu++11", "-Wall", "-Wextra", "-I", str(root),
             "-I", str(FIXTURES), "-I", str(REPO / "src"),
             str(FIXTURES / "touch_calibration.cpp"), "-o", str(cls.binary)],
            capture_output=True, text=True, timeout=45,
        )
        if build.returncode:
            raise AssertionError(build.stderr)

    def run_case(self, scenario):
        result = subprocess.run([str(self.binary), scenario], capture_output=True,
                                text=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_swapped_mirrored_scaled_offset_and_skewed_axes(self):
        self.run_case("mapping")

    def test_malformed_geometry_and_center_fail_closed(self):
        self.run_case("geometry")

    def test_reboot_torn_record_corrupt_record_and_factory_restore(self):
        self.run_case("persistence")

    def test_sample_filter_release_timeout_and_millis_wrap(self):
        self.run_case("sampling")

    def test_physical_entry_no_audio_leak_and_corrected_live_control(self):
        self.run_case("keys")

    def test_offline_entry_review_touch_and_retry(self):
        self.run_case("offline")

    def test_save_failure_cancel_reset_and_host_sleep(self):
        self.run_case("cancel")


if __name__ == "__main__":
    unittest.main()
