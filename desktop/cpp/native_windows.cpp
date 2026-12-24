#include "platform.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QMimeData>
#include <QtCore/QTimer>
#include <QtGui/QGuiApplication>
#include <QtGui/QWindow>
#include <QtWidgets/QApplication>
#include <QtWidgets/QSystemTrayIcon>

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

void markSecret(QMimeData* data)
{
    const QByteArray no(4, '\0');
    data->setData(clipboardFormat("ExcludeClipboardContentFromMonitorProcessing"), no);
    data->setData(clipboardFormat("CanIncludeInClipboardHistory"), no);
    data->setData(clipboardFormat("CanUploadToCloudClipboard"), no);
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
