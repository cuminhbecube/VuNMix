#pragma once

#include "Config.h"
#include <cstring>

// Exactly one preview shared by the receiver and the main loop. Only the
// lighting renderer can see it. NVS and debug always read committed settings.
namespace LedPreview {
    struct State {
        DeviceSettings leds;
        uint32_t started = 0;
        bool active = false;
    };
    inline State& Get() { static State state; return state; }
    inline void Cancel() { Get().active = false; }
    inline bool Receive(const uint8_t* bytes, uint8_t length, uint32_t now) {
        if (!length) { Cancel(); return true; }
        if (length != 13) return false;
        auto& state = Get();
        std::memcpy(&state.leds.volumeMinColor, bytes, 3);
        std::memcpy(&state.leds.volumeMaxColor, bytes + 3, 3);
        std::memcpy(&state.leds.mixChannelAColor, bytes + 6, 3);
        std::memcpy(&state.leds.mixChannelBColor, bytes + 9, 3);
        state.leds.ledBrightness = bytes[12];
        state.started = now;
        state.active = true;
        return true;
    }
    inline bool Expire(uint32_t now) {
        if (!Get().active || uint32_t(now - Get().started) < 10000U) return false;
        Cancel();
        return true;
    }
    inline DeviceSettings& Current(DeviceSettings& saved) {
        return Get().active ? Get().leds : saved;
    }
}
