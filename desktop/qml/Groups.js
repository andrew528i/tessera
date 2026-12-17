.pragma library

function buildGroups(entries, groupPaths, ungrouped) {
    const names = []
    const seen = {}
    for (const path of groupPaths || []) {
        const name = path.split("/").join(" / ")
        if (name && !seen[name]) {
            seen[name] = true
            names.push(name)
        }
    }
    for (const entry of entries || []) {
        if (entry.group && !seen[entry.group]) {
            seen[entry.group] = true
            names.push(entry.group)
        }
    }
    const counts = {}
    let general = 0
    for (const entry of entries || []) {
        if (!entry.group) {
            general += 1
        }
        for (const name of names) {
            if (entry.group === name || (entry.group && entry.group.startsWith(name + " / "))) {
                counts[name] = (counts[name] || 0) + 1
            }
        }
    }
    const chips = [{ "name": "", "label": "All  " + (entries || []).length }]
    if (names.length > 0 && general > 0) {
        chips.push({ "name": ungrouped, "label": "General  " + general })
    }
    return { "groups": names, "chips": chips.concat(names.map(name => ({ "name": name, "label": name + "  " + (counts[name] || 0) }))) }
}

function filterEntries(entries, query, rank, group, ungrouped, tag) {
    let candidates = entries
    if (group) {
        candidates = candidates.filter(entry => group === ungrouped ? !entry.group
            : (entry.group === group || (entry.group && entry.group.startsWith(group + " / "))))
    }
    if (tag) {
        candidates = candidates.filter(entry => entry.tags.split(",").indexOf(tag) >= 0)
    }
    if (query && query.trim().length > 0) {
        const order = rank(candidates, query)
        return order.filter(index => index >= 0 && index < candidates.length).map(index => candidates[index])
    }
    return candidates
}

function ago(seconds) {
    if (seconds < 60) {
        return "just now"
    }
    if (seconds < 3600) {
        return Math.floor(seconds / 60) + " min ago"
    }
    if (seconds < 86400) {
        return Math.floor(seconds / 3600) + " h ago"
    }
    return Math.floor(seconds / 86400) + " d ago"
}
