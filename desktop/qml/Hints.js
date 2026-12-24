.pragma library

var hiddenAt = 0

function delay() {
    return Date.now() - hiddenAt < 500 ? 0 : 650
}

function hidden() {
    hiddenAt = Date.now()
}
