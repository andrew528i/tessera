.pragma library

const MAC = Qt.platform.os === "osx"
const WINDOWS = Qt.platform.os === "windows"
const HINT_MARKS = { "Ctrl": "⌘", "Strg": "⌘", "Control": "⌘", "Alt": "⌥", "Shift": "⇧", "Umschalt": "⇧", "Maj": "⇧", "Mayús": "⇧", "Maiusc": "⇧" }
const GLOBAL_MARKS = { "Super": "⌘", "Ctrl": "⌃", "Alt": "⌥", "Shift": "⇧" }
const KEY_MARKS = { "Enter": "↩", "Return": "↩", "Escape": "⎋", "Backspace": "⌫", "Delete": "⌦", "Tab": "⇥", "Up": "↑", "Down": "↓", "Left": "←", "Right": "→", "PageUp": "⇞", "PageDown": "⇟", "Home": "↖", "End": "↘" }
const ORDER = ["⌃", "⌥", "⇧", "⌘"]

function marked(modifiers, key, marks) {
    const shown = modifiers.split("+").filter(name => name.length > 0).map(name => marks[name]).sort((left, right) => ORDER.indexOf(left) - ORDER.indexOf(right))
    return shown.join("") + (KEY_MARKS[key] || key)
}

function hint(text, mac) {
    if (!(mac === undefined ? MAC : mac)) {
        return text
    }
    return text.replace(/((?:(?:Ctrl|Strg|Control|Alt|Shift|Umschalt|Maj|Mayús|Maiusc)\+)+)(Enter|Return|[^\s)+])/g, (all, modifiers, key) => marked(modifiers, key, HINT_MARKS))
}

function combination(text, mac) {
    if (!(mac === undefined ? MAC : mac)) {
        return WINDOWS ? text.replace("Super+", "Win+") : text
    }
    const parts = text.split("+")
    const key = parts.pop()
    return parts.every(name => GLOBAL_MARKS[name]) ? marked(parts.join("+"), key, GLOBAL_MARKS) : text
}

function recorded(meta, control, alt, shift, mac) {
    const swapped = mac === undefined ? MAC : mac
    const names = [[swapped ? control : meta, "Super+"], [swapped ? meta : control, "Ctrl+"], [alt, "Alt+"], [shift, "Shift+"]]
    return names.filter(entry => entry[0]).map(entry => entry[1]).join("")
}
