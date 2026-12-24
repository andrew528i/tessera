var TESSERA = "dev.panzer.tessera.Desktop"

workspace.windowList().forEach(function(window) {
    if (window.normalWindow && window.desktopFileName === TESSERA && window.minSize.width === window.maxSize.width) {
        workspace.activeWindow = window
    }
})
