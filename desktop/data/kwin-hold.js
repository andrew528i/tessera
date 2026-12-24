var TARGET = "__TARGET__"
var HOLD = __HOLD__
var TESSERA = "dev.panzer.tessera.Desktop"
var TAKEN_LIMIT = 3

var started = Date.now()
var desktop = workspace.currentDesktop
var earlier = workspace.windowList().map(id)
var topAtStart = top()
var taken = 0
var holding = true

function id(window) {
    return window.internalId.toString()
}

function target() {
    return workspace.windowList().find(function(window) { return id(window) === TARGET })
}

function quickShown() {
    return workspace.windowList().some(function(window) {
        return window.normalWindow && window.desktopFileName === TESSERA && window.minSize.width === window.maxSize.width
    })
}

function opened() {
    return workspace.windowList().some(function(window) {
        return earlier.indexOf(id(window)) < 0 && !window.minimized && (window.normalWindow || window.dialog)
    })
}

function top() {
    var order = workspace.stackingOrder
    for (var index = order.length - 1; index >= 0; --index) {
        if (order[index].normalWindow && !order[index].keepAbove) {
            return order[index]
        }
    }
    return null
}

function raised(window) {
    return window !== topAtStart && top() === window
}

function stop() {
    holding = false
    workspace.windowActivated.disconnect(settle)
    workspace.windowRemoved.disconnect(settle)
    workspace.currentDesktopChanged.disconnect(settle)
    workspace.stackingOrderChanged.disconnect(restacked)
}

function restacked() {
    var window = target()
    var raisedNow = top()
    if (!holding || !window || !raisedNow || raisedNow === window || raisedNow === topAtStart || earlier.indexOf(id(raisedNow)) < 0) {
        return
    }
    stop()
    workspace.activeWindow = raisedNow
}

function settle() {
    if (!holding) {
        return
    }
    var window = target()
    if (!window || window.minimized || workspace.currentDesktop !== desktop || Date.now() - started > HOLD) {
        stop()
        return
    }
    var active = workspace.activeWindow
    if (quickShown() || opened() || active === window) {
        return
    }
    if (active && (raised(active) || ++taken > TAKEN_LIMIT)) {
        stop()
        return
    }
    workspace.activeWindow = window
}

workspace.windowActivated.connect(settle)
workspace.windowRemoved.connect(settle)
workspace.currentDesktopChanged.connect(settle)
workspace.stackingOrderChanged.connect(restacked)
settle()
