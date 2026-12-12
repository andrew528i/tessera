function scoreText(text, token, weight, fuzzy) {
    const value = (text || "").toLowerCase()
    const index = value.indexOf(token)
    if (index >= 0) {
        let score = weight - Math.min(index, 40) * 0.1
        if (index === 0) {
            score += 30
        } else if (/^[\s\-_.:/\\]$/.test(value.charAt(index - 1))) {
            score += 16
        }
        return score
    }
    if (!fuzzy || token.length < 2) {
        return -1
    }

    let position = -1
    let first = -1
    let gaps = 0
    let consecutive = 0
    for (const character of token) {
        const next = value.indexOf(character, position + 1)
        if (next < 0) {
            return -1
        }
        if (first < 0) {
            first = next
        } else if (next === position + 1) {
            consecutive += 1
        } else {
            gaps += next - position - 1
        }
        position = next
    }
    if (gaps > token.length * 2) {
        return -1
    }
    return weight * 0.35 + consecutive * 3 - gaps * 1.5 - Math.min(first, 40) * 0.2
}

const tagWords = {
    "note": "note",
    "card": "card",
    "ssh": "ssh key",
    "wifi": "wi-fi wifi",
    "app": "app",
    "totp": "2fa totp",
    "passkey": "passkey",
    "files": "files attachments"
}

function tagText(tags) {
    return (tags || "").split(",").map(tag => tagWords[tag] || "").join(" ")
}

function withoutSchemes(text) {
    return (text || "").replace(/[a-z][a-z0-9+.-]*:\/\//gi, "")
}

function scoreEntry(entry, tokens) {
    if (tokens.length === 0) {
        return 0
    }
    let score = 0
    for (const token of tokens) {
        const best = Math.max(
            scoreText(entry.title, token, 100, true),
            scoreText(entry.username, token, 72, false),
            scoreText(withoutSchemes(entry.urls || entry.url), token, 58, false),
            scoreText(entry.group, token, 40, false),
            scoreText(tagText(entry.tags), token, 30, false)
        )
        if (best < 0) {
            return -1
        }
        score += best
    }
    if ((entry.title || "").toLowerCase() === tokens.join(" ")) {
        score += 80
    }
    return score
}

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

function rank(entries, query, target, byRecent) {
    const tokens = (query || "").toLowerCase().trim().split(/\s+/).filter(token => token.length > 0)
    const context = windowContext(target || {})
    return entries.map((entry, index) => {
        return {
            entry: entry,
            index: index,
            score: scoreEntry(entry, tokens),
            context: contextScore(entry, context)
        }
    }).filter(result => result.score >= 0).sort((left, right) => {
        if (left.score !== right.score) {
            return right.score - left.score
        }
        if (left.context !== right.context) {
            return right.context - left.context
        }
        if (byRecent && tokens.length === 0 && (left.entry.recent || 0) !== (right.entry.recent || 0)) {
            return (right.entry.recent || 0) - (left.entry.recent || 0)
        }
        const titleOrder = (left.entry.title || "").localeCompare(right.entry.title || "")
        return titleOrder !== 0 ? titleOrder : left.index - right.index
    }).map(result => result.entry)
}
