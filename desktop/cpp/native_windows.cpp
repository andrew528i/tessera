#include "platform.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QMimeData>
#include <QtCore/QSettings>
#include <QtGui/QClipboard>
#include <QtGui/QFont>
#include <QtGui/QFontDatabase>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>
#include <QtGui/QImage>
#include <QtGui/QPixmap>
#include <QtGui/QWindow>
#include <QtWidgets/QApplication>
#include <QtWidgets/QCheckBox>
#include <QtWidgets/QMessageBox>
#include <QtWidgets/QPushButton>

#include <windows.h>
#include <dwmapi.h>

namespace tessera::platform {

namespace {

const DWORD DARK_TITLE_BAR = 20;

QString clipboardFormat(const char* name)
{
    return QStringLiteral("application/x-qt-windows-mime;value=\"%1\"").arg(QLatin1String(name));
}

}

void prepare()
{
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, qEnvironmentVariable("LOCALAPPDATA") + QStringLiteral("/Tessera"));
    const QDir fonts(QCoreApplication::applicationDirPath() + QStringLiteral("/fonts"));
    int loaded = 0;
    for (const QString& file : fonts.entryList({QStringLiteral("*.ttf")}, QDir::Files)) {
        loaded += QFontDatabase::addApplicationFont(fonts.filePath(file)) >= 0;
    }
    if (loaded) {
        QFont font(QStringLiteral("Noto Sans"));
        font.setPointSize(10);
        QApplication::setFont(font);
    }
    QFont::insertSubstitutions(QStringLiteral("monospace"), {QStringLiteral("Cascadia Mono"), QStringLiteral("Consolas")});
    QIcon logo;
    for (const int size : {16, 20, 24, 32, 40, 48, 64, 256}) {
        const auto icon = static_cast<HICON>(LoadImageW(GetModuleHandleW(nullptr), L"IDI_ICON1", IMAGE_ICON, size, size, LR_DEFAULTCOLOR));
        if (icon) {
            logo.addPixmap(QPixmap::fromImage(QImage::fromHICON(icon)));
            DestroyIcon(icon);
        }
    }
    QGuiApplication::setWindowIcon(logo);
}

void applyWindow(QWindow* window, bool dark)
{
    if (!window || !window->handle()) {
        return;
    }
    const BOOL value = dark;
    DwmSetWindowAttribute(reinterpret_cast<HWND>(window->winId()), DARK_TITLE_BAR, &value, sizeof(value));
}

bool grabKeyboard(QWindow*)
{
    return true;
}

void releaseKeyboard()
{
}

std::uint64_t parentWindow(QWindow* window)
{
    return window->winId();
}

void copySecret(const QString& text)
{
    const QByteArray no(4, '\0');
    auto* data = new QMimeData;
    data->setText(text);
    for (const char* format : {"ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"}) {
        data->setData(clipboardFormat(format), no);
    }
    QGuiApplication::clipboard()->setMimeData(data);
}

bool clearSecretIf(const QString& text)
{
    auto* clipboard = QGuiApplication::clipboard();
    if (clipboard->text() != text) {
        return false;
    }
    clipboard->clear();
    return true;
}

QIcon trayIcon(int)
{
    return {};
}

bool trayClickToggles()
{
    return true;
}

bool placesWindows()
{
    return true;
}

bool mouseHeld()
{
    return (GetAsyncKeyState(GetSystemMetrics(SM_SWAPBUTTON) ? VK_RBUTTON : VK_LBUTTON) & 0x8000) != 0;
}

void retranslate()
{
}

bool useSoftwareWithoutOpenGL()
{
    return false;
}

}

extern "C" void tesseraShowMessage(const QString& summary, const QString& body);

extern "C" void tesseraNotify(const char16_t* summary, const char16_t* body)
{
    if (!QCoreApplication::instance()) {
        return;
    }
    QMetaObject::invokeMethod(QCoreApplication::instance(), [summary = QString::fromUtf16(summary), body = QString::fromUtf16(body)] { tesseraShowMessage(summary, body); });
}

extern "C" void tesseraRaise(bool quick)
{
    for (QWindow* window : QGuiApplication::topLevelWindows()) {
        if (window->isVisible() && window->handle() && (window->objectName() == QStringLiteral("overlayWindow")) == quick) {
            const auto handle = reinterpret_cast<HWND>(window->winId());
            if (IsIconic(handle)) {
                ShowWindow(handle, SW_RESTORE);
            }
            SetForegroundWindow(handle);
        }
    }
}

extern "C" bool tesseraConfirmQuit(const char16_t* title, const char16_t* text, const char16_t* quit, const char16_t* cancel, const char16_t* silence)
{
    const QString key = QStringLiteral("quitWithoutAsking");
    if (QSettings().value(key).toBool()) {
        return true;
    }
    QMessageBox question(QMessageBox::Question, QStringLiteral("Tessera"), QString::fromUtf16(title));
    question.setInformativeText(QString::fromUtf16(text));
    auto* confirmed = question.addButton(QString::fromUtf16(quit), QMessageBox::AcceptRole);
    question.setDefaultButton(question.addButton(QString::fromUtf16(cancel), QMessageBox::RejectRole));
    auto* always = new QCheckBox(QString::fromUtf16(silence));
    question.setCheckBox(always);
    question.exec();
    if (question.clickedButton() != confirmed) {
        return false;
    }
    if (always->isChecked()) {
        QSettings().setValue(key, true);
    }
    return true;
}
