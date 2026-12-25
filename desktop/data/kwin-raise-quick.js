var TESSERA = "dev.panzer.tessera.Desktop"

workspace.windowList().forEach(function(window) {
    if (window.normalWindow && window.desktopFileName === TESSERA && window.minSize.width === window.maxSize.width && window.minSize.height !== window.maxSize.height) {
        workspace.activeWindow = window
    }
})
