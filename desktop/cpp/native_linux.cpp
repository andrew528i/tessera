#include "platform.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QMimeData>
#include <QtGui/QClipboard>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>
#include <QtGui/QOpenGLContext>
#include <QtGui/QWindow>
#include <QtGui/qguiapplication_platform.h>
#include <QtQuick/QQuickWindow>
#include <dlfcn.h>
#include <cstdio>

namespace tessera::platform {

namespace {

const char* const APP_ID = "dev.panzer.tessera.Desktop";

struct XClassHint {
    char* res_name;
    char* res_class;
};

struct Xlib {
    int (*setClassHint)(Display*, unsigned long, XClassHint*) = nullptr;
    int (*flush)(Display*) = nullptr;
    unsigned long (*internAtom)(Display*, const char*, int) = nullptr;
    int (*getWindowProperty)(Display*, unsigned long, unsigned long, long, long, int, unsigned long, unsigned long*, int*, unsigned long*, unsigned long*, unsigned char**) = nullptr;
    int (*free)(void*) = nullptr;
    int (*unmapWindow)(Display*, unsigned long) = nullptr;
    int (*changeProperty)(Display*, unsigned long, unsigned long, unsigned long, int, int, const unsigned char*, int) = nullptr;
    int (*grabKeyboard)(Display*, unsigned long, int, int, int, unsigned long) = nullptr;
    int (*ungrabKeyboard)(Display*, unsigned long) = nullptr;
    Display* display = nullptr;
};

template <typename Function>
void resolve(void* handle, const char* name, Function& function)
{
    function = handle ? reinterpret_cast<Function>(dlsym(handle, name)) : nullptr;
}

const Xlib* xlib()
{
    static const Xlib loaded = [] {
        Xlib xlib;
        auto* application = qobject_cast<QGuiApplication*>(QCoreApplication::instance());
        auto* x11 = application ? application->nativeInterface<QNativeInterface::QX11Application>() : nullptr;
        if (!x11 || !x11->display()) {
            return xlib;
        }
        void* handle = dlopen("libX11.so.6", RTLD_LAZY | RTLD_LOCAL);
        resolve(handle, "XSetClassHint", xlib.setClassHint);
        resolve(handle, "XFlush", xlib.flush);
        resolve(handle, "XInternAtom", xlib.internAtom);
        resolve(handle, "XGetWindowProperty", xlib.getWindowProperty);
        resolve(handle, "XFree", xlib.free);
        resolve(handle, "XUnmapWindow", xlib.unmapWindow);
        resolve(handle, "XChangeProperty", xlib.changeProperty);
        resolve(handle, "XGrabKeyboard", xlib.grabKeyboard);
        resolve(handle, "XUngrabKeyboard", xlib.ungrabKeyboard);
        if (xlib.setClassHint && xlib.flush && xlib.internAtom && xlib.getWindowProperty && xlib.free && xlib.unmapWindow && xlib.changeProperty
            && xlib.grabKeyboard && xlib.ungrabKeyboard) {
            xlib.display = x11->display();
        }
        return xlib;
    }();
    return loaded.display ? &loaded : nullptr;
}

}

void prepare()
{
}

void applyWindow(QWindow* window, bool dark)
{
    const Xlib* x = xlib();
    if (!x || !window || window->objectName() == QStringLiteral("qt-qml-application-leader")) {
        return;
    }
    const unsigned long id = static_cast<unsigned long>(window->winId());
    XClassHint hint{const_cast<char*>(APP_ID), const_cast<char*>(APP_ID)};
    x->setClassHint(x->display, id, &hint);
    const QByteArray variant = dark ? QByteArrayLiteral("dark") : QByteArrayLiteral("light");
    x->changeProperty(x->display, id, x->internAtom(x->display, "_GTK_THEME_VARIANT", 0), x->internAtom(x->display, "UTF8_STRING", 0), 8, 0,
        reinterpret_cast<const unsigned char*>(variant.constData()), static_cast<int>(variant.size()));
    const unsigned long leaderAtom = x->internAtom(x->display, "WM_CLIENT_LEADER", 0);
    unsigned long actualType = 0;
    int format = 0;
    unsigned long count = 0;
    unsigned long remaining = 0;
    unsigned char* data = nullptr;
    const int status = x->getWindowProperty(x->display, id, leaderAtom, 0, 1, 0, 33, &actualType, &format, &count, &remaining, &data);
    if (status == 0 && data && format == 32 && count == 1) {
        const unsigned long leader = *reinterpret_cast<unsigned long*>(data);
        if (leader && leader != id) {
            x->unmapWindow(x->display, leader);
        }
    }
    if (data) {
        x->free(data);
    }
    x->flush(x->display);
}

bool grabKeyboard(QWindow* window)
{
    const Xlib* x = xlib();
    if (!x) {
        return false;
    }
    const int result = x->grabKeyboard(x->display, static_cast<unsigned long>(window->winId()), 1, 1, 1, 0);
    x->flush(x->display);
    if (result != 0) {
        fprintf(stderr, "Cannot grab the keyboard while recording the shortcut: %d\n", result);
        return false;
    }
    return true;
}

void releaseKeyboard()
{
    if (const Xlib* x = xlib()) {
        x->ungrabKeyboard(x->display, 0);
        x->flush(x->display);
    }
}

std::uint64_t parentWindow(QWindow* window)
{
    auto* application = qobject_cast<QGuiApplication*>(QCoreApplication::instance());
    if (!application || !application->nativeInterface<QNativeInterface::QX11Application>()) {
        return 0;
    }
    return window->winId();
}

void copySecret(const QString& text)
{
    auto* data = new QMimeData;
    data->setText(text);
    data->setData(QStringLiteral("x-kde-passwordManagerHint"), QByteArrayLiteral("secret"));
    QGuiApplication::clipboard()->setMimeData(data);
}

bool clearSecretIf(const QString& text)
{
    auto* clipboard = QGuiApplication::clipboard();
    const QString current = clipboard->text();
    if (!current.isEmpty()) {
        if (current != text) {
            return false;
        }
        clipboard->clear();
        return true;
    }
    if (!clipboard->ownsClipboard()) {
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
    return false;
}

bool mouseHeld()
{
    return false;
}

void retranslate()
{
}

bool useSoftwareWithoutOpenGL()
{
    if (qEnvironmentVariableIsSet("QT_QUICK_BACKEND") || qEnvironmentVariableIsSet("QSG_RHI_BACKEND")) {
        return false;
    }
    QOpenGLContext context;
    if (context.create()) {
        return false;
    }
    QQuickWindow::setGraphicsApi(QSGRendererInterface::Software);
    return true;
}

}
