// AMP Verse developer probe. Calls original, unmodified MIT NATTEN helpers.
#include <algorithm>
#include <iostream>
#include <string>
#include "natten_cpu_commons.h"

int main(int argc, char** argv) {
    if (argc != 4) return 2;
    try {
        const int length = std::stoi(argv[1]);
        const int kernel = std::stoi(argv[2]);
        const int dilation = std::stoi(argv[3]);
        if (kernel < 3 || kernel > 13 || kernel % 2 != 1 || dilation < 1 ||
            dilation > 2048 || length < kernel * dilation || length > 24577) return 2;
        for (int i = 0; i < length; ++i) {
            std::cout << get_window_start(i, length, kernel, kernel / 2, dilation)
                      << ' ' << get_pb_start(i, length, kernel, kernel / 2, dilation) << '\n';
        }
    } catch (...) {
        return 2;
    }
}
