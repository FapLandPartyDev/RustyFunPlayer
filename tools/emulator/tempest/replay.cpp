#include "TCode.h"

#include <array>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>

HostStorage EEPROM;
static std::uint32_t clockMs = 10000;

unsigned long millis() { return clockMs; }

namespace {
constexpr std::array<const char*, 6> axes{"L0", "L1", "L2", "R0", "R1", "R2"};

void observe(TCode& interpreter, unsigned time) {
    clockMs = 10000 + time;
    std::cout << time;
    for (const auto axis : axes) {
        std::cout << ',' << interpreter.getPosition(axis) << ',' << interpreter.getVelocity(axis);
    }
    std::cout << '\n';
}

void checkVersion(TCode& interpreter) {
    interpreter.stringInput("D1\n");
    std::string response;
    while (interpreter.available()) {
        const int byte = interpreter.read();
        if (byte >= 0) response += static_cast<char>(byte);
    }
    if (response != "TCode v0.4\r\n") throw std::runtime_error("Expected native TCode v0.4 parser");
}
}

int main(int argc, char* argv[]) {
    try {
        if (argc != 8) throw std::runtime_error("Expected final time and six initial positions");
        const auto end = std::stoul(argv[1]);
        std::vector<Axis> registered;
        registered.reserve(axes.size());
        TCode interpreter("MFP verification peer");
        for (unsigned at = 0; at < axes.size(); ++at) {
            const auto initial = std::stoul(argv[at + 2]);
            if (initial > 10000) throw std::runtime_error("Invalid initial position");
            registered.emplace_back(axes[at], initial);
            if (!interpreter.addAxis(axes[at], registered.back())) {
                throw std::runtime_error("Invalid initial axis definition");
            }
        }
        checkVersion(interpreter);
        unsigned sample = 0;
        std::string frame;
        while (std::getline(std::cin, frame)) {
            const auto separator = frame.find('\t');
            if (separator == std::string::npos) throw std::runtime_error("Missing frame separator");
            const auto when = std::stoul(frame.substr(0, separator));
            if (when < sample || when > end) throw std::runtime_error("Invalid frame time");
            while (sample < when) observe(interpreter, sample++);
            clockMs = 10000 + when;
            interpreter.stringInput(frame.substr(separator + 1).c_str());
            interpreter.byteInput('\n');
        }
        while (sample <= end) observe(interpreter, sample++);
        return 0;
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
