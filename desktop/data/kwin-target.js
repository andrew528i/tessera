var TESSERA = "dev.panzer.tessera.Desktop"
var ABOVE_CENTER = 240
var MARGIN = 24
var CLICK_TO_FOCUS = 0

var target = null
var targetWindow = ""
var targetCaption = ""
var targetResourceClass = ""
var targetDesktopFileName = ""
var quick = null
var quickBelow = null

function report() {
    if (target) {
        targetCaption = (target.caption || "").toString()
    }
    if (targetWindow) {
        callDBus(TESSERA, "/Desktop", TESSERA, "targetChanged", targetWindow, targetCaption, targetResourceClass, targetDesktopFileName)
    }
}

function updateTarget(window) {
    if (window && window !== target && window.normalWindow && window.desktopFileName !== TESSERA) {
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

function focusFollowsMouse() {
    return options.focusPolicy !== CLICK_TO_FOCUS
}

function reportFocusPolicy() {
    callDBus(TESSERA, "/Desktop", TESSERA, "focusFollowsMouse", focusFollowsMouse())
}

function topWindow() {
    var order = workspace.stackingOrder
    for (var index = order.length - 1; index >= 0; --index) {
        if (order[index] !== quick && order[index].normalWindow) {
            return order[index]
        }
    }
    return null
}

function underPointer(window) {
    var pointer = workspace.cursorPos
    var frame = window.frameGeometry
    return pointer.x >= frame.x && pointer.x < frame.x + frame.width && pointer.y >= frame.y && pointer.y < frame.y + frame.height
}

function activated(window) {
    if (quick && window && window !== quick && focusFollowsMouse()) {
        if (topWindow() === quickBelow && underPointer(window)) {
            workspace.activeWindow = quick
            return
        }
        callDBus(TESSERA, "/Desktop", TESSERA, "quickDeactivated")
    }
    updateTarget(window)
}

function isQuick(window) {
    return window.normalWindow && window.desktopFileName === TESSERA && window.minSize.width === window.maxSize.width
}

function anchor(window) {
    if (window.move || window.resize) {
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
    if (window && isQuick(window)) {
        quick = window
        quickBelow = topWindow()
        window.skipTaskbar = true
        window.skipSwitcher = true
        window.skipPager = true
        window.keepAbove = true
        window.frameGeometryChanged.connect(function() { anchor(window) })
        anchor(window)
    }
}

workspace.windowActivated.connect(activated)
workspace.windowRemoved.connect(function(window) {
    if (window === target) {
        target = null
    }
    if (window === quick) {
        quick = null
        quickBelow = null
    }
})
workspace.windowAdded.connect(watch)
workspace.windowList().forEach(watch)
options.configChanged.connect(reportFocusPolicy)
reportFocusPolicy()
updateTarget(workspace.activeWindow)
