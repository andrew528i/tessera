#include "native.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QDateTime>
#include <QtCore/QLocale>
#include <QtCore/QMetaObject>
#include <QtCore/QTranslator>
#include <QtQml/QQmlEngine>
#include <QtCore/QMimeData>
#include <QtCore/QUrl>
#include <QtCore/QVariant>
#include <QtGui/QAction>
#include <QtGui/QClipboard>
#include <QtGui/QPalette>
#include <QtGui/QDesktopServices>
#include <QtGui/QGuiApplication>
#include <QtGui/QKeyEvent>
#include <QtGui/QOpenGLContext>
#include <QtGui/QIcon>
#include <QtGui/QWindow>
#include <QtGui/QPainter>
#include <QtQml/QQmlEngine>
#include <QtQml/qqml.h>
#include <QtGui/QPixmap>
#include <QtQuick/QQuickWindow>
#include <QtWidgets/QApplication>
#include <QtWidgets/QMenu>
#include <QtWidgets/QSystemTrayIcon>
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

void copyText(const QString& text, bool secret)
{
    auto* data = new QMimeData;
    data->setText(text);
    if (secret) {
        data->setData(QStringLiteral("x-kde-passwordManagerHint"), QByteArrayLiteral("secret"));
    }
    QGuiApplication::clipboard()->setMimeData(data);
}

void applyTheme(bool dark)
{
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
    static int argc = 1;
    static char name[] = "tessera-desktop";
    static char* argv[] = { name, nullptr };
    if (!QCoreApplication::instance()) {
        new QApplication(argc, argv);
    }
    QCoreApplication::setApplicationName(QStringLiteral("tessera-desktop"));
    QCoreApplication::setOrganizationName(QStringLiteral("tessera-desktop"));
    QCoreApplication::setOrganizationDomain(QStringLiteral("panzer.dev"));
    QApplication::setApplicationDisplayName(QStringLiteral("Tessera"));
    QGuiApplication::setDesktopFileName(QStringLiteral("dev.panzer.tessera.Desktop"));
    QApplication::setQuitOnLastWindowClosed(false);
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

QString clipboardText()
{
    return QGuiApplication::clipboard()->text();
}

void clearClipboard()
{
    QGuiApplication::clipboard()->clear();
}

void openUrl(const QString& url)
{
    QDesktopServices::openUrl(QUrl::fromUserInput(url));
}

void quit()
{
    QCoreApplication::quit();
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
