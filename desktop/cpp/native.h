#pragma once

#include <QtCore/QString>
#include <cstdint>

namespace tessera {

void prepareApplication();
bool useSoftwareWithoutOpenGL();
void useActivationToken(const QString& token);
void watchControlKey();
void copyText(const QString& text);
bool clearClipboardIf(const QString& text);
bool anyWindowActive();
bool grabKeyboard(bool grab);
void setQuickInputRegion(int x, int y, int width, int height);
std::uint64_t focusWindowXid();
void openUrl(const QString& url);
void quit();
int execApplication();
bool trayAvailable();
void trayShow(const QString& labels, const QString& tooltip, int iconState);
void trayHide();
bool applyLanguage(const QString& language);
void applyTheme(bool dark);
QString translate(const QString& context, const QString& text);
QString formatDay(std::int64_t millis);
QString downloadsFolder();

}
