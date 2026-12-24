#pragma once

#include <cstdint>

class QMimeData;
class QWindow;

namespace tessera::platform {

void applyWindow(QWindow* window, bool dark);
bool grabKeyboard(QWindow* window);
void releaseKeyboard();
std::uint64_t parentWindow(QWindow* window);
void markSecret(QMimeData* data);
bool useSoftwareWithoutOpenGL();

}
