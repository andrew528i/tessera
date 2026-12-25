var OWN_PID = __TESSERA_PID__
var TESSERA = "dev.panzer.tessera.Desktop"
var PORTAL = "org.freedesktop.impl.portal.desktop.kde"
var ABOVE_CENTER = 240
var MARGIN = 24
var CLICK_TO_FOCUS = 0
var DIALOG_WAIT = 10000
var NEWBORN = 500
var ASK_AGAIN = 100
var ANSWER_WAIT = 2000
var SETTLE = 300
var CLOSING = 10
var BEAT = 1000

var active = null
var quick = null
var before = null
var dialog = null
var dialogAdded = 0
var overQuick = []
var portal = 0
var known = {}
var hold = null
var asked = 0
var answered = 0
var left = null
var calm = false
var policy = options.focusPolicy
var underMouse = options.nextFocusPrefersMouse

function send(...call) {
    callDBus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", TESSERA, function(running) {
        if (running) {
            callDBus(TESSERA, "/Desktop", TESSERA, ...call)
        }
    })
}

function later(wait, action) {
    var timer = new QTimer()
    timer.singleShot = true
    timer.interval = wait
    timer.timeout.connect(action)
    timer.start()
}

function beat() {
    if (calm && quick) {
        send("pointerCalmed", true)
        later(BEAT, beat)
    }
}

function calmPointer() {
    if (!calm) {
        calm = true
        policy = options.focusPolicy
        underMouse = options.nextFocusPrefersMouse
        send("pointerCalmed", true)
        later(BEAT, beat)
    }
    options.focusPolicy = CLICK_TO_FOCUS
    options.nextFocusPrefersMouse = false
}

function freePointer() {
    if (calm && !quick) {
        calm = false
        options.focusPolicy = policy
        options.nextFocusPrefersMouse = underMouse
        send("pointerCalmed", false)
    }
}

function configured() {
    if (calm) {
        policy = options.focusPolicy
        underMouse = options.nextFocusPrefersMouse
        calmPointer()
    }
    reportFocusPolicy()
}

function id(window) {
    return window.internalId.toString()
}

function meet(window) {
    known[id(window)] = Date.now()
}

function newborn(window) {
    return !known[id(window)] || Date.now() - known[id(window)] < NEWBORN
}

function present(window) {
    return !!window && !window.minimized && workspace.windowList().indexOf(window) >= 0
}

function kind(window) {
    if (!window) {
        return "none"
    }
    if (isQuick(window)) {
        return "quick"
    }
    if (window.pid === OWN_PID) {
        return "own"
    }
    if (window.pid === portal) {
        return "permission"
    }
    if (external(window)) {
        return "window"
    }
    return window.desktopWindow ? "desktop" : window.dock ? "panel" : "other"
}

function report() {
    if (!active) {
        send("targetChanged", "", "", "", "", "none")
        return
    }
    send("targetChanged", active.internalId.toString(), (active.caption || "").toString(), (active.resourceClass || "").toString(), (active.desktopFileName || "").toString(), kind(active))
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
    if (active && !isQuick(active) && ["own", "window"].indexOf(kind(active)) >= 0) {
        before = active
    }
    if (active) {
        active.captionChanged.connect(report)
    }
    report()
}

function reportFocusPolicy() {
    send("focusPolicy", (calm ? policy : options.focusPolicy).toString())
}

function leave(window) {
    hold.left = true
    callDBus(TESSERA, "/Desktop", TESSERA, "typingLeft", kind(window))
    freePointer()
}

function askTyping() {
    asked = Date.now()
    callDBus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", TESSERA, function(running) {
        if (running) {
            callDBus(TESSERA, "/Desktop", TESSERA, "typingInto", typingInto)
        } else {
            typingInto("")
        }
    })
    later(ASK_AGAIN, waitForAnswer)
}

function waitForAnswer() {
    if (answered >= asked && hold) {
        askTyping()
    } else if (answered < asked && Date.now() - asked < ANSWER_WAIT) {
        later(ASK_AGAIN, waitForAnswer)
    } else {
        hold = null
        later(SETTLE, freePointer)
    }
}

function typingInto(target) {
    answered = Date.now()
    if (!target) {
        hold = null
        return
    }
    if (hold && hold.target === target) {
        return
    }
    var window = workspace.windowList().find(function(candidate) { return id(candidate) === target })
    hold = { target: target, window: window, desktop: workspace.currentDesktop, asking: null, left: false }
    if (!present(window)) {
        leave(null)
    } else if (workspace.activeWindow !== window) {
        workspace.activeWindow = window
    }
}

function keptByQuick(window) {
    if (!window || window.pid === OWN_PID || overQuick.indexOf(window) >= 0) {
        return false
    }
    if (window.pid !== portal && newborn(window)) {
        workspace.activeWindow = quick
        return true
    }
    left = { from: before, at: Date.now() }
    before = null
    send("quickDeactivated")
    return false
}

function keptByTyping(window) {
    if (window === hold.window || hold.asking || window && !window.normalWindow && !window.dialog && window.transientFor === hold.window) {
        return window !== hold.window
    }
    if (window && window.pid === portal) {
        hold.asking = window
        return true
    }
    if (workspace.currentDesktop === hold.desktop && present(hold.window) && (!window || newborn(window) && window.transientFor !== hold.window)) {
        workspace.activeWindow = hold.window
        return true
    }
    leave(window)
    return false
}

function activated(window) {
    if (quick && window !== quick && keptByQuick(window)) {
        return
    }
    if (!quick && hold && !hold.left && keptByTyping(window)) {
        return
    }
    if (window && window === dialog) {
        dialog = null
    } else if (window && window.pid === OWN_PID && raiseDialog()) {
        return
    }
    track(window)
}

function quickClosed() {
    quick = null
    overQuick = []
    if (left && Date.now() - left.at < CLOSING) {
        before = left.from
    }
    left = null
    if (present(before) && workspace.activeWindow !== before) {
        workspace.activeWindow = before
    }
    askTyping()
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
        hold = null
        calmPointer()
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
        meet(window)
        callDBus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID", PORTAL, function(pid) {
            portal = pid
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
    if (window === quick && workspace.activeWindow !== window) {
        if (workspace.activeWindow) {
            track(workspace.activeWindow)
        }
        workspace.activeWindow = window
    }
}

function removed(window) {
    delete known[id(window)]
    if (window === active) {
        active = null
    }
    if (window === before) {
        before = null
    }
    if (window === dialog) {
        dialog = null
    }
    if (overQuick.indexOf(window) >= 0) {
        closedOverQuick(window)
    }
    if (window === quick) {
        quickClosed()
    }
    if (hold && !hold.left && window === hold.window) {
        leave(null)
    } else if (hold && window === hold.asking) {
        hold.asking = null
        workspace.activeWindow = hold.window
    }
}

function desktopChanged() {
    if (hold && !hold.left) {
        leave(workspace.activeWindow)
    }
}

workspace.windowActivated.connect(activated)
workspace.windowRemoved.connect(removed)
workspace.windowAdded.connect(added)
workspace.currentDesktopChanged.connect(desktopChanged)
workspace.windowList().forEach(function(window) { known[id(window)] = 1 })
workspace.windowList().forEach(watch)
options.configChanged.connect(configured)
reportFocusPolicy()
track(workspace.activeWindow)
