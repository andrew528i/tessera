#pragma once

#include <QtCore/QString>

namespace tessera {

void prepareApplication();
void watchControlKey();
void copyText(const QString& text, bool secret);
QString clipboardText();
void clearClipboard();
void fitWindows(int height);
void openUrl(const QString& url);
void quit();

}
