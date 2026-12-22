import QtQuick
import QtTest

TestCase {
    name: "KWinTarget"

    function readScript() {
        const request = new XMLHttpRequest()
        request.open("GET", Qt.resolvedUrl("../../data/kwin-target.js"), false)
        request.send()
        compare(request.status, 200, "kwin-target.js is readable")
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

    function kwinWindow(id, caption, resourceClass, pid) {
        return {
            normalWindow: true,
            pid: pid || 100,
            internalId: id,
            caption: caption,
            resourceClass: resourceClass,
            desktopFileName: resourceClass,
            captionChanged: fakeSignal()
        }
    }

    function test_kwin_script_follows_the_target_window_and_its_caption() {
        const sent = []
        let activationHandler = null
        let removalHandler = null
        let additionHandler = null
        const additionHandlers = []
        const first = kwinWindow("window-one", "GitHub — Mozilla Firefox", "firefox")
        const second = kwinWindow("window-two", "GitLab", "org.example.Browser")
        const overlay = kwinWindow("overlay", "Tessera", "dev.panzer.tessera.Desktop", 4242)
        overlay.desktopFileName = "dev.panzer.tessera.Desktop"
        const workspace = {
            activeWindow: first,
            windowActivated: { connect: handler => activationHandler = handler },
            windowRemoved: { connect: handler => removalHandler = handler },
            windowAdded: { connect: handler => additionHandlers.push(handler) },
            windowList: () => [first, second],
            clientArea: (area, window) => ({ x: 1920, y: 40, width: 2560, height: 1400 })
        }
        additionHandler = window => additionHandlers.forEach(handler => handler(window))
        const KWin = { PlacementArea: 0 }
        const callDBus = (...values) => sent.push(values.slice(-5))
        const run = new Function("workspace", "KWin", "callDBus", readScript().replace("__TESSERA_PID__", "4242"))
        run(workspace, KWin, callDBus)

        compare(sent, [["window-one", "GitHub — Mozilla Firefox", "firefox", "firefox", true]])
        first.caption = "GitLab — Mozilla Firefox"
        first.captionChanged.emit()
        compare(sent[sent.length - 1], ["window-one", "GitLab — Mozilla Firefox", "firefox", "firefox", true])

        activationHandler(second)
        compare(sent[sent.length - 1], ["window-two", "GitLab", "org.example.Browser", "org.example.Browser", true])
        compare(first.captionChanged.handlers.length, 0)
        const count = sent.length
        first.caption = "Ignored"
        first.captionChanged.emit()
        compare(sent.length, count)

        overlay.frameGeometry = { x: 2700, y: 600, width: 500, height: 120 }
        overlay.frameGeometryChanged = fakeSignal()
        additionHandler(overlay)
        compare([overlay.frameGeometry.x, overlay.frameGeometry.y], [2950, 500])
        overlay.frameGeometry = { x: 2950, y: 420, width: 500, height: 380 }
        overlay.frameGeometryChanged.emit()
        compare([overlay.frameGeometry.y, overlay.frameGeometry.height], [500, 380])
        overlay.move = true
        overlay.frameGeometry = { x: 100, y: 100, width: 500, height: 380 }
        overlay.frameGeometryChanged.emit()
        compare(overlay.frameGeometry.y, 100)

        const quick = kwinWindow("quick", "Tessera", "dev.panzer.tessera.Desktop")
        quick.desktopFileName = "dev.panzer.tessera.Desktop"
        quick.fullScreen = true
        quick.fullScreenChanged = fakeSignal()
        quick.frameGeometry = { x: 0, y: 0, width: 2560, height: 1400 }
        quick.frameGeometryChanged = fakeSignal()
        additionHandler(quick)
        compare([quick.frameGeometry.x, quick.frameGeometry.y], [0, 0])
        quick.frameGeometryChanged.emit()
        compare([quick.frameGeometry.x, quick.frameGeometry.y], [0, 0])
        quick.fullScreen = false
        quick.fullScreenChanged.emit()
        compare([quick.frameGeometry.x, quick.frameGeometry.y], [1920, 500])

        additionHandler(first)
        compare(first.frameGeometry, undefined)

        activationHandler(overlay)
        compare(sent[sent.length - 1], ["overlay", "Tessera", "dev.panzer.tessera.Desktop", "dev.panzer.tessera.Desktop", false], "our own window is reported, never as a target")
        const dialog = kwinWindow("dialog", "Remote Desktop", "org.freedesktop.portal.helper")
        dialog.normalWindow = false
        activationHandler(dialog)
        compare(sent[sent.length - 1], ["dialog", "Remote Desktop", "org.freedesktop.portal.helper", "org.freedesktop.portal.helper", false])
        const impostor = kwinWindow("impostor", "Remote Control Requested", "xdg-desktop-portal-kde")
        activationHandler(impostor)
        compare(sent[sent.length - 1][0], "impostor", "a window named like a system dialog is still the active window")
        removalHandler(second)
        activationHandler(null)
        compare(sent[sent.length - 1], ["", "", "", "", false])
    }

    function test_kwin_script_raises_a_permission_dialog_hidden_behind_tessera() {
        const additionHandlers = []
        const own = kwinWindow("main", "Tessera", "dev.panzer.tessera.Desktop", 4242)
        const browser = kwinWindow("browser", "GitHub", "firefox")
        const workspace = {
            activeWindow: own,
            windowActivated: { connect: handler => {} },
            windowRemoved: { connect: handler => {} },
            windowAdded: { connect: handler => additionHandlers.push(handler) },
            windowList: () => [],
            clientArea: (area, window) => ({ x: 0, y: 0, width: 1440, height: 900 })
        }
        const run = new Function("workspace", "KWin", "callDBus", readScript().replace("__TESSERA_PID__", "4242"))
        run(workspace, { PlacementArea: 0 }, () => {})
        const dialog = kwinWindow("dialog", "Global Shortcuts Requested", "xdg-desktop-portal-kde")
        additionHandlers.forEach(handler => handler(dialog))
        compare(workspace.activeWindow, dialog)
        workspace.activeWindow = browser
        const other = kwinWindow("other", "Remote Control Requested", "xdg-desktop-portal-kde")
        additionHandlers.forEach(handler => handler(other))
        compare(workspace.activeWindow, browser, "a dialog for another app is left alone")
    }
}
