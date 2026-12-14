#include "native.h"

#include <QtCore/QMetaObject>
#include <QtCore/QMimeData>
#include <QtCore/QUrl>
#include <QtCore/QVariant>
#include <QtGui/QClipboard>
#include <QtGui/QDesktopServices>
#include <QtGui/QGuiApplication>
#include <QtGui/QKeyEvent>
#include <QtGui/QRegion>
#include <QtGui/QWindow>

namespace tessera {

namespace {

class ControlKeyWatcher : public QObject {
public:
    using QObject::QObject;

protected:
    bool eventFilter(QObject* watched, QEvent* event) override
    {
        const auto type = event->type();
        if ((type == QEvent::KeyPress || type == QEvent::KeyRelease)
            && static_cast<QKeyEvent*>(event)->key() == Qt::Key_Control) {
            for (QWindow* window : QGuiApplication::topLevelWindows()) {
                if (window->isVisible()) {
                    QMetaObject::invokeMethod(window, "controlHelp", QVariant(type == QEvent::KeyPress));
                }
            }
        }
        return QObject::eventFilter(watched, event);
    }
};

}

void prepareApplication()
{
    QGuiApplication::setApplicationName(QStringLiteral("tessera-desktop"));
    QGuiApplication::setApplicationDisplayName(QStringLiteral("Tessera"));
    QGuiApplication::setDesktopFileName(QStringLiteral("dev.panzer.tessera.Desktop"));
    QGuiApplication::setQuitOnLastWindowClosed(false);
}

void watchControlKey()
{
    auto* application = QGuiApplication::instance();
    auto* watcher = new ControlKeyWatcher(application);
    application->installEventFilter(watcher);
    QObject::connect(application, &QCoreApplication::aboutToQuit, watcher, [application, watcher] {
        application->removeEventFilter(watcher);
    });
}

void copyText(const QString& text, bool secret)
{
    auto* data = new QMimeData;
    data->setText(text);
    if (secret) {
        data->setData(QStringLiteral("x-kde-passwordManagerHint"), QByteArrayLiteral("secret"));
    }
    QGuiApplication::clipboard()->setMimeData(data);
}

QString clipboardText()
{
    return QGuiApplication::clipboard()->text();
}

void clearClipboard()
{
    QGuiApplication::clipboard()->clear();
}

void fitWindows(int height)
{
    for (QWindow* window : QGuiApplication::topLevelWindows()) {
        window->setMask(QRegion(0, 0, window->width(), height));
    }
}

void openUrl(const QString& url)
{
    QDesktopServices::openUrl(QUrl::fromUserInput(url));
}

void quit()
{
    QCoreApplication::quit();
}

}
