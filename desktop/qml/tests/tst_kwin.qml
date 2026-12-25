import QtQuick
import QtTest

TestCase {
    name: "KWinTarget"

    function readScript(name = "kwin-target.js") {
        const request = new XMLHttpRequest()
        request.open("GET", Qt.resolvedUrl("../../data/" + name), false)
        request.send()
        compare(request.status, 200, name + " is readable")
        return request.responseText.replace("__TESSERA_PID__", "4242")
    }

    function fakeSignal() {
        return {
            handlers: [],
            connect: function(handler) { this.handlers.push(handler) },
            disconnect: function(handler) { this.handlers = this.handlers.filter(known => known !== handler) },
            emit: function(...values) { this.handlers.forEach(handler => handler(...values)) }
        }
    }

    function kwinWindow(id, caption, resourceClass, pid) {
        return {
            normalWindow: true,
            pid: pid || 100,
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
        const window = kwinWindow(id, "Tessera", "dev.panzer.tessera.Desktop", 4242)
        window.frameGeometry = { x: 100, y: 100, width: width, height: 300 }
        if (fixed) {
            window.minSize = { width: width, height: 20 }
            window.maxSize = { width: width, height: 2147483647 }
        } else {
            window.minSize = { width: width, height: 300 }
            window.maxSize = { width: width, height: 300 }
        }
        return window
    }

    function runScript(windows, focusPolicy, running = true) {
        const kwin = { sent: [], handlers: {}, windows: windows, running: running }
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
        const answers = {
            "GetConnectionUnixProcessID": name => name === "org.freedesktop.impl.portal.desktop.kde" ? 777 : 0,
            "NameHasOwner": name => kwin.running
        }
        const callDBus = (...values) => {
            if (values[0] === "org.freedesktop.DBus") {
                values[values.length - 1](answers[values[3]](values[4]))
                return
            }
            kwin.sent.push(values.slice(3))
        }
        const run = new Function("workspace", "options", "KWin", "callDBus", readScript())
        run(kwin.workspace, kwin.options, KWin, callDBus)
        return kwin
    }

    function runHold(windows, target, focusPolicy = 1) {
        const signal = () => ({ handlers: [], connect: function(handler) { this.handlers.push(handler) }, disconnect: function(handler) { this.handlers = this.handlers.filter(known => known !== handler) } })
        const workspace = {
            activeWindow: target,
            stackingOrder: windows.slice(),
            currentDesktop: "one",
            windowActivated: signal(),
            windowRemoved: signal(),
            currentDesktopChanged: signal(),
            windowList: () => windows
        }
        const script = readScript("kwin-hold.js").replace("__TARGET__", target.internalId).replace("__HOLD__", "60000")
        new Function("workspace", "options", script)(workspace, { focusPolicy: focusPolicy })
        workspace.activate = function(window) {
            this.activeWindow = window
            this.windowActivated.handlers.slice().forEach(handler => handler(window))
        }
        return workspace
    }

    function test_typing_keeps_the_focus_on_its_window_while_the_pointer_moves() {
        const login = kwinWindow("login", "Sign in", "firefox")
        const notes = kwinWindow("notes", "Notes", "org.example.Editor")
        const workspace = runHold([notes, login], login)
        workspace.activate(notes)
        compare(workspace.activeWindow, login, "the window under the pointer does not keep the focus")
        workspace.activate(null)
        compare(workspace.activeWindow, login)
        const dialog = kwinWindow("dialog", "Allow typing", "xdg-desktop-portal-kde", 300)
        dialog.dialog = true
        workspace.windowList().push(dialog)
        workspace.activate(dialog)
        compare(workspace.activeWindow, dialog, "a window that opens now, such as a permission request, keeps its focus")
        workspace.activate(notes)
        compare(workspace.activeWindow, notes, "while it is open the target is never raised over it")
        workspace.windowList().pop()
        workspace.windowRemoved.handlers.slice().forEach(handler => handler(dialog))
        compare(workspace.activeWindow, login, "the focus comes back after it closes")
        workspace.stackingOrder.push(workspace.stackingOrder.splice(workspace.stackingOrder.indexOf(notes), 1)[0])
        workspace.activate(notes)
        compare(workspace.activeWindow, login, "with focus follows mouse a raised window may be a hover, so it is taken back too")
        workspace.activate(notes)
        compare(workspace.activeWindow, notes, "after three take-aways the focus is left where it went")
        compare(workspace.windowActivated.handlers.length, 0, "the hold ends")

        const terminal = kwinWindow("terminal", "Terminal", "org.kde.konsole")
        const tiled = runHold([login, terminal], login)
        tiled.activate(terminal)
        compare(tiled.activeWindow, login, "a tiled window that was on top all along does not end the hold")

        const moved = runHold([notes, login], login)
        moved.currentDesktop = "two"
        moved.currentDesktopChanged.handlers.slice().forEach(handler => handler())
        moved.activate(notes)
        compare(moved.activeWindow, notes, "switching the desktop ends the hold")
    }

    function test_with_click_to_focus_any_other_window_the_person_picks_ends_typing() {
        const login = kwinWindow("login", "Sign in", "firefox")
        const notes = kwinWindow("notes", "Notes", "org.example.Editor")
        const workspace = runHold([notes, login], login, 0)
        workspace.activate(null)
        compare(workspace.activeWindow, login, "nothing active after the quick window closed gives the focus back")
        workspace.activate(notes)
        compare(workspace.activeWindow, notes, "a click or Alt+Tab is never fought")
        compare(workspace.windowActivated.handlers.length, 0)
    }

    function test_the_window_under_a_newly_opened_quick_window_is_always_the_target() {
        const login = kwinWindow("login", "Sign in", "firefox")
        const started = runScript([login], 1, false)
        compare(started.sent.filter(call => call[0] === "targetChanged").length, 0, "Tessera was not listening yet")
        started.running = true
        const quick = tesseraWindow("quick", 580, true)
        started.windows.push(quick)
        started.handlers.added(quick)
        const targets = started.sent.filter(call => call[0] === "targetChanged").map(call => call.slice(1))
        compare(targets.length, 1, "opening the quick window reports the window it opens over")
        compare(targets.pop(), ["login", "Sign in", "firefox", "firefox", true], "also when the first report after a start was lost")
    }

    function test_kwin_script_follows_the_target_window_and_its_caption() {
        const first = kwinWindow("window-one", "GitHub — Mozilla Firefox", "firefox")
        const second = kwinWindow("window-two", "GitLab", "org.example.Browser")
        const kwin = runScript([first, second], 0)
        const targets = () => kwin.sent.filter(call => call[0] === "targetChanged").map(call => call.slice(1))

        compare(kwin.sent[0], ["focusFollowsMouse", false])
        compare(targets(), [["window-one", "GitHub — Mozilla Firefox", "firefox", "firefox", true]])
        first.caption = "GitLab — Mozilla Firefox"
        first.captionChanged.emit()
        compare(targets().pop(), ["window-one", "GitLab — Mozilla Firefox", "firefox", "firefox", true])

        kwin.handlers.activated(second)
        compare(targets().pop(), ["window-two", "GitLab", "org.example.Browser", "org.example.Browser", true])
        compare(first.captionChanged.handlers.length, 0)
        const count = kwin.sent.length
        first.caption = "Ignored"
        first.captionChanged.emit()
        compare(kwin.sent.length, count)

        const quick = tesseraWindow("quick", 580, true)
        kwin.handlers.added(quick)
        kwin.handlers.activated(quick)
        compare(targets().pop(), ["quick", "Tessera", "dev.panzer.tessera.Desktop", "dev.panzer.tessera.Desktop", false], "Tessera is reported as active but never as the target")
        const dialog = kwinWindow("dialog", "Remote Desktop", "org.freedesktop.portal.helper")
        dialog.normalWindow = false
        kwin.handlers.activated(dialog)
        compare(targets().pop(), ["dialog", "Remote Desktop", "org.freedesktop.portal.helper", "org.freedesktop.portal.helper", false])
        const impostor = kwinWindow("impostor", "Remote Control Requested", "xdg-desktop-portal-kde")
        kwin.handlers.activated(impostor)
        compare(targets().pop()[0], "impostor", "a window named like a system dialog is still the active window")
        const login = kwinWindow("login", "Sign in", "firefox")
        login.normalWindow = false
        login.dialog = true
        login.transientFor = impostor
        kwin.handlers.activated(login)
        compare(targets().pop(), ["login", "Sign in", "firefox", "firefox", true], "a login dialog of the app is a target")
        const request = kwinWindow("request", "Allow typing", "xdg-desktop-portal-kde", 300)
        request.normalWindow = false
        request.dialog = true
        request.transientFor = impostor
        kwin.handlers.activated(request)
        compare(targets().pop()[4], false, "a dialog of another program on top of the app is not")
        const ours = kwinWindow("ours", "Choose a file", "dev.panzer.tessera.Desktop", 4242)
        ours.normalWindow = false
        ours.dialog = true
        ours.transientFor = quick
        kwin.handlers.activated(ours)
        compare(targets().pop()[4], false, "Tessera's own dialog is never a target")
        kwin.handlers.removed(second)
        kwin.handlers.activated(null)
        compare(targets().pop(), ["", "", "", "", false])

        kwin.running = false
        const reports = kwin.sent.length
        kwin.handlers.activated(first)
        compare(kwin.sent.length, reports, "a Tessera that quit is never started again by a window report")
    }

    function test_kwin_script_raises_only_the_portal_service_dialog_hidden_behind_tessera() {
        const main = tesseraWindow("main", 1280, false)
        const kwin = runScript([main], 0)
        const dialog = kwinWindow("dialog", "Global Shortcuts Requested", "xdg-desktop-portal-kde", 777)
        kwin.handlers.added(dialog)
        compare(kwin.workspace.activeWindow, dialog)
        kwin.workspace.activeWindow = main
        kwin.handlers.activated(main)
        compare(kwin.workspace.activeWindow, dialog, "Tessera's window taking the focus back before the dialog had it raises the dialog again")
        kwin.handlers.activated(dialog)
        kwin.workspace.activeWindow = main
        const impostor = kwinWindow("impostor", "Remote Control Requested", "xdg-desktop-portal-kde", 555)
        kwin.handlers.added(impostor)
        compare(kwin.workspace.activeWindow, main, "a window that only calls itself a portal is left alone")
        const browser = kwinWindow("browser", "GitHub", "firefox")
        kwin.workspace.activeWindow = browser
        const early = kwinWindow("early", "Global Shortcuts Requested", "xdg-desktop-portal-kde", 777)
        kwin.handlers.added(early)
        compare(kwin.workspace.activeWindow, browser, "a dialog while another app is active is left alone")
        kwin.workspace.activeWindow = main
        kwin.handlers.activated(main)
        compare(kwin.workspace.activeWindow, early, "a dialog that came before Tessera's window is raised once Tessera is active")
        kwin.handlers.activated(early)
        kwin.workspace.activeWindow = main
        kwin.handlers.activated(main)
        compare(kwin.workspace.activeWindow, main, "a dialog that had the focus once is not raised again")
        const focused = kwinWindow("focused", "Global Shortcuts Requested", "xdg-desktop-portal-kde", 777)
        kwin.handlers.activated(focused)
        kwin.workspace.activeWindow = focused
        kwin.handlers.added(focused)
        kwin.workspace.activeWindow = main
        kwin.handlers.activated(main)
        compare(kwin.workspace.activeWindow, focused, "a dialog that had the focus before Tessera's window took it is given it back")
        kwin.handlers.activated(focused)
        const answered = kwinWindow("answered", "Remote Control Requested", "xdg-desktop-portal-kde", 777)
        kwin.workspace.activeWindow = browser
        kwin.handlers.added(answered)
        kwin.handlers.removed(answered)
        kwin.workspace.activeWindow = main
        kwin.handlers.activated(main)
        compare(kwin.workspace.activeWindow, main, "a dialog already closed is never activated")
    }

    function test_a_file_dialog_opened_from_the_quick_window_shows_above_it_and_gives_the_focus_back() {
        const main = tesseraWindow("main", 1280, false)
        const kwin = runScript([main], 1)
        const quick = tesseraWindow("quick", 580, true)
        kwin.workspace.stackingOrder.push(quick)
        kwin.handlers.added(quick)
        kwin.workspace.activeWindow = quick
        kwin.handlers.activated(quick)
        compare(quick.keepAbove, true)

        const chooser = kwinWindow("chooser", "KeePassXC", "xdg-desktop-portal-kde", 777)
        chooser.frameGeometry = { x: 0, y: 0, width: 4000, height: 2000 }
        kwin.workspace.stackingOrder.push(chooser)
        kwin.handlers.added(chooser)
        compare(quick.keepAbove, false, "the overlay stops covering the file dialog")
        compare(kwin.workspace.activeWindow, chooser)
        const sent = kwin.sent.length
        kwin.workspace.cursorPos = { x: 10, y: 10 }
        kwin.handlers.activated(chooser)
        compare(kwin.workspace.activeWindow, chooser, "with focus follows mouse the dialog keeps the focus")
        verify(!kwin.sent.slice(sent).some(call => call[0] === "quickDeactivated"), "the overlay is not closed by its own dialog")

        const folder = kwinWindow("folder", "New Folder", "xdg-desktop-portal-kde", 777)
        kwin.handlers.added(folder)
        kwin.handlers.removed(folder)
        compare(quick.keepAbove, false, "a second dialog closing leaves the file dialog in front")
        kwin.handlers.removed(chooser)
        compare(quick.keepAbove, true, "the overlay is kept above again")
        compare(kwin.workspace.activeWindow, quick, "and has the keyboard back")

        const other = kwinWindow("other", "Open", "org.example.Editor", 555)
        kwin.handlers.added(other)
        compare(quick.keepAbove, true, "another app's window does not lower the overlay")
    }

    function test_the_main_window_changes_its_size_around_its_middle() {
        const main = tesseraWindow("main", 880, false)
        main.frameGeometry = { x: 2760, y: 514, width: 880, height: 452 }
        runScript([main], 0)
        const change = geometry => {
            const before = main.frameGeometry
            main.frameGeometry = geometry
            main.frameGeometryChanged.emit(before)
            return [main.frameGeometry.x, main.frameGeometry.y, main.frameGeometry.width, main.frameGeometry.height]
        }
        compare(change({ x: 2760, y: 514, width: 880, height: 620 }), [2760, 430, 880, 620], "a taller step grows both ways")
        compare(change({ x: 2760, y: 430, width: 1080, height: 720 }), [2660, 380, 1080, 720], "the list after the setup takes the same middle")
        compare(change({ x: 300, y: 200, width: 1080, height: 720 }), [300, 200, 1080, 720], "a window that is moved stays where it was put")
        main.frameGeometry = { x: 1920, y: 40, width: 460, height: 346 }
        compare(change({ x: 1920, y: 40, width: 1080, height: 748 }), [1920, 40, 1080, 748], "unlocking in a corner stays on the screen")
        main.frameGeometry = { x: 4020, y: 1094, width: 460, height: 346 }
        compare(change({ x: 4020, y: 1094, width: 1080, height: 748 }), [3400, 692, 1080, 748], "in the opposite corner too")
        main.frameGeometry = { x: 1920, y: 40, width: 460, height: 346 }
        compare(change({ x: 1610, y: 40, width: 1080, height: 748 }), [1920, 40, 1080, 748], "KWin grows a window around its middle by itself, also off the screen")
        main.frameGeometry = { x: 2760, y: 514, width: 880, height: 452 }
        compare(change({ x: 1930, y: 50, width: 1270, height: 1380 }), [1930, 50, 1270, 1380], "a tiling script that KWin knows nothing of keeps its place")
        main.tile = {}
        compare(change({ x: 300, y: 200, width: 1280, height: 1400 }), [300, 200, 1280, 1400], "a tiler keeps its place")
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
        compare(kwin.sent.slice(sent), [["quickDeactivated"], ["targetChanged", "editor", "Notes", "org.example.Editor", "org.example.Editor", true]], "a click raises the window and closes the quick window")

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
