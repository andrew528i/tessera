#pragma once

#include <cstdint>

class QIcon;
class QString;
class QWindow;

namespace tessera::platform {

void prepare();
void applyWindow(QWindow* window, bool dark);
bool grabKeyboard(QWindow* window);
void releaseKeyboard();
std::uint64_t parentWindow(QWindow* window);
void copySecret(const QString& text);
bool clearSecretIf(const QString& text);
QIcon trayIcon(int state);
bool trayClickToggles();
bool placesWindows();
bool mouseHeld();
void retranslate();
bool useSoftwareWithoutOpenGL();

}
