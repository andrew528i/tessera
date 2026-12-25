import QtQuick
import QtTest

OverlayTestCase {
    name: "RandomQuickWindow"

    readonly property int chains: 12
    readonly property int steps: 14
    readonly property int firstSeed: 20261225
    readonly property var names: ["Mail", "Bank", "Shop", "Forum", "Travel", "Music"]
    property int state: 0
    property int made: 0
    property var told: []
    property real touchedAt: 0

    function roll(count) {
        state = (Math.imul(state, 1103515245) + 12345) & 0x7fffffff
        return (state >> 8) % count
    }

    function step(words) {
        told.push(words)
    }

    function explain(words) {
        return words + "\n  " + told.map((line, index) => (index + 1) + ". " + line).join("\n  ")
    }

    function give(list) {
        entries = list
        root.setEntries(list, [])
        settle()
        touchedAt = Date.now()
    }

    function fresh(minutes) {
        made += 1
        return {
            "title": names[roll(names.length)] + " " + made, "url": "", "username": "person" + made, "group": "", "path": "/" + made, "kind": "login",
            "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "modified": Date.now() - minutes * 60000
        }
    }

    function openWindow() {
        open("")
        root.setEntries(entries, [])
        settle()
    }

    function highlighted() {
        const entry = root.currentEntry()
        return entry ? entry.path : ""
    }

    function checkRow() {
        const list = item("entryList")
        const current = root.currentEntry()
        if (!current) {
            compare(list.count, 0, explain("a row is highlighted while there are rows"))
            return
        }
        verify(entries.some(entry => entry.path === current.path && entry.title === current.title), explain("the highlighted row " + current.title + " is an entry of the vault"))
        const selected = []
        for (let index = 0; index < list.count; ++index) {
            const row = list.itemAtIndex(index)
            if (row && row.Accessible.selected) {
                selected.push(index)
            }
        }
        compare(selected.join(), String(list.currentIndex), explain("one row is highlighted, the current one"))
    }

    function checkOpened() {
        const newest = entries.reduce((latest, entry) => !latest || entry.modified > latest.modified ? entry : latest, null)
        if (newest && Date.now() - newest.modified < 290000 && newest.modified > touchedAt && root.targetContext.caption === "") {
            compare(item("entryList").model.get(0).path, newest.path, explain("the newest entry stands first"))
            compare(highlighted(), newest.path, explain("the newest entry is highlighted"))
        }
    }

    function enter() {
        const wanted = highlighted()
        const before = detailRequests.length
        keyClick(Qt.Key_Return)
        if (!wanted) {
            compare(detailRequests.length, before, explain("Enter without a row opens nothing"))
            return
        }
        compare(detailRequests.length, before + 1, explain("Enter opens an entry"))
        compare(detailRequests[before][0], wanted, explain("Enter opens the highlighted entry"))
        touchedAt = Date.now()
        entries = entries.map(entry => entry.path === wanted ? withChanges(entry, { "recent": now() }) : entry)
        keyClick(Qt.Key_Escape)
        root.hide()
        wait(2)
        openWindow()
        checkOpened()
    }

    function act() {
        const before = highlighted()
        const kind = roll(11)
        if (kind <= 1) {
            const added = fresh(0)
            step("another device adds " + added.title)
            wait(2)
            give(entries.concat([withChanges(added, { "modified": Date.now() })]))
            compare(highlighted(), before || highlighted(), explain("an entry that arrives leaves the highlight where it is"))
        } else if (kind === 2 && entries.length) {
            const index = roll(entries.length)
            step("another device changes " + entries[index].title)
            wait(2)
            give(entries.map((entry, at) => at === index ? withChanges(entry, { "modified": Date.now() }) : entry))
            compare(highlighted(), before, explain("a change elsewhere leaves the highlight where it is"))
        } else if (kind === 3 && entries.length) {
            const index = roll(entries.length)
            const gone = entries[index]
            step("another device deletes " + gone.title)
            give(entries.filter((entry, at) => at !== index))
            if (gone.path !== before) {
                compare(highlighted(), before, explain("a deletion elsewhere leaves the highlight where it is"))
            }
        } else if (kind === 4) {
            const letter = ["m", "b", "s", "o", "a"][roll(5)]
            step("type " + letter)
            keyClick(letter)
            settle()
        } else if (kind === 5) {
            step("clear the search")
            item("overlaySearch").text = ""
            settle()
        } else if (kind <= 7) {
            const key = roll(3) ? Qt.Key_Down : Qt.Key_Up
            step("press " + (key === Qt.Key_Down ? "Down" : "Up"))
            keyClick(key)
            touchedAt = Date.now()
        } else if (kind === 8) {
            step("close and open")
            root.hide()
            wait(2)
            const at = Date.now()
            openWindow()
            checkOpened()
            touchedAt = Math.max(touchedAt, at)
        } else {
            step("press Enter on " + (root.currentEntry() ? root.currentEntry().title : "nothing"))
            enter()
        }
    }

    function test_random_chains_keep_the_highlight_honest() {
        for (let chain = 0; chain < chains; ++chain) {
            state = firstSeed + chain * 7919
            told = ["seed " + (firstSeed + chain * 7919)]
            made = 0
            touchedAt = Date.now()
            root.hide()
            const start = []
            for (let count = roll(5); count > 0; --count) {
                start.push(fresh(10 + roll(500)))
            }
            step("the vault holds " + (start.map(entry => entry.title).join(", ") || "nothing"))
            entries = start
            root.setEntries(entries, [])
            openWindow()
            for (let index = 0; index < steps; ++index) {
                act()
                checkRow()
            }
        }
    }
}
