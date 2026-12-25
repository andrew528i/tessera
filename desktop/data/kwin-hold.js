var TARGET = "__TARGET__"
var HOLD = __HOLD__
var TESSERA = "dev.panzer.tessera.Desktop"
var TAKEN_LIMIT = 3
var CLICK_TO_FOCUS = 0

var started = Date.now()
var desktop = workspace.currentDesktop
var earlier = workspace.windowList().map(id)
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
        return window.normalWindow && window.desktopFileName === TESSERA && window.minSize.width === window.maxSize.width && window.minSize.height !== window.maxSize.height
    })
}

function opened() {
    return workspace.windowList().some(function(window) {
        return earlier.indexOf(id(window)) < 0 && !window.minimized && (window.normalWindow || window.dialog)
    })
}

function stop() {
    holding = false
    workspace.windowActivated.disconnect(settle)
    workspace.windowRemoved.disconnect(settle)
    workspace.currentDesktopChanged.disconnect(settle)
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
    if (active && (options.focusPolicy === CLICK_TO_FOCUS || ++taken > TAKEN_LIMIT)) {
        stop()
        return
    }
    workspace.activeWindow = window
}

workspace.windowActivated.connect(settle)
workspace.windowRemoved.connect(settle)
workspace.currentDesktopChanged.connect(settle)
settle()
