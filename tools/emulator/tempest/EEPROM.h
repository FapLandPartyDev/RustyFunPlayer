#pragma once

#include <array>
#include <cstring>
#include <stdexcept>

class HostStorage {
public:
    template<class T> void put(int address, const T& value) {
        check<T>(address);
        std::memcpy(bytes.data() + address, &value, sizeof(value));
    }

    template<class T> void get(int address, T& value) {
        check<T>(address);
        std::memcpy(&value, bytes.data() + address, sizeof(value));
    }

private:
    std::array<unsigned char, 512> bytes{};

    template<class T> void check(int address) const {
        if (address < 0 || static_cast<std::size_t>(address) + sizeof(T) > bytes.size()) {
            throw std::out_of_range("EEPROM address");
        }
    }
};

extern HostStorage EEPROM;
