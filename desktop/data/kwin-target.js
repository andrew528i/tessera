var target = null
var targetWindow = ""
var targetCaption = ""
var targetResourceClass = ""
var targetDesktopFileName = ""

function report() {
    if (target) {
        targetCaption = (target.caption || "").toString()
    }
    if (targetWindow) {
        callDBus("dev.panzer.tessera.Desktop", "/Desktop", "dev.panzer.tessera.Desktop",
                 "targetChanged", targetWindow, targetCaption, targetResourceClass, targetDesktopFileName)
    }
}

function updateTarget(window) {
    if (window && window !== target && window.normalWindow && window.desktopFileName !== "dev.panzer.tessera.Desktop") {
        if (target) {
            target.captionChanged.disconnect(report)
        }
        target = window
        targetWindow = window.internalId.toString()
        targetResourceClass = (window.resourceClass || "").toString()
        targetDesktopFileName = (window.desktopFileName || "").toString()
        target.captionChanged.connect(report)
    }
    report()
}

workspace.windowActivated.connect(updateTarget)
workspace.windowRemoved.connect(function(window) {
    if (window === target) {
        target = null
    }
})
updateTarget(workspace.activeWindow)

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
