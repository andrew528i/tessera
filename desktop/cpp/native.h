#pragma once

#include <QtCore/QString>

namespace tessera {

void prepareApplication();
bool useSoftwareWithoutOpenGL();
void useActivationToken(const QString& token);
void watchControlKey();
void copyText(const QString& text, bool secret);
QString clipboardText();
void clearClipboard();
void openUrl(const QString& url);
void quit();
int execApplication();
bool trayAvailable();
void trayShow(const QString& labels, const QString& tooltip, int iconState);
void trayHide();
bool applyLanguage(const QString& language);
void applyTheme(bool dark);
QString translate(const QString& context, const QString& text);

}
