.pragma library

function key(version) {
    let value = version
    if (typeof value === "string") {
        try {
            value = JSON.parse(value)
        } catch (error) {
            return value
        }
    }
    if (!value || typeof value !== "object") {
        return String(value || "")
    }
    return JSON.stringify(Object.keys(value).sort().map(name => [name, value[name]]))
}
