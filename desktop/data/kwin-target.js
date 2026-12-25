var OWN_PID = __TESSERA_PID__
var TESSERA = "dev.panzer.tessera.Desktop"
var PORTAL = "org.freedesktop.impl.portal.desktop.kde"
var ABOVE_CENTER = 240
var MARGIN = 24
var CLICK_TO_FOCUS = 0
var DIALOG_WAIT = 10000

var active = null
var quick = null
var quickBelow = null
var dialog = null
var dialogAdded = 0
var overQuick = []

function send(...call) {
    callDBus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", TESSERA, function(running) {
        if (running) {
            callDBus(TESSERA, "/Desktop", TESSERA, ...call)
        }
    })
}

function report() {
    if (!active) {
        send("targetChanged", "", "", "", "", false)
        return
    }
    send("targetChanged", active.internalId.toString(), (active.caption || "").toString(), (active.resourceClass || "").toString(), (active.desktopFileName || "").toString(), external(active))
}

function external(window) {
    if (window.pid === OWN_PID) {
        return false
    }
    if (window.normalWindow) {
        return true
    }
    var parent = window.dialog ? window.transientFor : null
    return !!parent && parent.normalWindow && parent.pid !== OWN_PID && parent.pid === window.pid
}

function track(window) {
    if (active) {
        active.captionChanged.disconnect(report)
    }
    active = window
    if (active) {
        active.captionChanged.connect(report)
    }
    report()
}

function focusFollowsMouse() {
    return options.focusPolicy !== CLICK_TO_FOCUS
}

function reportFocusPolicy() {
    send("focusFollowsMouse", focusFollowsMouse())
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
    if (quick && window && window !== quick && overQuick.indexOf(window) < 0 && focusFollowsMouse()) {
        if (topWindow() === quickBelow && underPointer(window)) {
            workspace.activeWindow = quick
            return
        }
        send("quickDeactivated")
    }
    if (window && window === dialog) {
        dialog = null
    } else if (window && window.pid === OWN_PID && raiseDialog()) {
        return
    }
    track(window)
}

function isQuick(window) {
    return window.normalWindow && window.desktopFileName === TESSERA && window.minSize.width === window.maxSize.width && window.minSize.height !== window.maxSize.height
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

function inside(wanted, size, start, room) {
    return Math.round(Math.max(start, Math.min(wanted, start + room - size)))
}

function keepCentred(window, before) {
    var geometry = window.frameGeometry
    if (window.tile || !before || (before.width === geometry.width && before.height === geometry.height)) {
        return
    }
    var area = workspace.clientArea(KWin.PlacementArea, window)
    var x = before.x + (before.width - geometry.width) / 2
    var y = before.y + (before.height - geometry.height) / 2
    var kept = before.x === geometry.x && before.y === geometry.y
    var centred = Math.abs(geometry.x - x) <= 1 && (Math.abs(geometry.y - y) <= 1 || geometry.y === area.y)
    if (!kept && !centred) {
        return
    }
    x = inside(x, geometry.width, area.x, area.width)
    y = inside(y, geometry.height, area.y, area.height)
    if (geometry.x !== x || geometry.y !== y) {
        window.frameGeometry = { x: x, y: y, width: geometry.width, height: geometry.height }
    }
}

function watch(window) {
    if (window && window.normalWindow && window.desktopFileName === TESSERA && !isQuick(window)) {
        window.frameGeometryChanged.connect(function(before) { keepCentred(window, before) })
    }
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

function ownWindowActive() {
    return workspace.activeWindow && workspace.activeWindow.pid === OWN_PID
}

function raiseDialog() {
    if (!dialog || !ownWindowActive() || Date.now() - dialogAdded >= DIALOG_WAIT) {
        return false
    }
    workspace.activeWindow = dialog
    return true
}

function showOverQuick(window) {
    overQuick.push(window)
    quick.keepAbove = false
    workspace.activeWindow = window
}

function closedOverQuick(window) {
    overQuick = overQuick.filter(known => known !== window)
    if (quick && overQuick.length === 0) {
        quick.keepAbove = true
        workspace.activeWindow = quick
    }
}

function added(window) {
    if (window) {
        callDBus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID", PORTAL, function(pid) {
            if (window.pid !== pid) {
                return
            }
            dialog = window
            dialogAdded = Date.now()
            if (quick) {
                showOverQuick(window)
                return
            }
            raiseDialog()
        })
    }
    watch(window)
    if (window === quick && workspace.activeWindow && workspace.activeWindow !== window) {
        track(workspace.activeWindow)
    }
}

workspace.windowActivated.connect(activated)
workspace.windowRemoved.connect(function(window) {
    if (window === active) {
        active = null
    }
    if (window === dialog) {
        dialog = null
    }
    if (overQuick.indexOf(window) >= 0) {
        closedOverQuick(window)
    }
    if (window === quick) {
        quick = null
        quickBelow = null
        overQuick = []
    }
})
workspace.windowAdded.connect(added)
workspace.windowList().forEach(watch)
options.configChanged.connect(reportFocusPolicy)
reportFocusPolicy()
track(workspace.activeWindow)
