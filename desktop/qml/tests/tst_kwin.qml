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
        const kwin = { sent: [], handlers: {}, windows: windows, running: running, clock: 1000000, timers: [], typing: "" }
        kwin.workspace = {
            activeWindow: windows[0],
            stackingOrder: windows.slice(),
            cursorPos: { x: 0, y: 0 },
            currentDesktop: "one",
            currentDesktopChanged: { connect: handler => kwin.handlers.desktop = handler },
            windowActivated: { connect: handler => kwin.handlers.activated = handler },
            windowRemoved: { connect: handler => kwin.handlers.removed = handler },
            windowAdded: { connect: handler => kwin.handlers.added = handler },
            windowList: () => kwin.windows,
            clientArea: (area, window) => ({ x: 1920, y: 40, width: 2560, height: 1400 })
        }
        kwin.options = { focusPolicy: focusPolicy, nextFocusPrefersMouse: focusPolicy > 0, configChanged: fakeSignal() }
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
            if (values[3] === "typingInto") {
                values[4](kwin.typing)
                return
            }
            if (values[3] !== "pointerCalmed") {
                kwin.sent.push(values.slice(3))
            }
        }
        const Timer = function() {
            const timeout = fakeSignal()
            this.timeout = timeout
            this.start = function() { kwin.timers.push({ at: kwin.clock + this.interval, timeout: timeout }) }
        }
        kwin.pass = duration => {
            const end = kwin.clock + duration
            for (;;) {
                const next = kwin.timers.filter(timer => timer.at <= end).sort((left, right) => left.at - right.at)[0]
                if (!next) {
                    break
                }
                kwin.timers = kwin.timers.filter(timer => timer !== next)
                kwin.clock = next.at
                next.timeout.emit()
            }
            kwin.clock = end
        }
        kwin.focus = window => {
            kwin.workspace.activeWindow = window
            kwin.handlers.activated(window)
        }
        kwin.open = window => {
            kwin.windows.push(window)
            kwin.focus(window)
            kwin.handlers.added(window)
        }
        kwin.close = (window, next) => {
            if (next !== undefined) {
                kwin.focus(next)
            }
            kwin.windows = kwin.windows.filter(known => known !== window)
            kwin.handlers.removed(window)
        }
        const run = new Function("workspace", "options", "KWin", "callDBus", "QTimer", "Date", readScript())
        run(kwin.workspace, kwin.options, KWin, callDBus, Timer, { now: () => kwin.clock })
        return kwin
    }

    function sentNames(kwin) {
        return kwin.sent.map(call => call[0])
    }

    function overlayOver(windows, focusPolicy = 1) {
        const kwin = runScript(windows, focusPolicy)
        kwin.quick = tesseraWindow("quick", 580, true)
        kwin.open(kwin.quick)
        kwin.pass(1000)
        kwin.sent = []
        return kwin
    }

    function typingOver(windows, focusPolicy = 1) {
        const kwin = overlayOver(windows, focusPolicy)
        kwin.typing = windows[0].internalId
        kwin.close(kwin.quick, windows[0])
        kwin.sent = []
        return kwin
    }

    function test_the_pointer_decides_nothing_from_opening_the_overlay_to_the_last_key() {
        for (const policy of [1, 2, 3, 0]) {
            const login = kwinWindow("login", "Sign in", "firefox")
            const kwin = overlayOver([login], policy)
            const pointer = () => [kwin.options.focusPolicy, kwin.options.nextFocusPrefersMouse]
            compare(pointer(), [0, false], "the overlay is open")
            kwin.options.focusPolicy = policy
            kwin.options.nextFocusPrefersMouse = policy > 0
            kwin.options.configChanged.emit()
            compare(pointer(), [0, false], "also after the desktop read its settings again")
            compare(kwin.sent.pop(), ["focusPolicy", policy.toString()], "Tessera hears what the person chose")
            kwin.typing = "login"
            kwin.close(kwin.quick, login)
            kwin.pass(20000)
            compare(pointer(), [0, false], "typing takes long")
            kwin.typing = ""
            kwin.pass(1000)
            compare(pointer(), [policy, policy > 0], "the person's own setting is back")
            kwin.pass(5000)
            compare(kwin.timers.length, 0)
        }
    }

    function test_the_persons_focus_setting_comes_back_when_tessera_ends_or_does_not_answer() {
        const login = kwinWindow("login", "Sign in", "firefox")
        const ended = typingOver([login])
        ended.running = false
        ended.pass(1000)
        compare(ended.options.focusPolicy, 1)
        const again = typingOver([login])
        again.typing = ""
        const second = tesseraWindow("second", 580, true)
        again.open(second)
        again.pass(5000)
        compare(again.options.focusPolicy, 0, "a new overlay keeps the pointer calm")
        again.close(second, login)
        again.pass(1000)
        compare(again.options.focusPolicy, 1)
    }

    function test_a_setting_chosen_meanwhile_is_kept_and_click_is_never_taken_for_the_persons_own() {
        const login = kwinWindow("login", "Sign in", "firefox")
        const kwin = overlayOver([login], 1)
        kwin.options.focusPolicy = 2
        kwin.options.configChanged.emit()
        compare(kwin.options.focusPolicy, 0)
        kwin.typing = "login"
        kwin.close(kwin.quick, login)
        kwin.pass(50)
        const second = tesseraWindow("second", 580, true)
        kwin.open(second)
        kwin.pass(50)
        kwin.close(second, login)
        kwin.pass(150)
        const third = tesseraWindow("third", 580, true)
        kwin.open(third)
        kwin.pass(3000)
        kwin.typing = ""
        kwin.close(third, login)
        kwin.pass(1000)
        compare(kwin.options.focusPolicy, 2, "opened three times while typing ends")
    }

    function test_typing_gives_the_focus_back_to_its_window_until_the_person_leaves() {
        const login = kwinWindow("login", "Sign in", "firefox")
        const notes = kwinWindow("notes", "Notes", "org.example.Editor")
        const started = overlayOver([login, notes])
        started.typing = "login"
        started.close(started.quick, notes)
        compare(started.workspace.activeWindow, login, "another window next in line does not get the keys")

        const kwin = typingOver([login, notes])
        for (let round = 0; round < 10; ++round) {
            kwin.focus(null)
            compare(kwin.workspace.activeWindow, login, "nothing active gives the focus back, however often")
            const popup = kwinWindow("popup" + round, "News", "org.example.News")
            kwin.open(popup)
            compare(kwin.workspace.activeWindow, login, "a window that opens by itself does not get the keys")
            kwin.pass(700)
        }
        const request = kwinWindow("request", "Allow typing", "xdg-desktop-portal-kde", 777)
        kwin.open(request)
        compare(kwin.workspace.activeWindow, request, "the permission request keeps the focus")
        kwin.close(request, notes)
        compare(kwin.workspace.activeWindow, login, "and gives it back")
        verify(sentNames(kwin).indexOf("typingLeft") < 0)
        kwin.focus(notes)
        compare(kwin.workspace.activeWindow, notes, "a click or Alt+Tab is never fought")
        compare(kwin.sent.filter(call => call[0] === "typingLeft"), [["typingLeft", "window"]])
        compare(kwin.options.focusPolicy, 1)
    }

    function test_closing_the_window_another_desktop_and_its_own_dialog_end_the_typing() {
        const leaves = act => {
            const login = kwinWindow("login", "Sign in", "firefox")
            const kwin = typingOver([login, kwinWindow("notes", "Notes", "org.example.Editor")])
            act(kwin, login)
            return kwin.sent.filter(call => call[0] === "typingLeft").length
        }
        compare(leaves((kwin, login) => kwin.close(login)), 1)
        compare(leaves(kwin => {
            kwin.workspace.currentDesktop = "two"
            kwin.workspace.activeWindow = null
            kwin.handlers.desktop()
        }), 1)
        compare(leaves((kwin, login) => {
            const dialog = kwinWindow("dialog", "Leave the page?", "firefox")
            dialog.normalWindow = false
            dialog.dialog = true
            dialog.transientFor = login
            kwin.open(dialog)
        }), 1)
        compare(leaves(() => {}), 0)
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
        compare(targets.pop(), ["login", "Sign in", "firefox", "firefox", "window"], "also when the first report after a start was lost")
        compare(started.workspace.activeWindow, quick, "the overlay has the keyboard also where new windows wait for the pointer")
    }

    function test_kwin_script_follows_the_target_window_and_its_caption() {
        const first = kwinWindow("window-one", "GitHub — Mozilla Firefox", "firefox")
        const second = kwinWindow("window-two", "GitLab", "org.example.Browser")
        const kwin = runScript([first, second], 0)
        const targets = () => kwin.sent.filter(call => call[0] === "targetChanged").map(call => call.slice(1))

        compare(kwin.sent[0], ["focusPolicy", "0"])
        compare(targets(), [["window-one", "GitHub — Mozilla Firefox", "firefox", "firefox", "window"]])
        first.caption = "GitLab — Mozilla Firefox"
        first.captionChanged.emit()
        compare(targets().pop(), ["window-one", "GitLab — Mozilla Firefox", "firefox", "firefox", "window"])

        kwin.handlers.activated(second)
        compare(targets().pop(), ["window-two", "GitLab", "org.example.Browser", "org.example.Browser", "window"])
        compare(first.captionChanged.handlers.length, 0)
        const count = kwin.sent.length
        first.caption = "Ignored"
        first.captionChanged.emit()
        compare(kwin.sent.length, count)

        const quick = tesseraWindow("quick", 580, true)
        kwin.handlers.activated(quick)
        compare(targets().pop(), ["quick", "Tessera", "dev.panzer.tessera.Desktop", "dev.panzer.tessera.Desktop", "quick"], "Tessera is reported as active but never as the target")
        const dialog = kwinWindow("dialog", "Remote Desktop", "org.freedesktop.portal.helper")
        dialog.normalWindow = false
        kwin.handlers.activated(dialog)
        compare(targets().pop(), ["dialog", "Remote Desktop", "org.freedesktop.portal.helper", "org.freedesktop.portal.helper", "other"])
        const impostor = kwinWindow("impostor", "Remote Control Requested", "xdg-desktop-portal-kde")
        kwin.handlers.activated(impostor)
        compare(targets().pop()[0], "impostor", "a window named like a system dialog is still the active window")
        const login = kwinWindow("login", "Sign in", "firefox")
        login.normalWindow = false
        login.dialog = true
        login.transientFor = impostor
        kwin.handlers.activated(login)
        compare(targets().pop(), ["login", "Sign in", "firefox", "firefox", "window"], "a login dialog of the app is a target")
        const request = kwinWindow("request", "Allow typing", "xdg-desktop-portal-kde", 300)
        request.normalWindow = false
        request.dialog = true
        request.transientFor = impostor
        kwin.handlers.activated(request)
        compare(targets().pop()[4], "other", "a dialog of another program on top of the app is not")
        const ours = kwinWindow("ours", "Choose a file", "dev.panzer.tessera.Desktop", 4242)
        ours.normalWindow = false
        ours.dialog = true
        ours.transientFor = quick
        kwin.handlers.activated(ours)
        compare(targets().pop()[4], "own", "Tessera's own dialog is never a target")
        kwin.handlers.removed(second)
        kwin.handlers.activated(null)
        compare(targets().pop(), ["", "", "", "", "none"])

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

    function test_the_overlay_closes_only_when_the_person_goes_to_another_window() {
        const browser = kwinWindow("browser", "GitHub", "firefox")
        const terminal = kwinWindow("terminal", "sleep", "konsole")
        const kwin = overlayOver([browser, terminal])
        kwin.close(terminal)
        const player = kwinWindow("player", "Video", "mpv")
        kwin.open(player)
        compare(kwin.workspace.activeWindow, kwin.quick, "a window that opens by itself leaves the overlay where it is")
        kwin.pass(1000)
        compare(kwin.sent, [])
        kwin.focus(browser)
        compare(sentNames(kwin), ["quickDeactivated", "targetChanged"], "a click on the window closes it, also when that window was on top already")
        kwin.pass(40)
        kwin.close(kwin.quick)
        compare(kwin.workspace.activeWindow, browser)
    }

    function test_closing_the_overlay_returns_to_the_window_before_it() {
        const browser = kwinWindow("browser", "GitHub", "firefox")
        const notes = kwinWindow("notes", "Notes", "org.example.Editor")
        const escaped = overlayOver([browser, notes])
        escaped.close(escaped.quick, notes)
        compare(escaped.workspace.activeWindow, browser, "whatever the desktop picks next")
        const desktop = kwinWindow("desktop", "Desktop", "plasmashell")
        desktop.normalWindow = false
        desktop.desktopWindow = true
        const resting = runScript([browser, desktop], 1)
        resting.focus(desktop)
        compare(resting.sent.pop(), ["targetChanged", "desktop", "Desktop", "plasmashell", "plasmashell", "desktop"])
        resting.quick = tesseraWindow("quick", 580, true)
        resting.open(resting.quick)
        resting.close(resting.quick, null)
        compare(resting.workspace.activeWindow, browser, "a pointer that rested on the desktop does not count")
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
