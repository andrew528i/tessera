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

    function kwinWindow(id, caption, resourceClass) {
        return {
            normalWindow: true,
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
        const first = kwinWindow("window-one", "GitHub — Mozilla Firefox", "firefox")
        const second = kwinWindow("window-two", "GitLab", "org.example.Browser")
        const overlay = kwinWindow("overlay", "Tessera", "dev.panzer.tessera.Desktop")
        overlay.desktopFileName = "dev.panzer.tessera.Desktop"
        const workspace = {
            activeWindow: first,
            windowActivated: { connect: handler => activationHandler = handler },
            windowRemoved: { connect: handler => removalHandler = handler },
            windowAdded: { connect: handler => additionHandler = handler },
            windowList: () => [first, second],
            clientArea: (area, window) => ({ x: 1920, y: 40, width: 2560, height: 1400 })
        }
        const KWin = { PlacementArea: 0 }
        const callDBus = (...values) => sent.push(values.slice(-4))
        const run = new Function("workspace", "KWin", "callDBus", readScript())
        run(workspace, KWin, callDBus)

        compare(sent, [["window-one", "GitHub — Mozilla Firefox", "firefox", "firefox"]])
        first.caption = "GitLab — Mozilla Firefox"
        first.captionChanged.emit()
        compare(sent[sent.length - 1], ["window-one", "GitLab — Mozilla Firefox", "firefox", "firefox"])

        activationHandler(second)
        compare(sent[sent.length - 1], ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"])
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
        compare(sent[sent.length - 1], ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"])
        removalHandler(second)
        activationHandler(null)
        compare(sent[sent.length - 1], ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"])
    }
}
