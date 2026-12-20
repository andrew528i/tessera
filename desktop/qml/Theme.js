.pragma library

var instance = null
var component = null

function state() {
    if (!instance) {
        if (!component) {
            component = Qt.createComponent(Qt.resolvedUrl("ThemeState.qml"))
        }
        instance = component.createObject(null)
    }
    return instance
}
