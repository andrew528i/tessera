.pragma library

const TOLERANCE = 2
const FRAMES = { "PageHeader": "all", "EmptyState": "all", "settingsTitle": "all" }

function typeName(object) {
    return String(object).replace(/_QMLTYPE.*|_QML_.*|\(.*/, "")
}

function kind(item) {
    if (item.text !== undefined && item.contentWidth !== undefined && item.horizontalAlignment !== undefined) {
        return "text"
    }
    if (item.source !== undefined && item.paintedWidth !== undefined) {
        return "image"
    }
    if (item.radius !== undefined && item.border !== undefined && item.color !== undefined) {
        return "box"
    }
    return ""
}

function same(first, second) {
    return Math.abs(first.r - second.r) + Math.abs(first.g - second.g) + Math.abs(first.b - second.b) < 0.01
}

function highlight(item) {
    const isRow = shown => !!shown && (shown.objectName || "").indexOf("entryRow:") === 0
    return isRow(item) || (kind(item) === "box" && isRow(item.parent) && item.width >= item.parent.width)
}

function drawn(item, paper) {
    if (highlight(item)) {
        return null
    }
    switch (kind(item)) {
    case "text": {
        if (item.text.length === 0 || item.color.a === 0 || item.contentWidth <= 0) {
            return null
        }
        const width = Math.min(item.contentWidth, item.width)
        const height = Math.min(item.contentHeight, item.height)
        const right = item.effectiveHorizontalAlignment
        const x = right === 2 ? item.width - width : right === 4 ? (item.width - width) / 2 : 0
        const y = item.verticalAlignment === 64 ? item.height - height : item.verticalAlignment === 128 ? (item.height - height) / 2 : 0
        return { "x": x, "y": y, "width": width, "height": height }
    }
    case "image":
        return item.paintedWidth > 0 && String(item.source).length > 0 ? { "x": (item.width - item.paintedWidth) / 2, "y": (item.height - item.paintedHeight) / 2, "width": item.paintedWidth, "height": item.paintedHeight } : null
    case "box": {
        const filled = item.color.a > 0 && !(item.color.a === 1 && same(item.color, paper))
        const pen = item.border
        const unset = pen.width === 1 && pen.color.a === 1 && pen.color.r + pen.color.g + pen.color.b === 0
        const outlined = !unset && pen.width > 0 && pen.color.a > 0
        return filled || outlined ? { "x": 0, "y": 0, "width": item.width, "height": item.height } : null
    }
    }
    return null
}

function unbuilt(view, child) {
    return view !== null && (child === view.highlightItem || child.index !== undefined && view.itemAtIndex(child.index) !== child)
}

function listOf(item) {
    const view = item.parent
    return view && view.itemAtIndex !== undefined && view.contentItem === item ? view : null
}

function places(root) {
    const found = []
    const step = item => {
        if (!item.visible) {
            return
        }
        found.push(item.x, item.y, item.width, item.height, item.opacity, item.contentX, item.contentY)
        const view = listOf(item)
        for (let index = 0; index < item.children.length; ++index) {
            if (!unbuilt(view, item.children[index])) {
                step(item.children[index])
            }
        }
    }
    step(root)
    return found.join()
}

function walk(root, origin, paper, skip, visit) {
    const step = (item, clip, scrolled) => {
        if (!item.visible || item.opacity === 0 || item.width === undefined || (skip && skip(item))) {
            return
        }
        const at = item.mapToItem(origin, 0, 0)
        const frame = FRAMES[typeName(item)] || FRAMES[item.objectName]
        if (frame && item !== root) {
            visit(item, { "left": frame === "all" ? at.x : NaN, "top": Math.max(at.y, clip.top), "right": frame === "all" ? at.x + item.width : NaN, "bottom": Math.min(at.y + item.height, clip.bottom) }, null, scrolled)
        }
        const shape = item === root ? null : drawn(item, paper)
        if (shape && shape.width > 0 && shape.height > 0) {
            const box = { "left": at.x + shape.x, "top": at.y + shape.y, "right": at.x + shape.x + shape.width, "bottom": at.y + shape.y + shape.height }
            const seen = { "left": Math.max(box.left, clip.left), "top": Math.max(box.top, clip.top), "right": Math.min(box.right, clip.right), "bottom": Math.min(box.bottom, clip.bottom) }
            if (seen.right > seen.left && seen.bottom > seen.top) {
                visit(item, seen, box, scrolled)
            }
        }
        let inside = clip
        if (item.clip) {
            inside = { "left": Math.max(clip.left, at.x), "top": Math.max(clip.top, at.y), "right": Math.min(clip.right, at.x + item.width), "bottom": Math.min(clip.bottom, at.y + item.height) }
        }
        const flick = item.flickableDirection !== undefined
        const view = listOf(item)
        for (let index = 0; index < item.children.length; ++index) {
            if (!unbuilt(view, item.children[index])) {
                step(item.children[index], inside, scrolled || flick)
            }
        }
    }
    const at = root.mapToItem(origin, 0, 0)
    const far = 1e6
    step(root, { "left": -far, "top": -far, "right": far, "bottom": far }, false)
}

function label(item) {
    let named = item
    while (named && !named.objectName) {
        named = named.parent
    }
    return (item.text ? "“" + String(item.text).slice(0, 40) + "” " : "") + (named ? named.objectName : typeName(item))
}

function distances(root, frame, origin, paper, skip) {
    const found = {}
    const keep = (side, value, item) => {
        if (!isNaN(value) && (found[side] === undefined || value < found[side].value)) {
            found[side] = { "value": value, "item": item }
        }
    }
    walk(root, origin, paper, skip, (item, seen) => {
        keep("left", seen.left - frame.x, item)
        keep("top", seen.top - frame.y, item)
        keep("right", frame.x + frame.width - seen.right, item)
        keep("bottom", frame.y + frame.height - seen.bottom, item)
    })
    return found
}

function flickables(root, visit, skip) {
    const step = item => {
        if (!item.visible || item.opacity === 0 || (skip && skip(item))) {
            return
        }
        if (item.flickableDirection !== undefined) {
            visit(item)
        }
        for (let index = 0; index < item.children.length; ++index) {
            step(item.children[index])
        }
    }
    step(root)
}

function icon(row) {
    for (let index = 0; index < row.children.length; ++index) {
        if (typeName(row.children[index]) === "Icon") {
            return row.children[index]
        }
    }
    return null
}

function cards(root, visit, skip) {
    const isCard = item => kind(item) === "box" && item.color.a > 0 && item.border.width === 1 && item.radius > 0 && item.height > 40 && item.width > 300
    const step = item => {
        if (!item.visible || item.opacity === 0 || (skip && skip(item))) {
            return
        }
        const shown = []
        const view = listOf(item)
        for (let index = 0; index < item.children.length; ++index) {
            const child = item.children[index]
            if (unbuilt(view, child)) {
                continue
            }
            if (child.visible && child.width > 0 && child.height > 0) {
                shown.push(child)
            }
            step(child)
        }
        shown.sort((first, second) => first.y - second.y)
        for (let index = 1; index < shown.length; ++index) {
            const gap = shown[index].y - shown[index - 1].y - shown[index - 1].height
            if (isCard(shown[index - 1]) && isCard(shown[index]) && gap >= 0) {
                visit(shown[index - 1], shown[index], gap)
            }
        }
    }
    step(root)
}

function types(root, seen) {
    const step = item => {
        if (!item.visible || item.opacity === 0) {
            return
        }
        seen[typeName(item)] = true
        for (let index = 0; index < item.children.length; ++index) {
            step(item.children[index])
        }
    }
    step(root)
}

function popups(owner) {
    return every(owner).filter(popup => popup.opened)
}

function dialogs(owner, type) {
    return every(owner).filter(popup => typeName(popup) === type)
}

function every(owner) {
    const found = []
    const visited = {}
    const step = object => {
        const key = String(object)
        if (!object || visited[key]) {
            return
        }
        visited[key] = true
        if (object.opened !== undefined && object.contentItem !== undefined && object.modal !== undefined) {
            found.push(object)
            if (object.contentItem) {
                step(object.contentItem)
            }
        }
        for (const list of [object.data, object.children, object.contentData, [object.item, object.popup]]) {
            for (let index = 0; list && index < list.length; ++index) {
                step(list[index])
            }
        }
    }
    step(owner)
    return found
}
