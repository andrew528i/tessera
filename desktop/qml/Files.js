.pragma library

const WINDOWS_PATH = /^([A-Za-z]:|\\\\)/

function localPath(url) {
    const text = String(url)
    if (!text.startsWith("file://")) {
        return text
    }
    const path = decodeURIComponent(text.slice(7))
    if (/^\/[A-Za-z]:/.test(path)) {
        return path.slice(1)
    }
    return path.startsWith("/") ? path : "//" + path
}

function separator(path) {
    return WINDOWS_PATH.test(path) || path.startsWith("//") ? Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) : path.lastIndexOf("/")
}

function name(path) {
    return path.slice(separator(path) + 1)
}

function folder(path) {
    const index = separator(path)
    return index > 0 ? path.slice(0, index) : "/"
}
