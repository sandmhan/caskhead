// Optional ADR 0004 comparison only. Reads the trusted retail-codes.txt fixture.
#include <ZXing/ReadBarcode.h>
#include <algorithm>
#include <iostream>
#include <string>
#include <vector>

int main() {
    std::string format, digits, gtin, modules;
    int cases = 0;
    while (std::cin >> format >> digits >> gtin >> modules) {
        const int width = 72 + 3 * modules.size();
        std::vector<uint8_t> row(36, 255);
        for (char m : modules)
            row.insert(row.end(), 3, m == '1' ? 0 : 255);
        row.insert(row.end(), 36, 255);
        std::vector<uint8_t> pixels(80 * width);
        for (int y = 0; y < 80; ++y)
            std::copy(row.begin(), row.end(), pixels.begin() + y * width);
        for (int angle : {0, 90, 180}) {
            ZXing::ImageView image(pixels.data(), width, 80, ZXing::ImageFormat::Lum);
            auto code = ZXing::ReadBarcode(image.rotated(angle));
            std::cout << format << ' ' << digits << ' ' << angle << " => "
                      << ZXing::ToString(code.format()) << ' ' << code.text() << '\n';
            if (gtin == "reject") {
                if (code.isValid()) return 1;
            } else {
                auto text = code.text();
                if (!code.isValid() || text.size() > 14 ||
                    std::string(14 - text.size(), '0') + text != gtin) return 1;
            }
            ++cases;
        }
    }
    return cases == 33 ? 0 : 1;
}
