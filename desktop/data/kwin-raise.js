var TESSERA = "dev.panzer.tessera.Desktop"

workspace.windowList().forEach(function(window) {
    if (window.normalWindow && window.desktopFileName === TESSERA && window.minSize.height === window.maxSize.height) {
        window.minimized = false
        workspace.activeWindow = window
    }
})
