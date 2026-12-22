var OWN_PID = __TESSERA_PID__
var SERVICE = "dev.panzer.tessera.Desktop"
var active = null

function report() {
    if (!active) {
        callDBus(SERVICE, "/Desktop", SERVICE, "targetChanged", "", "", "", "", false)
        return
    }
    callDBus(SERVICE, "/Desktop", SERVICE, "targetChanged", active.internalId.toString(), (active.caption || "").toString(),
             (active.resourceClass || "").toString(), (active.desktopFileName || "").toString(), active.normalWindow && active.pid !== OWN_PID)
}

function activated(window) {
    if (active) {
        active.captionChanged.disconnect(report)
    }
    active = window
    if (active) {
        active.captionChanged.connect(report)
    }
    report()
}

function portalDialog(window) {
    var names = [(window.resourceClass || "").toString(), (window.desktopFileName || "").toString()]
    return names.some(function(name) { return name.indexOf("xdg-desktop-portal") === 0 || name.indexOf("org.freedesktop.impl.portal") === 0 })
}

workspace.windowActivated.connect(activated)
workspace.windowRemoved.connect(function(window) {
    if (window === active) {
        active = null
    }
})
workspace.windowAdded.connect(function(window) {
    if (window && portalDialog(window) && workspace.activeWindow && workspace.activeWindow.pid === OWN_PID) {
        workspace.activeWindow = window
    }
})
activated(workspace.activeWindow)

var TESSERA = "dev.panzer.tessera.Desktop"
var ABOVE_CENTER = 240
var MARGIN = 24

function anchor(window) {
    if (window.fullScreen || window.move || window.resize) {
        return
    }
    var area = workspace.clientArea(KWin.PlacementArea, window)
    var geometry = window.frameGeometry
    var x = Math.round(area.x + (area.width - geometry.width) / 2)
    var y = Math.round(Math.max(area.y + MARGIN, area.y + area.height / 2 - ABOVE_CENTER))
    if (geometry.x !== x || geometry.y !== y) {
        window.frameGeometry = { x: x, y: y, width: geometry.width, height: geometry.height }
    }
}

function watch(window) {
    if (window && window.desktopFileName === TESSERA) {
        window.frameGeometryChanged.connect(function() { anchor(window) })
        if (window.fullScreenChanged) {
            window.fullScreenChanged.connect(function() { anchor(window) })
        }
        anchor(window)
    }
}

workspace.windowAdded.connect(watch)
workspace.windowList().forEach(watch)
