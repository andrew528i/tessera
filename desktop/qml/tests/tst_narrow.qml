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
        const trash = named("detailsDeleteButton")
        const separator = named("detailsActionSeparator")
        const pane = named("detailsPane")
        verify(edit && trash && separator && pane)
        verify(edit.visible && trash.visible && separator.visible)
        const editPos = edit.mapToItem(main.contentItem, 0, 0)
        const trashPos = trash.mapToItem(main.contentItem, 0, 0)
        compare(trashPos.y, editPos.y)
        const left = pane.mapToItem(main.contentItem, 0, 0).x
        const right = left + pane.width
        verify(editPos.x >= left - 0.5)
        verify(trashPos.x + trash.width <= right + 0.5, "all actions fit inside the details pane at 720 px")
        const column = named("detailsColumn")
        verify(column !== null)
        const contentRight = column.mapToItem(main.contentItem, column.width, 0).x
        verify(trashPos.x + trash.width <= contentRight + 0.5, "all actions fit inside the padded details content at 720 px")
        verify(separator.mapToItem(main.contentItem, 0, 0).x >= editPos.x + edit.width)
        verify(separator.mapToItem(main.contentItem, 0, 0).x <= trashPos.x)
    }

    function test_status_lines_stay_on_one_line_at_the_minimum_width() {
        main.width = 720
        main.height = 480
        wait(20)
        const status = named("statusLine")
        verify(!status.text.includes("Tessera"))
        verify(status.lineCount === 1, "the synced status stays on one line: " + status.text)
        fake.info.newerFormat = true
        main.reloadStatus()
        wait(20)
        compare(status.text, qsTranslate("MainWindow", "Synced · Update ›"))
        verify(status.lineCount === 1, "the update status stays on one line: " + status.text)
    function test_wide_window_keeps_content_columns_compact() {
        main.width = 1920
        main.height = 1080
        main.selectSection("settings")
        wait(40)
        const column = named("settingsColumn")
        verify(column !== null, "settings column exists")
        verify(column.width <= 681, "settings column keeps its maximum width: " + column.width)

        main.selectSection("importExport")
        wait(40)
        const importView = named("mainImportExport")
        verify(importView !== null, "import view exists")
        verify(importView.width <= 421, "import view keeps a form width: " + importView.width)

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
