var JUST_CHANGED = 3

function words(text) {
    let result = ""
    let word = false
    for (const character of (text || "").toLowerCase()) {
        if (character.toLowerCase() !== character.toUpperCase() || (character >= "0" && character <= "9")) {
            result += word ? character : " " + character
            word = true
        } else {
            word = false
        }
    }
    return result + " "
}

function containsWords(haystack, text) {
    const needle = words(text)
    return needle.trim().length >= 3 && haystack.includes(needle)
}

function domainName(url) {
    const value = (url || "").trim().toLowerCase()
    const scheme = /^([a-z][a-z0-9+.-]*):\/\//.exec(value)
    if (scheme && scheme[1] !== "http" && scheme[1] !== "https") {
        return ""
    }
    const host = value.slice(scheme ? scheme[0].length : 0).split(/[/?#]/)[0].split("@").pop().split(":")[0].replace(/\.$/, "")
    const labels = host.split(".")
    if (labels.length < 2 || !/^[a-z0-9.-]+$/.test(host) || labels.every(label => /^[0-9]+$/.test(label))) {
        return ""
    }
    const secondLevel = labels.length > 2 && labels[labels.length - 1].length === 2 && labels[labels.length - 2].length <= 3
    return labels[labels.length - (secondLevel ? 3 : 2)]
}

function windowContext(target) {
    const application = words([target.resourceClass, target.desktopFileName].join(" "))
    const parts = (target.caption || "").split(/ [—–-] /)
    if (parts.length > 1 && words(parts[parts.length - 1]).trim().split(" ").some(word => application.includes(" " + word + " "))) {
        parts.pop()
    }
    return { caption: words(parts.join(" ")), application: application }
}

function contextScore(entry, context) {
    let score = 0
    if ((entry.urls || entry.url || "").split("\n").some(url => containsWords(context.caption, domainName(url)))) {
        score += 4
    }
    if (containsWords(context.caption, entry.title)) {
        score += 2
    } else if (containsWords(context.application, entry.title)) {
        score += 1
    }
    return score
}
