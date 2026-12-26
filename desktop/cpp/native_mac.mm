#include "platform.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QEvent>
#include <QtCore/QSettings>
#include <QtCore/QString>
#include <QtCore/QTimer>
#include <QtGui/QFileOpenEvent>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>
#include <QtGui/QKeyEvent>
#include <QtGui/QPainter>
#include <QtGui/QPixmap>
#include <QtGui/QWindow>
#include <QtWidgets/QMenu>
#include <QtWidgets/QMenuBar>

#include <atomic>
#include <utility>
#include <vector>

#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <Carbon/Carbon.h>
#import <Security/Security.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <ServiceManagement/ServiceManagement.h>
#import <UserNotifications/UserNotifications.h>

@interface NSWindow (TesseraPanel)
- (void)_setPreventsActivation:(BOOL)prevents;
@end

namespace {

enum Signal { HotKey = 0, Locked = 1, Launched = 2, Reopened = 3, OpenFile = 4, ReducedMotion = 5, Menu = 6, NotificationClicked = 7 };

using Sink = void (*)(int kind, const char* text);

Sink g_sink = nullptr;
bool g_dark = true;
NSInteger g_copied = -1;
EventHotKeyRef g_hotKey = nullptr;
QMenuBar* g_menuBar = nullptr;

void emitSignal(Signal kind, NSString* text = @"")
{
    if (g_sink) {
        g_sink(kind, text.UTF8String);
    }
}

void onMain(dispatch_block_t work)
{
    if (NSThread.isMainThread) {
        work();
    } else {
        dispatch_sync(dispatch_get_main_queue(), work);
    }
}

char* owned(NSString* text)
{
    return text ? strdup(text.UTF8String) : nullptr;
}

NSString* text(const char* value)
{
    return [NSString stringWithUTF8String:value ? value : ""] ?: @"";
}

NSWindow* native(QWindow* window)
{
    return window && window->handle() ? ((__bridge NSView*)reinterpret_cast<void*>(window->winId())).window : nil;
}

QWindow* quickWindow()
{
    for (QWindow* window : QGuiApplication::topLevelWindows()) {
        if (window->objectName() == QStringLiteral("overlayWindow")) {
            return window;
        }
    }
    return nullptr;
}

void polishMenuBar();

bool isMain(QWindow* window)
{
    return window && window->objectName() == QStringLiteral("mainWindowObject");
}

void showInDock(bool shown)
{
    const auto wanted = shown ? NSApplicationActivationPolicyRegular : NSApplicationActivationPolicyAccessory;
    if (NSApp.activationPolicy != wanted) {
        [NSApp setActivationPolicy:wanted];
    }
    if (shown) {
        [NSApp activateIgnoringOtherApps:YES];
        dispatch_async(dispatch_get_main_queue(), ^{ polishMenuBar(); });
    }
}

class MacWatcher : public QObject {
public:
    using QObject::QObject;

protected:
    bool eventFilter(QObject* watched, QEvent* event) override
    {
        if (event->type() == QEvent::FileOpen) {
            const QString file = static_cast<QFileOpenEvent*>(event)->file();
            if (!file.isEmpty()) {
                emitSignal(OpenFile, file.toNSString());
            }
            return true;
        }
        if (event->type() == QEvent::Show || event->type() == QEvent::Hide) {
            if (auto* window = qobject_cast<QWindow*>(watched); isMain(window)) {
                showInDock(event->type() == QEvent::Show);
            } else if (window && window == quickWindow() && event->type() == QEvent::Show) {
                QTimer::singleShot(0, window, [window] {
                    if (NSWindow* panel = native(window); panel && window->isVisible()) {
                        [panel makeKeyAndOrderFront:nil];
                    }
                });
            }
        }
        return QObject::eventFilter(watched, event);
    }
};

void sendToFocus(int key, Qt::KeyboardModifiers modifiers)
{
    if (QWindow* window = QGuiApplication::focusWindow()) {
        QKeyEvent press(QEvent::KeyPress, key, modifiers);
        QCoreApplication::sendEvent(window, &press);
        QKeyEvent release(QEvent::KeyRelease, key, modifiers);
        QCoreApplication::sendEvent(window, &release);
    }
}

struct KeyPress {
    CGKeyCode code;
    CGEventFlags flags;
};

constexpr CGKeyCode UNUSED_KEY = 0x34;
constexpr CGFloat SMALLEST_WINDOW = 40;

std::atomic<unsigned> g_layoutVersion { 0 };

NSData* packed(std::initializer_list<KeyPress> presses)
{
    return [NSData dataWithBytes:presses.begin() length:presses.size() * sizeof(KeyPress)];
}

NSDictionary<NSString*, NSData*>* keysOf(TISInputSourceRef source, bool withDeadKeys)
{
    NSMutableDictionary<NSString*, NSData*>* keys = [NSMutableDictionary dictionary];
    auto data = source ? static_cast<CFDataRef>(TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData)) : nullptr;
    if (!data) {
        return keys;
    }
    const auto* layout = reinterpret_cast<const UCKeyboardLayout*>(CFDataGetBytePtr(data));
    const struct { UInt32 carbon; CGEventFlags flags; } levels[] = {
        { 0, 0 }, { shiftKey, kCGEventFlagMaskShift }, { optionKey, kCGEventFlagMaskAlternate }, { shiftKey | optionKey, kCGEventFlagMaskShift | kCGEventFlagMaskAlternate },
    };
    const auto printable = [](CGKeyCode code) {
        return code <= kVK_ANSI_Grave || code == kVK_ISO_Section || code == kVK_JIS_Yen || code == kVK_JIS_Underscore;
    };
    const auto each = [&](UInt32 pending, auto&& found) {
        for (const auto& level : levels) {
            for (CGKeyCode code = 0; code < 128; ++code) {
                if (!printable(code) || code == kVK_Return || code == kVK_Tab) {
                    continue;
                }
                UInt32 dead = pending;
                UniChar typed[4];
                UniCharCount count = 0;
                if (UCKeyTranslate(layout, code, kUCKeyActionDown, (level.carbon >> 8) & 0xff, LMGetKbdType(), 0, &dead, 4, &count, typed) == noErr) {
                    found(KeyPress { code, level.flags }, dead, [NSString stringWithCharacters:typed length:count]);
                }
            }
        }
    };
    const auto usable = [](NSString* value) { return value.length > 0 && [value characterAtIndex:0] >= 0x20 && [value characterAtIndex:0] != 0x7f; };
    std::vector<std::pair<KeyPress, UInt32>> deadKeys;
    each(0, [&](KeyPress press, UInt32 dead, NSString* value) {
        if (dead != 0 && value.length == 0) {
            deadKeys.emplace_back(press, dead);
        } else if (usable(value) && !keys[value]) {
            keys[value] = packed({ press });
        }
    });
    if (withDeadKeys) {
        for (const auto& [first, state] : deadKeys) {
            each(state, [&, first = first](KeyPress press, UInt32, NSString* value) {
                if (usable(value) && value.length == 1 && !keys[value]) {
                    keys[value] = packed({ first, press });
                }
            });
        }
    }
    return keys;
}

void post(CGEventSourceRef source, KeyPress press, bool down, NSString* value)
{
    CGEventRef event = CGEventCreateKeyboardEvent(source, press.code, down);
    if (!event) {
        return;
    }
    CGEventSetFlags(event, press.flags);
    if (value) {
        UniChar units[8];
        const NSUInteger length = MIN(value.length, 8u);
        [value getCharacters:units range:NSMakeRange(0, length)];
        CGEventKeyboardSetUnicodeString(event, length, units);
    }
    CGEventPost(kCGHIDEventTap, event);
    CFRelease(event);
}

void tap(CGEventSourceRef source, KeyPress press, NSString* value)
{
    const struct { CGKeyCode code; CGEventFlags flag; } modifiers[] = { { kVK_Shift, kCGEventFlagMaskShift }, { kVK_Option, kCGEventFlagMaskAlternate } };
    CGEventFlags held = 0;
    for (const auto& modifier : modifiers) {
        if (press.flags & modifier.flag) {
            held |= modifier.flag;
            post(source, { modifier.code, held }, true, nil);
        }
    }
    post(source, press, true, value);
    usleep(3000);
    post(source, press, false, value);
    for (const auto& modifier : modifiers) {
        if (press.flags & modifier.flag) {
            held &= ~modifier.flag;
            post(source, { modifier.code, held }, false, nil);
        }
    }
}

bool readsKeyCodesOnly(NSRunningApplication* program)
{
    static NSArray<NSString*>* known = @[
        @"com.apple.ScreenSharing", @"com.carriez.rustdesk", @"com.citrix.", @"com.edovia.screens", @"com.microsoft.rdc", @"com.nulana.remotix", @"com.p5sys.jump", @"com.parallels.",
        @"com.philandro.anydesk", @"com.realvnc.", @"com.teamviewer.", @"com.tigervnc.", @"com.utmapp.", @"com.vmware.", @"org.qemu.", @"org.virtualbox."
    ];
    for (NSString* prefix in known) {
        if ([program.bundleIdentifier hasPrefix:prefix]) {
            return true;
        }
    }
    return false;
}

bool canBeSeen(NSDictionary* window)
{
    CGRect bounds = CGRectNull;
    CGDirectDisplayID display = 0;
    uint32_t displays = 0;
    return [window[(__bridge NSString*)kCGWindowAlpha] doubleValue] > 0
        && CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)window[(__bridge NSString*)kCGWindowBounds], &bounds)
        && bounds.size.width >= SMALLEST_WINDOW && bounds.size.height >= SMALLEST_WINDOW
        && CGGetDisplaysWithRect(bounds, 1, &display, &displays) == kCGErrorSuccess && displays > 0;
}

bool isInputMethod(TISInputSourceRef source)
{
    return source && !CFEqual(TISGetInputSourceProperty(source, kTISPropertyInputSourceType), kTISTypeKeyboardLayout);
}

int keyCode(NSString* name)
{
    static NSDictionary<NSString*, NSNumber*>* named = @{
        @"Space" : @(kVK_Space), @"Escape" : @(kVK_Escape), @"Tab" : @(kVK_Tab), @"Return" : @(kVK_Return), @"Backspace" : @(kVK_Delete), @"Delete" : @(kVK_ForwardDelete),
        @"Insert" : @(kVK_Help), @"Home" : @(kVK_Home), @"End" : @(kVK_End), @"PageUp" : @(kVK_PageUp), @"PageDown" : @(kVK_PageDown), @"Up" : @(kVK_UpArrow), @"Down" : @(kVK_DownArrow),
        @"Left" : @(kVK_LeftArrow), @"Right" : @(kVK_RightArrow), @"F1" : @(kVK_F1), @"F2" : @(kVK_F2), @"F3" : @(kVK_F3), @"F4" : @(kVK_F4), @"F5" : @(kVK_F5), @"F6" : @(kVK_F6),
        @"F7" : @(kVK_F7), @"F8" : @(kVK_F8), @"F9" : @(kVK_F9), @"F10" : @(kVK_F10), @"F11" : @(kVK_F11), @"F12" : @(kVK_F12),
    };
    if (NSNumber* code = named[name]) {
        return code.intValue;
    }
    TISInputSourceRef source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
    NSData* found = keysOf(source, false)[name.lowercaseString];
    if (source) {
        CFRelease(source);
    }
    if (!found) {
        return -1;
    }
    KeyPress press;
    [found getBytes:&press length:sizeof(press)];
    return press.flags == 0 ? press.code : -1;
}

bool systemHolds(int code, UInt32 modifiers)
{
    CFArrayRef listed = nullptr;
    if (CopySymbolicHotKeys(&listed) != noErr || !listed) {
        return false;
    }
    for (NSDictionary* known in CFBridgingRelease(listed)) {
        if ([known[(__bridge NSString*)kHISymbolicHotKeyEnabled] boolValue] && [known[(__bridge NSString*)kHISymbolicHotKeyCode] intValue] == code
            && ([known[(__bridge NSString*)kHISymbolicHotKeyModifiers] unsignedIntValue] & (cmdKey | shiftKey | optionKey | controlKey)) == modifiers) {
            return true;
        }
    }
    return false;
}

OSStatus hotKeyPressed(EventHandlerCallRef, EventRef, void*)
{
    emitSignal(HotKey);
    return noErr;
}

}

@interface TesseraObserver : NSObject <UNUserNotificationCenterDelegate>
@end

@implementation TesseraObserver

- (void)locked:(NSNotification*)notification
{
    emitSignal(Locked);
}

- (void)layoutChanged:(NSNotification*)notification
{
    g_layoutVersion.fetch_add(1);
}

- (void)motion:(NSNotification*)notification
{
    emitSignal(ReducedMotion, NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion ? @"1" : @"0");
}

- (void)launched:(NSNotification*)notification
{
    NSAppleEventDescriptor* event = NSAppleEventManager.sharedAppleEventManager.currentAppleEvent;
    const bool login = event.eventID == kAEOpenApplication && [event paramDescriptorForKeyword:keyAEPropData].enumCodeValue == keyAELaunchedAsLogInItem;
    const bool document = event.eventID == kAEOpenDocuments;
    [NSAppleEventManager.sharedAppleEventManager setEventHandler:self andSelector:@selector(reopened:reply:) forEventClass:kCoreEventClass andEventID:kAEReopenApplication];
    emitSignal(Launched, login ? @"login" : document ? @"document" : @"person");
}

- (void)reopened:(NSAppleEventDescriptor*)event reply:(NSAppleEventDescriptor*)reply
{
    emitSignal(Reopened);
}

- (void)userNotificationCenter:(UNUserNotificationCenter*)center
       willPresentNotification:(UNNotification*)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))completionHandler
{
    completionHandler(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList);
}

- (void)userNotificationCenter:(UNUserNotificationCenter*)center
    didReceiveNotificationResponse:(UNNotificationResponse*)response
             withCompletionHandler:(void (^)(void))completionHandler
{
    if ([response.notification.request.content.userInfo[@"open"] boolValue]) {
        emitSignal(NotificationClicked);
    }
    completionHandler();
}

@end

@interface TesseraKeys : NSObject
@property (strong) NSDictionary<NSString*, NSData*>* layout;
@property (strong) NSDictionary<NSString*, NSData*>* fallback;
@property (assign) unsigned version;
@property (assign) bool codesOnly;
@property (assign) TISInputSourceRef previous;
@end

@implementation TesseraKeys

- (void)read
{
    self.version = g_layoutVersion.load();
    TISInputSourceRef current = TISCopyCurrentKeyboardLayoutInputSource();
    TISInputSourceRef ascii = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
    self.fallback = keysOf(ascii, false);
    NSMutableDictionary<NSString*, NSData*>* layout = [keysOf(current, true) mutableCopy];
    if (current && !CFBooleanGetValue(static_cast<CFBooleanRef>(TISGetInputSourceProperty(current, kTISPropertyInputSourceIsASCIICapable)))) {
        [layout addEntriesFromDictionary:self.fallback];
    }
    self.layout = layout;
    if (current) CFRelease(current);
    if (ascii) CFRelease(ascii);
}

- (bool)leaveInputMethod
{
    TISInputSourceRef current = TISCopyCurrentKeyboardInputSource();
    if (!isInputMethod(current)) {
        if (current) CFRelease(current);
        return false;
    }
    TISInputSourceRef ascii = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
    const bool left = ascii && TISSelectInputSource(ascii) == noErr;
    if (ascii) CFRelease(ascii);
    if (left) {
        self.previous = current;
    } else {
        CFRelease(current);
    }
    return left;
}

- (void)restoreInputMethod
{
    if (self.previous) {
        TISSelectInputSource(self.previous);
        CFRelease(self.previous);
        self.previous = nullptr;
    }
}

@end

@interface TesseraPicker : NSObject <SCContentSharingPickerObserver>
@property (copy) void (^done)(CGImageRef image, NSError* error);
@end

API_AVAILABLE(macos(14.0))
@implementation TesseraPicker

- (void)finish:(CGImageRef)image error:(NSError*)error
{
    SCContentSharingPicker* picker = SCContentSharingPicker.sharedPicker;
    [picker removeObserver:self];
    picker.active = NO;
    if (self.done) {
        self.done(image, error);
        self.done = nil;
    }
}

- (void)contentSharingPicker:(SCContentSharingPicker*)picker didUpdateWithFilter:(SCContentFilter*)filter forStream:(SCStream*)stream
{
    SCStreamConfiguration* configuration = [SCStreamConfiguration new];
    configuration.width = static_cast<size_t>(filter.contentRect.size.width * filter.pointPixelScale);
    configuration.height = static_cast<size_t>(filter.contentRect.size.height * filter.pointPixelScale);
    configuration.showsCursor = NO;
    [SCScreenshotManager captureImageWithFilter:filter
                                  configuration:configuration
                              completionHandler:^(CGImageRef image, NSError* error) {
                                  if (image) CGImageRetain(image);
                                  dispatch_async(dispatch_get_main_queue(), ^{
                                      [self finish:image error:error];
                                      if (image) CGImageRelease(image);
                                  });
                              }];
}

- (void)contentSharingPicker:(SCContentSharingPicker*)picker didCancelForStream:(SCStream*)stream
{
    dispatch_async(dispatch_get_main_queue(), ^{ [self finish:nil error:nil]; });
}

- (void)contentSharingPickerStartDidFailWithError:(NSError*)error
{
    dispatch_async(dispatch_get_main_queue(), ^{ [self finish:nil error:error]; });
}

@end

namespace {

TesseraObserver* observer()
{
    static TesseraObserver* shared = [TesseraObserver new];
    return shared;
}

bool bundled()
{
    return NSBundle.mainBundle.bundleIdentifier.length > 0;
}

void polishMenuBar()
{
    NSMenu* bar = NSApp.mainMenu;
    if (!g_menuBar || bar.numberOfItems == 0) {
        return;
    }
    NSString* window = QCoreApplication::translate("rust", "Window").toNSString();
    for (NSMenuItem* top in bar.itemArray) {
        if ([top.submenu.title isEqualToString:@"QtWindowMenu"]) {
            top.hidden = YES;
        } else if ([top.submenu.title isEqualToString:window]) {
            NSApp.windowsMenu = top.submenu;
        }
    }
    for (NSMenuItem* item in bar.itemArray.firstObject.submenu.itemArray) {
        if ([item.title hasPrefix:@"About Qt"]) {
            item.hidden = YES;
        } else if ([item.keyEquivalent isEqualToString:@","]) {
            item.title = QCoreApplication::translate("rust", "Settings…").toNSString();
        }
    }
}

void retranslateMenuBar()
{
    if (!g_menuBar) {
        return;
    }
    const auto shown = [](QObject* object) { return QCoreApplication::translate("rust", object->property("source").toByteArray().constData()); };
    for (QMenu* menu : g_menuBar->findChildren<QMenu*>()) {
        menu->setTitle(shown(menu));
        for (QAction* action : menu->actions()) {
            if (action->property("source").isValid()) {
                action->setText(shown(action));
            }
        }
    }
    dispatch_async(dispatch_get_main_queue(), ^{ polishMenuBar(); });
}

void buildMenuBar()
{
    [NSUserDefaults.standardUserDefaults registerDefaults:@{ @"NSDisabledDictationMenuItem" : @YES, @"NSDisabledCharacterPaletteMenuItem" : @YES }];
    g_menuBar = new QMenuBar;
    const auto menu = [](const char* source) {
        QMenu* created = g_menuBar->addMenu(QString::fromLatin1(source));
        created->setProperty("source", QByteArray(source));
        return created;
    };
    const auto action = [](QMenu* menu, const char* source, auto run) {
        QAction* created = menu->addAction(QString::fromUtf8(source));
        created->setProperty("source", QByteArray(source));
        QObject::connect(created, &QAction::triggered, created, run);
        return created;
    };
    const auto ask = [](const char* id) { return [id] { emitSignal(Menu, text(id)); }; };

    QMenu* file = menu("File");
    action(file, "About Tessera", ask("about"))->setMenuRole(QAction::AboutRole);
    QAction* settings = action(file, "Settings…", ask("settings"));
    settings->setMenuRole(QAction::PreferencesRole);
    settings->setShortcut(QKeySequence::Preferences);
    QAction* quit = action(file, "Quit Tessera", ask("quit"));
    quit->setMenuRole(QAction::QuitRole);
    quit->setShortcut(QKeySequence::Quit);
    action(file, "Remove Tessera from this Mac…", ask("remove"))->setMenuRole(QAction::ApplicationSpecificRole);
    action(file, "Close window", [] { [NSApp.keyWindow performClose:nil]; });

    QMenu* edit = menu("Edit");
    const struct { const char* source; int key; Qt::KeyboardModifiers modifiers; bool separated; } edits[] = {
        { "Undo", Qt::Key_Z, Qt::ControlModifier, false }, { "Redo", Qt::Key_Z, Qt::ControlModifier | Qt::ShiftModifier, false }, { "Cut", Qt::Key_X, Qt::ControlModifier, true },
        { "Copy", Qt::Key_C, Qt::ControlModifier, false }, { "Paste", Qt::Key_V, Qt::ControlModifier, false }, { "Select all", Qt::Key_A, Qt::ControlModifier, false },
    };
    for (const auto& item : edits) {
        if (item.separated) {
            edit->addSeparator();
        }
        action(edit, item.source, [key = item.key, modifiers = item.modifiers] { sendToFocus(key, modifiers); });
    }

    QMenu* windows = menu("Window");
    action(windows, "Minimize", [] { [NSApp.keyWindow performMiniaturize:nil]; })->setShortcut(QKeySequence(QStringLiteral("Ctrl+M")));
    action(windows, "Zoom", [] { [NSApp.keyWindow performZoom:nil]; });
    retranslateMenuBar();
}

}

namespace tessera::platform {

void prepare()
{
    auto* application = QCoreApplication::instance();
    application->installEventFilter(new MacWatcher(application));
}

void applyWindow(QWindow* window, bool dark)
{
    g_dark = dark;
    NSWindow* shown = native(window);
    if (!shown) {
        return;
    }
    shown.appearance = [NSAppearance appearanceNamed:dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua];
    if (window == quickWindow()) {
        if (![shown isKindOfClass:NSPanel.class]) {
            return;
        }
        auto* panel = static_cast<NSPanel*>(shown);
        if (!(panel.styleMask & NSWindowStyleMaskNonactivatingPanel)) {
            panel.styleMask |= NSWindowStyleMaskNonactivatingPanel;
            if ([panel respondsToSelector:@selector(_setPreventsActivation:)]) {
                [panel _setPreventsActivation:YES];
            }
        }
        panel.hidesOnDeactivate = NO;
        panel.becomesKeyOnlyIfNeeded = NO;
        panel.level = NSPopUpMenuWindowLevel;
        panel.animationBehavior = NSWindowAnimationBehaviorUtilityWindow;
        panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorIgnoresCycle;
    }
}

bool grabKeyboard(QWindow*)
{
    return true;
}

void releaseKeyboard()
{
}

std::uint64_t parentWindow(QWindow*)
{
    return 0;
}

void copySecret(const QString& value)
{
    NSPasteboard* pasteboard = NSPasteboard.generalPasteboard;
    [pasteboard prepareForNewContentsWithOptions:NSPasteboardContentsCurrentHostOnly];
    [pasteboard setString:value.toNSString() forType:NSPasteboardTypeString];
    [pasteboard setString:@"" forType:@"org.nspasteboard.ConcealedType"];
    [pasteboard setString:@"" forType:@"org.nspasteboard.TransientType"];
    g_copied = pasteboard.changeCount;
}

bool clearSecretIf(const QString&)
{
    NSPasteboard* pasteboard = NSPasteboard.generalPasteboard;
    if (g_copied < 0 || pasteboard.changeCount != g_copied) {
        return false;
    }
    [pasteboard clearContents];
    g_copied = -1;
    return true;
}

QIcon trayIcon(int state)
{
    QIcon icon;
    for (const int scale : { 1, 2 }) {
        QPixmap picture(18 * scale, 18 * scale);
        picture.setDevicePixelRatio(scale);
        picture.fill(Qt::transparent);
        QPainter painter(&picture);
        painter.setRenderHint(QPainter::Antialiasing);
        painter.setPen(Qt::NoPen);
        const struct { qreal x, y, opacity; } tiles[] = { { 2, 2, 1 }, { 9.5, 2, 0.55 }, { 2, 9.5, 0.4 }, { 9.5, 9.5, 1 } };
        for (const auto& tile : tiles) {
            if (state == 2 && tile.x > 9 && tile.y > 9) {
                painter.setBrush(Qt::black);
                painter.drawEllipse(QRectF(tile.x + 0.75, tile.y + 0.75, 5, 5));
                continue;
            }
            painter.setBrush(QColor::fromRgbF(0, 0, 0, tile.opacity));
            painter.drawRoundedRect(QRectF(tile.x, tile.y, 6.5, 6.5), 1.6, 1.6);
        }
        painter.end();
        icon.addPixmap(picture);
    }
    icon.setIsMask(true);
    return icon;
}

bool trayClickToggles()
{
    return false;
}

bool placesWindows()
{
    return true;
}

bool mouseHeld()
{
    return NSEvent.pressedMouseButtons != 0;
}

void retranslate()
{
    retranslateMenuBar();
}

bool useSoftwareWithoutOpenGL()
{
    return false;
}

}

extern "C" {

void tesseraMacPrepare(const char* home)
{
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, QString::fromUtf8(home));
    qputenv("QT_MAC_SET_RAISE_PROCESS", "0");
    qputenv("QV4_FORCE_INTERPRETER", "1");
}

void tesseraMacStart(Sink sink)
{
    g_sink = sink;
    onMain(^{
        TesseraObserver* shared = observer();
        NSNotificationCenter* workspace = NSWorkspace.sharedWorkspace.notificationCenter;
        [workspace addObserver:shared selector:@selector(locked:) name:NSWorkspaceWillSleepNotification object:nil];
        [workspace addObserver:shared selector:@selector(locked:) name:NSWorkspaceSessionDidResignActiveNotification object:nil];
        [workspace addObserver:shared selector:@selector(motion:) name:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification object:nil];
        [NSDistributedNotificationCenter.defaultCenter addObserver:shared
                                                          selector:@selector(locked:)
                                                              name:@"com.apple.screenIsLocked"
                                                            object:nil
                                                suspensionBehavior:NSNotificationSuspensionBehaviorDeliverImmediately];
        [NSDistributedNotificationCenter.defaultCenter addObserver:shared
                                                          selector:@selector(layoutChanged:)
                                                              name:(__bridge NSString*)kTISNotifySelectedKeyboardInputSourceChanged
                                                            object:nil
                                                suspensionBehavior:NSNotificationSuspensionBehaviorDeliverImmediately];
        [NSNotificationCenter.defaultCenter addObserver:shared selector:@selector(launched:) name:NSApplicationDidFinishLaunchingNotification object:nil];
        if (bundled()) {
            UNUserNotificationCenter.currentNotificationCenter.delegate = shared;
        }
        const EventTypeSpec pressed = { kEventClassKeyboard, kEventHotKeyPressed };
        InstallApplicationEventHandler(&hotKeyPressed, 1, &pressed, nullptr, nullptr);
        buildMenuBar();
        [shared motion:nil];
    });
}

void tesseraMacActivate()
{
    onMain(^{ [NSApp activateIgnoringOtherApps:YES]; });
}

void tesseraMacAbout()
{
    onMain(^{
        [NSApp activateIgnoringOtherApps:YES];
        [NSApp orderFrontStandardAboutPanel:nil];
    });
}

bool tesseraMacConfirmQuit(const char* title, const char* body, const char* quit, const char* cancel, const char* never)
{
    __block bool agreed = true;
    onMain(^{
        NSUserDefaults* defaults = NSUserDefaults.standardUserDefaults;
        if ([defaults boolForKey:@"QuitWithoutAsking"]) {
            return;
        }
        [NSApp activateIgnoringOtherApps:YES];
        NSAlert* alert = [NSAlert new];
        alert.messageText = text(title);
        alert.informativeText = text(body);
        [alert addButtonWithTitle:text(quit)];
        [alert addButtonWithTitle:text(cancel)];
        alert.showsSuppressionButton = YES;
        alert.suppressionButton.title = text(never);
        agreed = [alert runModal] == NSAlertFirstButtonReturn;
        if (agreed && alert.suppressionButton.state == NSControlStateValueOn) {
            [defaults setBool:YES forKey:@"QuitWithoutAsking"];
        }
    });
    return agreed;
}

int tesseraMacConfirmRemoval(const char* title, const char* body, const char* vault, const char* remove, const char* cancel)
{
    __block int answer = 0;
    onMain(^{
        [NSApp activateIgnoringOtherApps:YES];
        NSAlert* alert = [NSAlert new];
        alert.messageText = text(title);
        alert.informativeText = text(body);
        [alert addButtonWithTitle:text(remove)].hasDestructiveAction = YES;
        [alert addButtonWithTitle:text(cancel)];
        if (vault) {
            alert.showsSuppressionButton = YES;
            alert.suppressionButton.title = text(vault);
        }
        if ([alert runModal] == NSAlertFirstButtonReturn) {
            answer = vault && alert.suppressionButton.state == NSControlStateValueOn ? 2 : 1;
        }
    });
    return answer;
}

bool tesseraMacTrash(const char* path)
{
    NSError* error = nil;
    if ([NSFileManager.defaultManager trashItemAtURL:[NSURL fileURLWithPath:text(path)] resultingItemURL:nil error:&error]) {
        return true;
    }
    fprintf(stderr, "Cannot move %s to the Trash: %s\n", path, error.localizedDescription.UTF8String);
    return false;
}

char* tesseraMacFront(bool withTitle)
{
    __block NSRunningApplication* front = nil;
    onMain(^{ front = NSWorkspace.sharedWorkspace.frontmostApplication; });
    if (!front || front.processIdentifier == NSProcessInfo.processInfo.processIdentifier) {
        return nullptr;
    }
    const pid_t pid = front.processIdentifier;
    long number = 0;
    NSMutableArray<NSNumber*>* others = [NSMutableArray array];
    NSArray* windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    for (NSDictionary* window in windows) {
        if ([window[(__bridge NSString*)kCGWindowOwnerPID] intValue] == pid && [window[(__bridge NSString*)kCGWindowLayer] intValue] == 0 && canBeSeen(window)) {
            NSNumber* found = window[(__bridge NSString*)kCGWindowNumber];
            if (number == 0) {
                number = found.longValue;
            }
            [others addObject:found];
        }
    }
    NSString* title = @"";
    if (withTitle && AXIsProcessTrusted()) {
        AXUIElementRef application = AXUIElementCreateApplication(pid);
        AXUIElementSetMessagingTimeout(application, 0.2f);
        CFTypeRef focused = nullptr;
        if (AXUIElementCopyAttributeValue(application, kAXFocusedWindowAttribute, &focused) == kAXErrorSuccess && focused) {
            CFTypeRef value = nullptr;
            if (AXUIElementCopyAttributeValue(static_cast<AXUIElementRef>(focused), kAXTitleAttribute, &value) == kAXErrorSuccess && value) {
                id found = CFBridgingRelease(value);
                title = [found isKindOfClass:NSString.class] ? found : @"";
            }
            CFRelease(focused);
        }
        CFRelease(application);
    }
    NSArray* parts = @[ [NSString stringWithFormat:@"mac:%d:%ld", pid, number], title, front.localizedName ?: @"", front.bundleIdentifier ?: @"", [others componentsJoinedByString:@","] ];
    NSData* json = [NSJSONSerialization dataWithJSONObject:parts options:0 error:nil];
    return owned([[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding]);
}

bool tesseraMacFocusStillIn(int pid, long number)
{
    CGRect expected = CGRectNull;
    NSArray* described = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionIncludingWindow, static_cast<CGWindowID>(number)));
    NSDictionary* window = described.firstObject;
    if (!window || !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)window[(__bridge NSString*)kCGWindowBounds], &expected)) {
        return false;
    }
    bool same = false;
    AXUIElementRef application = AXUIElementCreateApplication(pid);
    AXUIElementSetMessagingTimeout(application, 0.2f);
    CFTypeRef focused = nullptr;
    if (AXUIElementCopyAttributeValue(application, kAXFocusedWindowAttribute, &focused) == kAXErrorSuccess && focused) {
        CFTypeRef position = nullptr;
        CFTypeRef size = nullptr;
        CGRect actual = CGRectNull;
        if (AXUIElementCopyAttributeValue(static_cast<AXUIElementRef>(focused), kAXPositionAttribute, &position) == kAXErrorSuccess
            && AXUIElementCopyAttributeValue(static_cast<AXUIElementRef>(focused), kAXSizeAttribute, &size) == kAXErrorSuccess
            && AXValueGetValue(static_cast<AXValueRef>(position), static_cast<AXValueType>(kAXValueCGPointType), &actual.origin)
            && AXValueGetValue(static_cast<AXValueRef>(size), static_cast<AXValueType>(kAXValueCGSizeType), &actual.size)) {
            same = CGRectEqualToRect(CGRectIntegral(actual), CGRectIntegral(expected));
        }
        if (position) CFRelease(position);
        if (size) CFRelease(size);
        CFRelease(focused);
    }
    CFRelease(application);
    return same;
}

bool tesseraMacTrusted(bool ask)
{
    return AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef) @{ (__bridge NSString*)kAXTrustedCheckOptionPrompt : @(ask) });
}

char* tesseraMacBuild()
{
    SecStaticCodeRef installed = nullptr;
    SecCodeRef running = nullptr;
    SecRequirementRef requirement = nullptr;
    CFStringRef described = nullptr;
    NSString* build = nil;
    if (SecStaticCodeCreateWithPath((__bridge CFURLRef)NSBundle.mainBundle.bundleURL, kSecCSDefaultFlags, &installed) == errSecSuccess
        && SecCodeCopySelf(kSecCSDefaultFlags, &running) == errSecSuccess
        && SecCodeCopyDesignatedRequirement(installed, kSecCSDefaultFlags, &requirement) == errSecSuccess
        && SecCodeCheckValidity(running, kSecCSDefaultFlags, requirement) == errSecSuccess
        && SecRequirementCopyString(requirement, kSecCSDefaultFlags, &described) == errSecSuccess) {
        build = CFBridgingRelease(described);
    }
    if (requirement) CFRelease(requirement);
    if (running) CFRelease(running);
    if (installed) CFRelease(installed);
    return owned(build);
}

void tesseraMacOpenPane(const char* pane)
{
    NSString* address = [@"x-apple.systempreferences:" stringByAppendingString:text(pane)];
    onMain(^{ [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:address]]; });
}

int tesseraMacSecureInputOwner()
{
    if (!IsSecureEventInputEnabled()) {
        return 0;
    }
    NSDictionary* session = CFBridgingRelease(CGSessionCopyCurrentDictionary());
    return [session[@"kCGSSessionSecureInputPID"] intValue];
}

char* tesseraMacProgramName(int pid)
{
    return owned([NSRunningApplication runningApplicationWithProcessIdentifier:pid].localizedName);
}

void* tesseraMacKeys()
{
    const struct { CGKeyCode code; CGEventFlags flag; } modifiers[] = {
        { kVK_Command, kCGEventFlagMaskCommand }, { kVK_Shift, kCGEventFlagMaskShift }, { kVK_Option, kCGEventFlagMaskAlternate }, { kVK_Control, kCGEventFlagMaskControl },
    };
    CGEventFlags held = 0;
    for (int waited = 0; waited < 40; ++waited) {
        held = CGEventSourceFlagsState(kCGEventSourceStateHIDSystemState) & (kCGEventFlagMaskCommand | kCGEventFlagMaskShift | kCGEventFlagMaskAlternate | kCGEventFlagMaskControl);
        if (!held) {
            break;
        }
        usleep(25000);
    }
    if (held) {
        CGEventSourceRef source = CGEventSourceCreate(kCGEventSourceStatePrivate);
        for (const auto& modifier : modifiers) {
            if (held & modifier.flag) {
                held &= ~modifier.flag;
                post(source, { modifier.code, held }, false, nil);
            }
        }
        if (source) CFRelease(source);
    }
    TesseraKeys* keys = [TesseraKeys new];
    __block bool switched = false;
    onMain(^{
        keys.codesOnly = readsKeyCodesOnly(NSWorkspace.sharedWorkspace.frontmostApplication);
        switched = [keys leaveInputMethod];
    });
    if (switched) {
        usleep(150000);
    }
    onMain(^{ [keys read]; });
    return (void*)CFBridgingRetain(keys);
}

void tesseraMacFreeKeys(void* value)
{
    TesseraKeys* keys = CFBridgingRelease(value);
    if (keys.previous) {
        usleep(100000);
        onMain(^{ [keys restoreInputMethod]; });
    }
}

bool tesseraMacType(void* value, const char* character)
{
    TesseraKeys* keys = (__bridge TesseraKeys*)value;
    if (keys.version != g_layoutVersion.load()) {
        onMain(^{ [keys read]; });
    }
    CGEventSourceRef source = CGEventSourceCreate(kCGEventSourceStatePrivate);
    if (!source) {
        return false;
    }
    NSString* typed = text(character);
    if ([typed isEqualToString:@"\n"]) {
        tap(source, { kVK_Return, 0 }, @"\r");
    } else if ([typed isEqualToString:@"\t"]) {
        tap(source, { kVK_Tab, 0 }, typed);
    } else if (NSData* found = keys.layout[typed]) {
        const auto* presses = static_cast<const KeyPress*>(found.bytes);
        const NSUInteger count = found.length / sizeof(KeyPress);
        if (count == 1 || !keys.codesOnly) {
            tap(source, presses[count - 1], typed);
        } else {
            for (NSUInteger index = 0; index < count; ++index) {
                tap(source, presses[index], nil);
            }
        }
    } else {
        KeyPress press { UNUSED_KEY, 0 };
        if (NSData* similar = keys.fallback[typed]) {
            [similar getBytes:&press length:sizeof(press)];
        }
        tap(source, press, typed);
    }
    CFRelease(source);
    return true;
}

int tesseraMacBind(const char* key, bool meta, bool control, bool option, bool shift)
{
    NSString* name = text(key);
    __block int result = 0;
    onMain(^{
        const int code = keyCode(name);
        if (code < 0) {
            result = 2;
            return;
        }
        const UInt32 modifiers = (meta ? cmdKey : 0) | (control ? controlKey : 0) | (option ? optionKey : 0) | (shift ? shiftKey : 0);
        if (systemHolds(code, modifiers)) {
            result = 1;
            return;
        }
        const OSStatus status = RegisterEventHotKey(static_cast<UInt32>(code), modifiers, EventHotKeyID { 'Tsra', 1 }, GetApplicationEventTarget(), 0, &g_hotKey);
        result = status == noErr ? 0 : status == eventHotKeyExistsErr ? 1 : 3;
    });
    return result;
}

void tesseraMacUnbind()
{
    onMain(^{
        if (g_hotKey) {
            UnregisterEventHotKey(g_hotKey);
            g_hotKey = nullptr;
        }
    });
}

int tesseraMacNotifications()
{
    if (!bundled()) {
        return 2;
    }
    __block int state = 0;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [UNUserNotificationCenter.currentNotificationCenter getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings* settings) {
        state = settings.authorizationStatus == UNAuthorizationStatusNotDetermined ? 0 : settings.authorizationStatus == UNAuthorizationStatusDenied ? 1 : 2;
        dispatch_semaphore_signal(done);
    }];
    dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC));
    return state;
}

void tesseraMacNotify(const char* title, const char* body, bool open)
{
    if (!bundled()) {
        fprintf(stderr, "%s %s\n", title, body);
        return;
    }
    UNMutableNotificationContent* content = [UNMutableNotificationContent new];
    content.title = text(title);
    content.body = text(body);
    content.userInfo = @{ @"open" : @(open) };
    UNUserNotificationCenter* center = UNUserNotificationCenter.currentNotificationCenter;
    [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert
                          completionHandler:^(BOOL granted, NSError* error) {
                              if (!granted) {
                                  fprintf(stderr, "Notifications are not allowed: %s\n", error.localizedDescription.UTF8String ?: "declined");
                                  return;
                              }
                              UNNotificationRequest* request = [UNNotificationRequest requestWithIdentifier:NSUUID.UUID.UUIDString content:content trigger:nil];
                              [center addNotificationRequest:request withCompletionHandler:nil];
                          }];
}

char* tesseraMacLoginItem(bool enabled)
{
    if (!bundled()) {
        return enabled ? owned(@"Tessera runs outside its application bundle") : nullptr;
    }
    SMAppService* service = SMAppService.mainAppService;
    const bool registered = service.status == SMAppServiceStatusEnabled || service.status == SMAppServiceStatusRequiresApproval;
    if (registered == enabled) {
        return nullptr;
    }
    NSError* error = nil;
    const BOOL changed = enabled ? [service registerAndReturnError:&error] : [service unregisterAndReturnError:&error];
    return changed ? nullptr : owned(error.localizedDescription ?: @"refused");
}

char* tesseraMacBundleIdentifier()
{
    return owned(NSBundle.mainBundle.bundleIdentifier);
}

char* tesseraMacComputerName()
{
    return owned(NSHost.currentHost.localizedName);
}

int tesseraMacChooseFile(bool save, const char* title, const char* suggested, char** chosen)
{
    NSString* message = text(title);
    NSString* name = text(suggested);
    __block NSString* path = nil;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    dispatch_async(dispatch_get_main_queue(), ^{
        NSSavePanel* panel = save ? [NSSavePanel savePanel] : [NSOpenPanel openPanel];
        panel.message = message;
        panel.level = NSPopUpMenuWindowLevel;
        if (!save) {
            panel.directoryURL = [NSFileManager.defaultManager URLsForDirectory:NSDownloadsDirectory inDomains:NSUserDomainMask].firstObject;
        }
        if (save) {
            panel.nameFieldStringValue = name;
        }
        [NSApp activateIgnoringOtherApps:YES];
        [panel beginWithCompletionHandler:^(NSModalResponse answer) {
            path = answer == NSModalResponseOK ? panel.URL.path : nil;
            dispatch_semaphore_signal(done);
        }];
    });
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    *chosen = owned(path);
    return path ? 1 : 0;
}

int tesseraMacCaptureScreen(const char* target)
{
    NSURL* file = [NSURL fileURLWithPath:text(target)];
    if (@available(macOS 14.0, *)) {
        __block int result = 0;
        static TesseraPicker* watcher = nil;
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        dispatch_async(dispatch_get_main_queue(), ^{
            if (watcher) {
                [watcher finish:nil error:nil];
            }
            watcher = [TesseraPicker new];
            watcher.done = ^(CGImageRef image, NSError* error) {
                if (image) {
                    NSData* png = [[[NSBitmapImageRep alloc] initWithCGImage:image] representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                    result = [png writeToURL:file atomically:NO] ? 1 : 2;
                } else if (error) {
                    fprintf(stderr, "Screen capture failed: %s\n", error.localizedDescription.UTF8String);
                    result = 2;
                }
                watcher = nil;
                dispatch_semaphore_signal(done);
            };
            SCContentSharingPicker* picker = SCContentSharingPicker.sharedPicker;
            SCContentSharingPickerConfiguration* configuration = [SCContentSharingPickerConfiguration new];
            configuration.allowedPickerModes = SCContentSharingPickerModeSingleWindow | SCContentSharingPickerModeSingleDisplay;
            picker.defaultConfiguration = configuration;
            [picker addObserver:watcher];
            picker.active = YES;
            [picker present];
        });
        dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
        return result;
    }
    return CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() ? 3 : 4;
}

}
