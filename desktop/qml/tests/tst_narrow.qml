import QtQuick
import QtTest

TestCase {
    id: testCase
    name: "MainWindowNarrow"
    when: windowShown

    property var main: null
    property var fake: null

    function entries() {
        return [
            { "title": "GitHub", "url": "https://github.com", "username": "octocat", "group": "Work", "path": "/Work/GitHub", "kind": "login", "hasPassword": true, "hasTotp": true, "totpPeriod": 30, "recent": 0, "tags": "" },
            { "title": "GitLab", "url": "https://gitlab.com", "username": "developer", "group": "Work", "path": "/Work/GitLab", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" },
            { "title": "Mail", "url": "https://mail.example.com", "username": "person@example.com", "group": "Personal", "path": "/Personal/Mail", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" }
        ]
    }

    function init() {
        const fakeComponent = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml"))
        verify(fakeComponent.status === Component.Ready, fakeComponent.errorString())
        fake = fakeComponent.createObject(null)
        const component = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml"))
        verify(component.status === Component.Ready, component.errorString())
        main = component.createObject(null, { "api": fake })
        verify(main !== null, "cannot create MainWindow.qml")
        main.setEntries(entries(), ["Work", "Personal"])
        main.reloadSettings()
        main.reloadStatus()
        tryVerify(() => main.visible, 3000, "the window shows")
        main.requestActivate()
        settle()
    }

    function cleanup() {
        if (main) {
            main.close()
            main.destroy()
        }
        main = null
        fake = null
    }

    function named(name) {
        const stack = [main.contentItem]
        while (stack.length > 0) {
            const current = stack.pop()
            if (current.objectName === name) {
                return current
            }
            stack.push(...current.children)
        }
        return null
    }

    function item(text) {
        const stack = [main.contentItem]
        while (stack.length > 0) {
            const current = stack.pop()
            if (current.text === text && current.visible) {
                return current
            }
            stack.push(...current.children)
        }
        return null
    }

    function click(target) {
        verify(target !== null, "nothing to click")
        mouseClick(target, target.width / 2, target.height / 2)
    }

    function settle() {
        wait(0)
    }

    function press(name) {
        tryVerify(() => named(name) !== null, 3000, "no control named " + name)
        named(name).clicked()
        wait(0)
    }

    function size() {
        wait(0)
    }

    function detailsFieldsForNarrow() {
        return [
            { "name": "username", "label": "Username", "value": "octocat", "shown": "octocat", "masked": "octocat", "secret": false, "multiline": false },
            { "name": "password", "label": "Password", "value": null, "shown": "••••••••••", "masked": "••••••••••", "secret": true, "multiline": false },
            { "name": "website:1", "label": "Website", "value": "https://github.com", "shown": "https://github.com", "masked": "https://github.com", "secret": false, "multiline": false }
        ]
    }

    function test_narrow_window_keeps_long_text_and_details_actions_inside() {
        const source = "Lock when the screen locks or the computer sleeps"
        const translated = qsTranslate("MainWindow", source)
        const hasTranslation = translated !== source
        main.width = 720
        main.height = 480
        main.selectSection("settings")
        wait(20)
        const label = item(translated)
        if (hasTranslation) {
            verify(label !== null, "the long setting label is shown")
            const sidebar = named("sidebar")
            const labelPos = label.mapToItem(main.contentItem, 0, 0)
            const sidebarRight = sidebar.mapToItem(main.contentItem, sidebar.width, 0).x
            verify(labelPos.x >= sidebarRight - 0.5, "the label starts inside the settings pane")
            verify(labelPos.x + label.width <= main.width + 0.5, "the label fits inside the window")
            verify(label.height + 0.5 >= label.contentHeight, "the wrapped label is not clipped vertically")
        }
        main.selectSection("passwords")
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForNarrow(), [], "482913", 2000000030)
        wait(20)
        verify(named("detailsOpenButton") === null)
        const edit = named("detailsEditButton")
        const pane = named("detailsPane")
        verify(edit && pane)
        verify(edit.visible)
        const editPos = edit.mapToItem(main.contentItem, 0, 0)
        const left = pane.mapToItem(main.contentItem, 0, 0).x
        verify(editPos.x >= left - 0.5)
        const column = named("detailsColumn")
        verify(column !== null)
        const contentRight = column.mapToItem(main.contentItem, column.width, 0).x
        verify(editPos.x + edit.width <= contentRight + 0.5, "Edit fits inside the padded details content at 720 px")
    }

    function sections() {
        return main.sidebarSections.map(name => named("section:" + name))
    }

    function sectionLabel(section) {
        const stack = [section]
        while (stack.length > 0) {
            const current = stack.pop()
            if (current.objectName === "sectionLabel") {
                return current
            }
            stack.push(...current.children)
        }
        return null
    }

    function test_the_sidebar_shows_whole_names_or_icons_with_hints() {
        for (const width of [main.minimumWidth, 720, 899]) {
            main.width = width
            settle()
            tryCompare(named("sidebar"), "width", named("sidebar").narrowWidth, 3000, "a narrow window leaves the room to the content")
            for (const section of sections()) {
                verify(!sectionLabel(section).visible, "only the icon is shown at " + width)
                verify(section.Accessible.name.length > 0, "the icon keeps its name")
            }
            for (const section of sections()) {
                const hint = Array.from({ length: section.resources.length }, (_, index) => section.resources[index]).find(child => child.objectName === "sectionHint")
                verify(hint, "the icon has a hint")
                verify(hint.beside, "the hint stands beside the rail and covers no other icon")
            }
            const lock = named("sidebarLockButton")
            const right = lock.mapToItem(named("sidebar"), lock.width, 0).x
            verify(right <= named("sidebar").narrowWidth, "the buttons stay inside the rail")
        }
        for (const width of [900, 979, 980]) {
            main.width = width
            settle()
            tryCompare(named("sidebar"), "width", named("sidebar").fullWidth)
            for (const section of sections()) {
                const label = sectionLabel(section)
                verify(label.visible && !label.truncated, label.text + " is whole at " + width)
            }
        }
    }

    function translated(language, name) {
        const request = new XMLHttpRequest()
        request.open("GET", Qt.resolvedUrl("../../translations/" + language + ".ts"), false)
        request.send()
        const context = request.responseText.split("<name>MainWindow</name>")[1].split("</context>")[0]
        return context.split("<source>" + name + "</source>")[1].match(/<translation>([^<]*)</)[1]
    }

    function test_the_names_are_whole_in_every_language() {
        const component = Qt.createComponent(Qt.resolvedUrl("../Sidebar.qml"))
        verify(component.status === Component.Ready, component.errorString())
        for (const language of ["de", "en", "es", "fr", "it", "ja", "pl", "pt_BR", "ru"]) {
            const names = { "passwords": translated(language, "Passwords"), "devices": translated(language, "Devices"), "trash": translated(language, "Trash"), "settings": translated(language, "Settings") }
            const sidebar = component.createObject(main.contentItem, { "height": 600, "main": {
                "width": 1080, "height": 720, "sidebarSection": "passwords", "sidebarSections": Object.keys(names), "status": {}, "settings": {},
                "shortcuts": { "sections": [], "lock": "", "sync": "" }, "statusLine": () => "", "offlineLine": () => "", "sectionTitle": name => names[name], "sectionKeys": () => ""
            } })
            sidebar.width = sidebar.fullWidth
            tryVerify(() => sectionLabels(sidebar).length === 4 && sectionLabels(sidebar).every(label => label.width > 0), 3000)
            for (const label of sectionLabels(sidebar)) {
                verify(label.visible && label.text.length > 0 && label.implicitWidth <= label.width, language + ": " + label.text + " is whole")
            }
            sidebar.destroy()
        }
    }

    function sectionLabels(root) {
        const found = []
        const stack = [root]
        while (stack.length > 0) {
            const current = stack.pop()
            if (current.objectName === "sectionLabel") {
                found.push(current)
            }
            stack.push(...current.children)
        }
        return found
    }

    function test_the_smallest_window_keeps_every_part_inside() {
        verify(main.minimumWidth <= 640 && main.minimumHeight <= 380, "it fits a 720x450 screen next to a panel and a title bar")
        main.width = main.minimumWidth
        main.height = main.minimumHeight
        settle()
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForNarrow(), [], "482913", 2000000030)
        settle()
        for (const name of ["mainNewEntryButton", "groupMenuButton", "detailsEditButton", "sidebarLockButton", "sidebarSyncButton"]) {
            const button = named(name)
            verify(button !== null && button.visible, name + " is shown")
            const end = button.mapToItem(main.contentItem, button.width, button.height)
            verify(end.x <= main.width && end.y <= main.height, name + " is not cut: " + end)
        }
    }

    function test_a_low_window_offers_one_next_step_at_a_time() {
        fake.prefs = Object.assign({}, fake.prefs, { "setupDone": false, "shortcutState": "off", "shortcutReason": "", "autostart": false, "autostartManaged": false })
        fake.commit()
        main.height = 480
        settle()
        main.handleScreen("devices", [{ "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true }])
        fake.screenReady("browsers", "[]")
        fake.screenReady("extension", "{\"state\":\"unknown\"}")
        const shown = () => ["phone", "browser", "import", "shortcut", "autostart"].filter(id => named("nextStep:" + id).visible)
        tryVerify(() => shown().length === 1, 3000, "the entries keep the room")
        main.height = 700
        settle()
        tryVerify(() => shown().length > 1)
    }

    function test_the_rail_warns_when_something_needs_attention() {
        main.width = 720
        settle()
        const warning = named("sidebarAttentionButton")
        verify(!warning.visible, "an everyday state shows no warning")
        fake.info.newerFormat = true
        main.reloadStatus()
        settle()
        verify(warning.visible)
        compare(warning.hint, qsTranslate("MainWindow", "Synced · Update ›"))
        warning.clicked()
        verify(main.newerFormatOpen, "the warning opens what the status line opens")
        main.newerFormatOpen = false
    }

    function test_status_lines_stay_on_one_line_in_the_full_sidebar() {
        main.width = 900
        main.height = 480
        settle()
        const status = named("statusLine")
        verify(!status.text.includes("Tessera"))
        verify(status.lineCount === 1, "the synced status stays on one line: " + status.text)
        fake.info.newerFormat = true
        main.reloadStatus()
        settle()
        compare(status.text, qsTranslate("MainWindow", "Synced · Update ›"))
        verify(status.lineCount === 1, "the update status stays on one line: " + status.text)
    }

    function test_wide_window_keeps_content_columns_compact() {
        main.width = 1920
        main.height = 1080
        main.selectSection("settings")
        wait(40)
        const column = named("settingsColumn")
        verify(column !== null, "settings column exists")
        verify(column.width <= 821, "settings column keeps its maximum width: " + column.width)

        main.selectSection("importExport")
        wait(40)
        const importView = named("mainImportExport")
        verify(importView !== null, "import view exists")
        verify(importView.width <= 821, "import view uses the section page width: " + importView.width)

        main.selectSection("passwords")
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForNarrow(), [], "482913", 2000000030)
        wait(40)
        const pane = named("detailsPane")
        verify(pane.width >= 640 && pane.width <= 761, "details pane keeps a comfortable width: " + pane.width)

        main.startEdit()
        wait(40)
        const editor = named("mainEditor")
        verify(editor.width <= 561, "editor keeps a form width: " + editor.width)
        main.cancelEditor()
        wait(20)
    }
}
