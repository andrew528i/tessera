.pragma library

const open = new Set()
var hiddenAt = 0

function delay() {
    return open.size > 0 || Date.now() - hiddenAt < 500 ? 0 : 650
}

function shown(hint) {
    open.add(hint)
}

function hidden(hint) {
    if (open.delete(hint)) {
        hiddenAt = Date.now()
    }
}
