#pragma once

#include <QtCore/QString>

namespace tessera {

void prepareApplication();
void watchControlKey();
void copyText(const QString& text, bool secret);
QString clipboardText();
void clearClipboard();
void fitWindows(int height);
bool overlayContainsCursor();
void openUrl(const QString& url);
void quit();
int execApplication();
bool trayAvailable();
void trayShow(const QString& labels, const QString& tooltip, int iconState);
void trayHide();
bool applyLanguage(const QString& language);
QString translate(const QString& context, const QString& text);

}
