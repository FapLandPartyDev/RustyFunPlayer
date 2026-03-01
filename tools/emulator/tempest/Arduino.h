#pragma once

#include <cstddef>
#include <cstdint>
#include <cstdlib>

unsigned long millis();

// Match the Arduino platform calls used by Tempest's unmodified parser.
#define constrain(value, low, high) ((value) < (low) ? (low) : ((value) > (high) ? (high) : (value)))

inline long map(long value, long fromMin, long fromMax, long toMin, long toMax) {
    return (value - fromMin) * (toMax - toMin) / (fromMax - fromMin) + toMin;
}
