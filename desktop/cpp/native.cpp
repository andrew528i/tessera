#include "native.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QDateTime>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QFileInfo>
#include <QtCore/QSettings>
#include <QtCore/QStandardPaths>
#include <QtCore/QLocale>
#include <QtCore/QMetaObject>
#include <QtCore/QTranslator>
#include <QtQml/QQmlEngine>
#include <QtCore/QMimeData>
#include <QtCore/QPointer>
#include <QtCore/QTimer>
#include <QtCore/QUrl>
#include <QtCore/QVariant>
#include <QtGui/QAction>
#include <QtGui/QClipboard>
#include <QtGui/qguiapplication_platform.h>
#include <QtGui/QPalette>
#include <QtGui/QDesktopServices>
#include <QtGui/QGuiApplication>
#include <QtGui/QKeyEvent>
#include <QtGui/QOpenGLContext>
#include <QtGui/QIcon>
#include <QtGui/QWindow>
#include <QtGui/QPainter>
#include <QtGui/QPainterPath>
#include <QtGui/QRegion>
#include <QtQml/QQmlEngine>
#include <QtQml/qqml.h>
#include <QtGui/QPixmap>
#include <QtGui/QImage>
#include <QtQuick/QQuickPaintedItem>
#include <QtQuick/QQuickWindow>
#include <QtWidgets/QApplication>
#include <QtWidgets/QMenu>
#include <QtWidgets/QSystemTrayIcon>
#include <dlfcn.h>
#include <atomic>
#include <cstdio>
#include "tessera-desktop/src/native.cxxqt.h"

static QQmlEngine* mainEngine = nullptr;

extern "C" void tesseraRememberEngine(void* engine) { mainEngine = static_cast<QQmlEngine*>(engine); }
extern "C" void tesseraRetranslate()
{
    if (mainEngine) {
        mainEngine->retranslate();
    }
}

namespace tessera {

namespace {

class CameraPicture : public QQuickPaintedItem {
public:
    explicit CameraPicture(QQuickItem* parent = nullptr)
        : QQuickPaintedItem(parent)
    {
        connect(&timer, &QTimer::timeout, this, [this] { refresh(); });
        timer.start(40);
    }

    void paint(QPainter* painter) override
    {
        if (frame.isNull()) {
            return;
        }
        const QSizeF shown = QSizeF(frame.size()).scaled(size(), Qt::KeepAspectRatioByExpanding);
        QPainterPath card;
        card.addRoundedRect(boundingRect(), 11, 11);
        painter->setRenderHints(QPainter::SmoothPixmapTransform | QPainter::Antialiasing);
        painter->setClipPath(card);
        painter->translate(width(), 0);
        painter->scale(-1, 1);
        painter->drawImage(QRectF((width() - shown.width()) / 2, (height() - shown.height()) / 2, shown.width(), shown.height()), frame);
    }

private:
    void refresh()
    {
        if (!isVisible()) {
            return;
        }
        const CameraFrame next = camera_frame(serial);
        if (next.width <= 0) {
            return;
        }
        serial = next.serial;
        frame = QImage(next.rgb.data(), next.width, next.height, next.width * 3, QImage::Format_RGB888).copy();
        update();
    }

    QTimer timer;
    QImage frame;
    std::uint64_t serial = 0;
};

class ControlKeyWatcher : public QObject {
public:
    using QObject::QObject;

protected:
    bool eventFilter(QObject* watched, QEvent* event) override
    {
        const auto type = event->type();
        if ((type == QEvent::KeyPress || type == QEvent::KeyRelease) && watched->isWindowType()
            && static_cast<QKeyEvent*>(event)->key() == Qt::Key_Control) {
            for (QWindow* window : QGuiApplication::topLevelWindows()) {
                if (window->isVisible() && window->objectName() == QStringLiteral("overlayWindow")) {
                    QMetaObject::invokeMethod(window, "controlHelp", QVariant(type == QEvent::KeyPress));
                }
            }
        }
        if (type == QEvent::KeyPress || type == QEvent::MouseButtonPress || type == QEvent::TouchBegin) {
            const int key = type == QEvent::KeyPress ? static_cast<QKeyEvent*>(event)->key() : 0;
            const bool modifier = key == Qt::Key_Control || key == Qt::Key_Shift || key == Qt::Key_Alt || key == Qt::Key_AltGr || key == Qt::Key_Meta;
            if (!modifier && m_keyboard != (key != 0)) {
                m_keyboard = key != 0;
                for (QWindow* window : QGuiApplication::topLevelWindows()) {
                    if (window->metaObject()->indexOfMethod("keyboardUsed(QVariant)") >= 0) {
                        QMetaObject::invokeMethod(window, "keyboardUsed", QVariant(m_keyboard));
                    }
                }
            }
        }
        const bool input = type == QEvent::KeyPress || type == QEvent::MouseButtonPress || type == QEvent::MouseButtonRelease
            || type == QEvent::MouseMove || type == QEvent::Wheel || type == QEvent::TouchBegin || type == QEvent::HoverMove;
        if (input) {
            static qint64 last = 0;
            const qint64 now = QDateTime::currentMSecsSinceEpoch();
            if (now - last >= 250) {
                last = now;
                for (QWindow* window : QGuiApplication::topLevelWindows()) {
                    if (window->isVisible() && window->metaObject()->indexOfMethod("userActivity()") >= 0) {
                        QMetaObject::invokeMethod(window, "userActivity");
                    }
                }
            }
        }
        return QObject::eventFilter(watched, event);
    }

private:
    bool m_keyboard = false;
};

}

namespace {

const char* const APP_ID = "dev.panzer.tessera.Desktop";
std::atomic<bool> g_anyWindowActive{false};
QPointer<QWindow> g_keyboardGrab;
std::atomic<bool> g_dark{true};

void updateActiveWindow()
{
    bool active = false;
    for (QWindow* window : QGuiApplication::topLevelWindows()) {
        if (window && window->isVisible() && window->isActive()) {
            active = true;
            break;
        }
    }
    g_anyWindowActive.store(active);
}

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

void applyWindowClass(QWindow* window)
{
    const Xlib* x = xlib();
    if (!x || !window || window->objectName() == QStringLiteral("qt-qml-application-leader")) {
        return;
    }
    const unsigned long id = static_cast<unsigned long>(window->winId());
    XClassHint hint{const_cast<char*>(APP_ID), const_cast<char*>(APP_ID)};
    x->setClassHint(x->display, id, &hint);
    const QByteArray variant = g_dark.load() ? QByteArrayLiteral("dark") : QByteArrayLiteral("light");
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

void releaseKeyboard()
{
    const Xlib* x = xlib();
    if (!x || !g_keyboardGrab) {
        return;
    }
    g_keyboardGrab = nullptr;
    x->ungrabKeyboard(x->display, 0);
    x->flush(x->display);
}

class WindowWatcher : public QObject {
public:
    using QObject::QObject;

protected:
    bool eventFilter(QObject* watched, QEvent* event) override
    {
        if (event->type() == QEvent::Show || event->type() == QEvent::PlatformSurface || event->type() == QEvent::WindowActivate) {
            if (auto* window = qobject_cast<QWindow*>(watched)) {
                applyWindowClass(window);
                QTimer::singleShot(0, window, [window] { applyWindowClass(window); });
                QTimer::singleShot(300, window, [window] { applyWindowClass(window); });
                QTimer::singleShot(1500, window, [window] { applyWindowClass(window); });
            }
        }
        if (event->type() == QEvent::WindowActivate || event->type() == QEvent::WindowDeactivate || event->type() == QEvent::Show || event->type() == QEvent::Hide) {
            updateActiveWindow();
        }
        if (g_keyboardGrab && watched == g_keyboardGrab.data()
            && (event->type() == QEvent::Hide || event->type() == QEvent::WindowDeactivate || event->type() == QEvent::Close)) {
            releaseKeyboard();
        }
        return QObject::eventFilter(watched, event);
    }
};

}

namespace {

QSystemTrayIcon* tray = nullptr;
QTranslator* translator = nullptr;
QMenu* trayMenu = nullptr;
QList<QAction*> trayActions;
QList<QAction*> traySeparators;

QIcon trayIcon(int state)
{
    QIcon theme(QIcon::fromTheme(QStringLiteral("dev.panzer.tessera.Desktop")));
    QPixmap source = theme.pixmap(64, 64);
    if (source.isNull()) {
        source = QPixmap(64, 64);
        source.fill(Qt::transparent);
        QPainter painter(&source);
        painter.setRenderHint(QPainter::Antialiasing);
        painter.setBrush(QColor(QStringLiteral("#1c1f23")));
        painter.setPen(QColor(QStringLiteral("#3d8bfd")));
        painter.drawRoundedRect(QRectF(4, 4, 56, 56), 15, 15);
        painter.setPen(QColor(QStringLiteral("#edeff2")));
        QFont font = painter.font();
        font.setPixelSize(34);
        font.setWeight(QFont::DemiBold);
        painter.setFont(font);
        painter.drawText(QRectF(4, 4, 56, 56), Qt::AlignCenter, QStringLiteral("T"));
    }
    if (state != 2) {
        return theme.isNull() ? QIcon(source) : theme;
    }

    QPixmap picture(source.size());
    picture.setDevicePixelRatio(source.devicePixelRatio());
    picture.fill(Qt::transparent);
    QPainter painter(&picture);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.drawPixmap(0, 0, source);
    painter.setPen(Qt::NoPen);
    painter.setBrush(QColor(QStringLiteral("#f5b544")));
    const QSizeF size = picture.deviceIndependentSize();
    const qreal side = size.width() / 3;
    painter.drawEllipse(QRectF(size.width() - side - 2, size.height() - side - 2, side, side));
    return QIcon(picture);
}

void trayClicked(QSystemTrayIcon::ActivationReason reason)
{
    if (reason == QSystemTrayIcon::Trigger) {
        tessera::tray_action(QStringLiteral("toggle"));
    }
}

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

void copyText(const QString& text)
{
    auto* data = new QMimeData;
    data->setText(text);
    data->setData(QStringLiteral("x-kde-passwordManagerHint"), QByteArrayLiteral("secret"));
    QGuiApplication::clipboard()->setMimeData(data);
}

void applyTheme(bool dark)
{
    g_dark.store(dark);
    if (QGuiApplication::instance()) {
        for (QWindow* window : QGuiApplication::topLevelWindows()) {
            if (window->handle()) {
                applyWindowClass(window);
            }
        }
    }
    QPalette palette;
    if (dark) {
        palette.setColor(QPalette::Window, QColor(QStringLiteral("#141619")));
        palette.setColor(QPalette::WindowText, QColor(QStringLiteral("#edeff2")));
        palette.setColor(QPalette::Base, QColor(QStringLiteral("#1c1f23")));
        palette.setColor(QPalette::AlternateBase, QColor(QStringLiteral("#23272c")));
        palette.setColor(QPalette::Text, QColor(QStringLiteral("#edeff2")));
        palette.setColor(QPalette::Button, QColor(QStringLiteral("#1c1f23")));
        palette.setColor(QPalette::ButtonText, QColor(QStringLiteral("#edeff2")));
        palette.setColor(QPalette::Highlight, QColor(QStringLiteral("#3d8bfd")));
        palette.setColor(QPalette::HighlightedText, QColor(QStringLiteral("#ffffff")));
        palette.setColor(QPalette::ToolTipBase, QColor(QStringLiteral("#1c1f23")));
        palette.setColor(QPalette::ToolTipText, QColor(QStringLiteral("#edeff2")));
    } else {
        palette.setColor(QPalette::Window, QColor(QStringLiteral("#f4f5f7")));
        palette.setColor(QPalette::WindowText, QColor(QStringLiteral("#16181b")));
        palette.setColor(QPalette::Base, QColor(QStringLiteral("#ffffff")));
        palette.setColor(QPalette::AlternateBase, QColor(QStringLiteral("#e8eaee")));
        palette.setColor(QPalette::Text, QColor(QStringLiteral("#16181b")));
        palette.setColor(QPalette::Button, QColor(QStringLiteral("#edeff2")));
        palette.setColor(QPalette::ButtonText, QColor(QStringLiteral("#16181b")));
        palette.setColor(QPalette::Highlight, QColor(QStringLiteral("#2f6feb")));
        palette.setColor(QPalette::HighlightedText, QColor(QStringLiteral("#ffffff")));
        palette.setColor(QPalette::ToolTipBase, QColor(QStringLiteral("#ffffff")));
        palette.setColor(QPalette::ToolTipText, QColor(QStringLiteral("#16181b")));
    }
    if (QGuiApplication::instance()) {
        QApplication::setPalette(palette);
    }
    if (trayMenu) {
        trayMenu->setPalette(palette);
        trayMenu->setStyleSheet(dark
            ? QStringLiteral("QMenu { background: #1c1f23; color: #edeff2; border: 1px solid #282c32; } QMenu::item:selected { background: #262c35; } QMenu::separator { height: 1px; background: #282c32; }")
            : QStringLiteral("QMenu { background: #ffffff; color: #16181b; border: 1px solid #dde0e5; } QMenu::item:selected { background: #e6e9ef; } QMenu::separator { height: 1px; background: #dde0e5; }"));
    }
}

void prepareApplication()
{
    if (!qEnvironmentVariableIsSet("QML_DISK_CACHE")) {
        qputenv("QML_DISK_CACHE", "aot-bytecode,aot-native");
    }
    if (!qEnvironmentVariableIsSet("QV4_GC_TIMELIMIT")) {
        qputenv("QV4_GC_TIMELIMIT", "0");
    }
    static int argc = 1;
    static char name[] = "tessera-desktop";
    static char* argv[] = { name, nullptr };
    if (!QCoreApplication::instance()) {
        new QApplication(argc, argv);
    }
    QCoreApplication::setApplicationName(QStringLiteral("Tessera"));
    QCoreApplication::setOrganizationName(QStringLiteral("tessera-desktop"));
    QCoreApplication::setOrganizationDomain(QStringLiteral("panzer.dev"));
    const QString window = QSettings().fileName();
    const QString older = QFileInfo(window).dir().filePath(QStringLiteral("tessera-desktop.conf"));
    if (!QFile::exists(window) && QFile::exists(older)) {
        QFile::rename(older, window);
    }
    QApplication::setApplicationDisplayName(QStringLiteral("Tessera"));
    QGuiApplication::setDesktopFileName(QStringLiteral("dev.panzer.tessera.Desktop"));
    QApplication::setQuitOnLastWindowClosed(false);
    qmlRegisterType<CameraPicture>("dev.panzer.tessera.camera", 1, 0, "CameraPicture");
    auto* watcher = new WindowWatcher(QCoreApplication::instance());
    QCoreApplication::instance()->installEventFilter(watcher);
}

int execApplication()
{
    return QCoreApplication::exec();
}

bool trayAvailable()
{
    return QSystemTrayIcon::isSystemTrayAvailable();
}

void trayShow(const QString& labels, const QString& tooltip, int iconState)
{
    if (!tray) {
        tray = new QSystemTrayIcon;
        tray->connect(tray, &QSystemTrayIcon::activated, trayClicked);
        trayMenu = new QMenu;
        trayMenu->setToolTipsVisible(false);
        tray->setContextMenu(trayMenu);
        static const char* ids[] = {"status", "open", "generate", "sync", "lock", "devices", "settings", "quit"};
        for (int index = 0; index < 8; ++index) {
            QAction* action = trayMenu->addAction(QString());
            const QString id = QString::fromLatin1(ids[index]);
            tray->connect(action, &QAction::triggered, tray, [id] { tessera::tray_action(id); });
            trayActions.append(action);
            if (index == 3 || index == 7) {
                traySeparators.append(trayMenu->addSeparator());
            }
        }
    }
    const QStringList lines = labels.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    for (int index = 0; index < trayActions.size(); ++index) {
        QAction* action = trayActions.at(index);
        if (index >= lines.size()) {
            action->setVisible(false);
            continue;
        }
        const QString line = lines.at(index);
        const int tab = line.indexOf(QLatin1Char('\t'));
        const bool enabled = line.left(tab) == QStringLiteral("1");
        const QString text = tab >= 0 ? line.mid(tab + 1) : line;
        action->setText(text);
        action->setEnabled(enabled);
        action->setVisible(true);
    }
    tray->setIcon(trayIcon(iconState));
    tray->setToolTip(tooltip);
    tray->show();
}

void trayHide()
{
    if (tray) {
        tray->hide();
    }
}

bool clearClipboardIf(const QString& text)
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

bool anyWindowActive()
{
    return g_anyWindowActive.load();
}

bool grabKeyboard(bool grab)
{
    if (!grab) {
        releaseKeyboard();
        return true;
    }
    const Xlib* x = xlib();
    QWindow* focused = QGuiApplication::focusWindow();
    if (!x || !focused) {
        return false;
    }
    const int result = x->grabKeyboard(x->display, static_cast<unsigned long>(focused->winId()), 1, 1, 1, 0);
    x->flush(x->display);
    if (result != 0) {
        fprintf(stderr, "Cannot grab the keyboard while recording the shortcut: %d\n", result);
        return false;
    }
    g_keyboardGrab = focused;
    return true;
}

void setQuickInputRegion(int x, int y, int width, int height)
{
    for (QWindow* window : QGuiApplication::topLevelWindows()) {
        if (window->objectName() == QStringLiteral("overlayWindow")) {
            window->setMask(QRegion(x, y, width, height));
        }
    }
}

std::uint64_t focusWindowXid()
{
    auto* application = qobject_cast<QGuiApplication*>(QCoreApplication::instance());
    QWindow* focused = QGuiApplication::focusWindow();
    if (!application || !focused || !application->nativeInterface<QNativeInterface::QX11Application>()) {
        return 0;
    }
    return focused->winId();
}

bool openUrl(const QString& url)
{
    return QDesktopServices::openUrl(QUrl::fromUserInput(url));
}

void quit()
{
    QMetaObject::invokeMethod(qApp, &QCoreApplication::quit, Qt::QueuedConnection);
}

namespace {

void retranslateWindows()
{
    for (QWindow* window : QGuiApplication::topLevelWindows()) {
        if (auto* engine = qmlEngine(window)) {
            engine->retranslate();
        }
    }
}

}

bool applyLanguage(const QString& language)
{
    if (translator) {
        QCoreApplication::removeTranslator(translator);
        delete translator;
        translator = nullptr;
    }
    QString code = language;
    if (code.isEmpty() || code == QStringLiteral("system")) {
        const QLocale locale = QLocale::system();
        QLocale::setDefault(locale);
        code = locale.name();
        const QString languagePart = locale.language() == QLocale::Portuguese ? QStringLiteral("pt_BR") : QLocale(locale.language()).name();
        code = languagePart;
        if (code == QStringLiteral("en")) {
            retranslateWindows();
            return false;
        }
    }
    if (code == QStringLiteral("en")) {
        retranslateWindows();
        return false;
    }
    if (code == QStringLiteral("pt")) {
        code = QStringLiteral("pt_BR");
    }
    QLocale::setDefault(QLocale(code));
    auto* loaded = new QTranslator;
    const bool found = loaded->load(QStringLiteral(":/qt/qml/dev/panzer/tessera/desktop/translations/%1.qm").arg(code));
    if (!found) {
        delete loaded;
        retranslateWindows();
        return false;
    }
    translator = loaded;
    QCoreApplication::installTranslator(translator);
    retranslateWindows();
    return true;
}

QString translate(const QString& context, const QString& text)
{
    return QCoreApplication::translate(context.toUtf8().constData(), text.toUtf8().constData());
}

QString formatDay(std::int64_t millis)
{
    return QLocale().toString(QDateTime::fromMSecsSinceEpoch(millis).date(), QStringLiteral("d MMM yyyy"));
}

QString downloadsFolder()
{
    return QStandardPaths::writableLocation(QStandardPaths::DownloadLocation);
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

void useActivationToken(const QString& token)
{
    if (token.isEmpty()) {
        qunsetenv("XDG_ACTIVATION_TOKEN");
    } else {
        qputenv("XDG_ACTIVATION_TOKEN", token.toUtf8());
    }
}

}
