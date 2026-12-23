// VuNMix firmware UI is deliberately assembled as one C++ translation unit.
// Each module owns one responsibility/screen family, while textual inclusion
// preserves the legacy file-local LVGL state and initialization semantics.
#include "modules/DisplayCoreState.inc"
#include "modules/DisplayThemeShell.inc"
#include "modules/DisplayShellLifecycle.inc"
#include "modules/DisplayStandalone.inc"
#include "modules/DisplayInputTest.inc"
#include "modules/DisplayHealth.inc"
#include "modules/DisplayClockStyles.inc"
#include "modules/DisplayClockArtHelpers.inc"
#include "modules/DisplayClockArtDigits.inc"
#include "modules/DisplayClockArtWords.inc"
#include "modules/DisplayClockArtHands.inc"
#include "modules/DisplayClockArt.inc"
#include "modules/DisplayClock.inc"
#include "modules/DisplayClockSelect.inc"
#include "modules/DisplayMixerMedia.inc"
#include "modules/DisplayGameLifecycle.inc"
