import QtQuick
import QtTest

TestCase {
    name: "KWinTarget"

    function readScript(name = "kwin-target.js") {
        const request = new XMLHttpRequest()
        request.open("GET", Qt.resolvedUrl("../../data/" + name), false)
        request.send()
        compare(request.status, 200, name + " is readable")
        return request.responseText
    }

    function fakeSignal() {
        return {
            handlers: [],
            connect: function(handler) { this.handlers.push(handler) },
            disconnect: function(handler) { this.handlers = this.handlers.filter(known => known !== handler) },
            emit: function() { this.handlers.forEach(handler => handler()) }
        }
    }

    function kwinWindow(id, caption, resourceClass) {
        return {
            normalWindow: true,
            internalId: id,
            caption: caption,
            resourceClass: resourceClass,
            desktopFileName: resourceClass,
            captionChanged: fakeSignal(),
            frameGeometryChanged: fakeSignal(),
            minSize: { width: 0, height: 0 },
            maxSize: { width: 2147483647, height: 2147483647 }
        }
    }

    function tesseraWindow(id, width, fixed) {
        const window = kwinWindow(id, "Tessera", "dev.panzer.tessera.Desktop")
        window.frameGeometry = { x: 100, y: 100, width: width, height: 300 }
        if (fixed) {
            window.minSize = { width: width, height: 20 }
            window.maxSize = { width: width, height: 2147483647 }
        }
        return window
    }

    function runScript(windows, focusPolicy) {
        const kwin = { sent: [], handlers: {}, windows: windows }
        kwin.workspace = {
            activeWindow: windows[0],
            stackingOrder: windows.slice(),
            cursorPos: { x: 0, y: 0 },
            windowActivated: { connect: handler => kwin.handlers.activated = handler },
            windowRemoved: { connect: handler => kwin.handlers.removed = handler },
            windowAdded: { connect: handler => kwin.handlers.added = handler },
            windowList: () => kwin.windows,
            clientArea: (area, window) => ({ x: 1920, y: 40, width: 2560, height: 1400 })
        }
        kwin.options = { focusPolicy: focusPolicy, configChanged: fakeSignal() }
        const KWin = { PlacementArea: 0 }
        const callDBus = (...values) => kwin.sent.push(values.slice(3))
        const run = new Function("workspace", "options", "KWin", "callDBus", readScript())
        run(kwin.workspace, kwin.options, KWin, callDBus)
        return kwin
    }

    function test_kwin_script_follows_the_target_window_and_its_caption() {
        const first = kwinWindow("window-one", "GitHub — Mozilla Firefox", "firefox")
        const second = kwinWindow("window-two", "GitLab", "org.example.Browser")
        const kwin = runScript([first, second], 0)
        const targets = () => kwin.sent.filter(call => call[0] === "targetChanged").map(call => call.slice(1))

        compare(kwin.sent[0], ["focusFollowsMouse", false])
        compare(targets(), [["window-one", "GitHub — Mozilla Firefox", "firefox", "firefox"]])
        first.caption = "GitLab — Mozilla Firefox"
        first.captionChanged.emit()
        compare(targets().pop(), ["window-one", "GitLab — Mozilla Firefox", "firefox", "firefox"])

        kwin.handlers.activated(second)
        compare(targets().pop(), ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"])
        compare(first.captionChanged.handlers.length, 0)
        const count = kwin.sent.length
        first.caption = "Ignored"
        first.captionChanged.emit()
        compare(kwin.sent.length, count)

        const quick = tesseraWindow("quick", 580, true)
        kwin.handlers.added(quick)
        kwin.handlers.activated(quick)
        compare(targets().pop(), ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"], "Tessera is never the target")
        kwin.handlers.removed(second)
        kwin.handlers.activated(null)
        compare(targets().pop(), ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"])
    }

    function test_only_the_quick_window_is_anchored_and_kept_out_of_the_taskbar() {
        const main = tesseraWindow("main", 1280, false)
        const kwin = runScript([main], 0)
        const quick = tesseraWindow("quick", 580, true)
        kwin.handlers.added(quick)
        compare([quick.frameGeometry.x, quick.frameGeometry.y], [2910, 500])
        compare([quick.skipTaskbar, quick.skipSwitcher, quick.skipPager, quick.keepAbove], [true, true, true, true])
        quick.frameGeometry = { x: 2910, y: 500, width: 580, height: 420 }
        quick.frameGeometryChanged.emit()
        compare([quick.frameGeometry.y, quick.frameGeometry.height], [500, 420], "the quick window grows downwards")
        quick.move = true
        quick.frameGeometry = { x: 100, y: 100, width: 580, height: 420 }
        quick.frameGeometryChanged.emit()
        compare(quick.frameGeometry.y, 100, "a window the user moves stays where it was put")

        compare([main.frameGeometry.x, main.frameGeometry.y], [100, 100])
        main.frameGeometry = { x: 0, y: 0, width: 2560, height: 1400 }
        main.frameGeometryChanged.emit()
        compare([main.frameGeometry.x, main.frameGeometry.y], [0, 0], "the main window maximizes and tiles like any other window")
        compare([main.skipTaskbar, main.skipSwitcher, main.keepAbove], [undefined, undefined, undefined])

        const menu = tesseraWindow("menu", 218, true)
        menu.normalWindow = false
        kwin.handlers.added(menu)
        compare([menu.frameGeometry.x, menu.frameGeometry.y, menu.keepAbove], [100, 100, undefined], "popups such as the overlay's menu are left alone")
    }

    function test_with_focus_follows_mouse_the_pointer_cannot_take_focus_from_the_quick_window() {
        const editor = kwinWindow("editor", "Notes", "org.example.Editor")
        editor.frameGeometry = { x: 0, y: 0, width: 800, height: 600 }
        const browser = kwinWindow("browser", "GitHub", "firefox")
        browser.frameGeometry = { x: 900, y: 0, width: 800, height: 600 }
        const kwin = runScript([editor, browser], 1)
        compare(kwin.sent[0], ["focusFollowsMouse", true])
        const quick = tesseraWindow("quick", 580, true)
        kwin.workspace.stackingOrder.push(quick)
        kwin.handlers.added(quick)
        kwin.workspace.activeWindow = quick
        kwin.handlers.activated(quick)
        const sent = kwin.sent.length

        kwin.workspace.cursorPos = { x: 100, y: 100 }
        kwin.handlers.activated(editor)
        compare(kwin.workspace.activeWindow, quick, "hovering another window gives the focus back")
        compare(kwin.sent.length, sent, "neither the target nor the quick window change")

        kwin.workspace.cursorPos = { x: 1000, y: 100 }
        kwin.handlers.activated(editor)
        compare(kwin.sent.slice(sent).map(call => call[0]), ["quickDeactivated", "targetChanged"], "a window activated by the keyboard closes the quick window")
        kwin.sent = kwin.sent.slice(0, sent)
        kwin.workspace.cursorPos = { x: 100, y: 100 }

        kwin.workspace.stackingOrder = [browser, editor, quick]
        kwin.handlers.activated(editor)
        compare(kwin.sent.slice(sent), [["quickDeactivated"], ["targetChanged", "editor", "Notes", "org.example.Editor", "org.example.Editor"]], "a click raises the window and closes the quick window")

        kwin.handlers.removed(quick)
        kwin.workspace.activeWindow = editor
        kwin.handlers.activated(browser)
        compare(kwin.workspace.activeWindow, editor, "without the quick window focus is left alone")
        kwin.options.focusPolicy = 0
        kwin.options.configChanged.emit()
        compare(kwin.sent.pop(), ["focusFollowsMouse", false])
    }

    function test_launching_again_restores_and_raises_the_main_window_but_not_the_overlay() {
        const main = tesseraWindow("main", 1280, false)
        main.minimized = true
        const quick = tesseraWindow("quick", 580, true)
        const other = kwinWindow("other", "Notes", "org.example.Editor")
        const workspace = { activeWindow: other, windowList: () => [other, quick, main] }
        new Function("workspace", readScript("kwin-raise.js"))(workspace)
        compare(main.minimized, false, "the minimized main window comes back")
        compare(workspace.activeWindow, main, "and takes the focus")
        compare(quick.minimized, undefined, "the overlay is left alone")
    }
}
