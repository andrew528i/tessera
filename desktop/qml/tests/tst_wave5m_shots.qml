import QtQuick
import QtTest
import ".."

TestCase {
    id: testCase
    name: "Wave5MShots"
    when: windowShown

    property var main: null
    property var fake: null
    property string language: "en"
    property string mode: "light"
    property bool canShoot: false

    readonly property string base: "/home/master/Workspace/mine/tessera-specs/wave-5-m-shots/desktop/"

    function rows() {
        return [
            { "title": "GitHub", "url": "https://github.com", "username": "octocat", "group": "Work", "path": "/Work/GitHub", "kind": "login", "hasPassword": true, "hasTotp": true, "totpPeriod": 30, "recent": 0, "tags": "totp" },
            { "title": "GitLab", "url": "https://gitlab.com", "username": "developer", "group": "Work", "path": "/Work/GitLab", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" },
            { "title": "Jira", "url": "https://jira.example.com", "username": "person", "group": "Work", "path": "/Work/Jira", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" },
            { "title": "Mail", "url": "https://mail.example.com", "username": "person@example.com", "group": "Personal", "path": "/Personal/Mail", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" },
            { "title": "Bank", "url": "https://bank.example.com", "username": "person", "group": "Personal", "path": "/Personal/Bank", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" },
            { "title": "Notebook", "url": "", "username": "", "group": "Travel", "path": "/Travel/Notebook", "kind": "note", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" }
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
        main.width = 1180
        main.height = 760
        main.setEntries(rows(), ["Work", "Personal", "Travel"])
        const request = new XMLHttpRequest()
        request.open("GET", "file:///tmp/w5m-lang.txt", false)
        request.send()
        const wanted = request.responseText.trim()
        language = wanted === "ru" ? "ru" : "en"
        canShoot = wanted === "ru" || wanted === "en"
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

    function answerImportRow(details) {
        const view = named(main.contentItem, "mainImportExport")
        main.setImportRowDetails({ "key": view.rowKey, "details": details })
    }

    function settle() {
        wait(0)
        wait(0)
    }

    function named(node, name) {
        const stack = [node]
        while (stack.length > 0) {
            const current = stack.pop()
            if (current.objectName === name) {
                return current
            }
            stack.push(...current.children)
        }
        return null
    }

    function findable(name) {
        const node = named(main.contentItem, name)
        if (node !== null) {
            return node
        }
        const stack = [main.contentItem]
        while (stack.length > 0) {
            const current = stack.pop()
            if (!current) {
                continue
            }
            if (current.objectName === name) {
                return current
            }
            const children = current.children || []
            for (let index = 0; index < children.length; index++) {
                stack.push(children[index])
            }
        }
        return findChild(main, name)
    }

    function press(name) {
        const node = findable(name)
        verify(node !== null, "missing " + name)
        node.clicked()
        wait(0)
    }

    function capture(name) {
        let saved = false
        main.contentItem.grabToImage(function(result) {
            saved = result.saveToFile(base + language + "/" + mode + "/" + name + ".png")
        })
        tryVerify(() => saved, 4000, "saved " + name)
        wait(60)
    }

    function applyMode(value) {
        mode = value
        fake.systemScheme = value
        fake.prefs.theme = value
        main.reloadSettings()
        settle()
    }

    function openPreview() {
        main.section = "importExport"
        main.importSources = [{ "id": "tessera", "origin": "file", "path": "", "logo": "tessera" }]
        settle()
        const view = named(main.contentItem, "mainImportExport")
        verify(view !== null, "the import view opens")
        view.filePath = "/tmp/shop.csv"
        view.password = "secret"
        main.setImportPreview({
            "total": 4, "logins": 4, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "skipped": [],
            "rows": [
                { "key": "c1", "title": "Shop", "status": { "kind": "conflict", "existing_id": "e1" }, "in_recycle_bin": false },
                { "key": "c2", "title": "Slack", "status": { "kind": "conflict", "existing_id": "e2" }, "in_recycle_bin": false },
                { "key": "n1", "title": "Notion", "status": { "kind": "new" }, "in_recycle_bin": false },
                { "key": "p1", "title": "Spotify", "status": { "kind": "copy", "existing_id": "e3" }, "in_recycle_bin": false }
            ]
        })
        settle()
    }

    function test_shots() {
        if (!canShoot) {
            return
        }
        for (const value of ["light", "dark"]) {
            applyMode(value)
            main.currentGroup = ""
            main.selectedPath = ""
            main.selectedPaths = []
            settle()
            capture("main-list")
            const github = named(main.contentItem, "entryRow:GitHub")
            const gitlab = named(main.contentItem, "entryRow:GitLab")
            const jira = named(main.contentItem, "entryRow:Jira")
            verify(github !== null && gitlab !== null && jira !== null)
            mouseClick(github, 20, 20)
            mouseClick(github, 20, 20, Qt.LeftButton, Qt.ControlModifier)
            mouseClick(gitlab, 20, 20, Qt.LeftButton, Qt.ControlModifier)
            mouseClick(jira, 20, 20, Qt.LeftButton, Qt.ControlModifier)
            settle()
            capture("selection-bar")
            main.clearSelection()
            settle()
            main.deleteGroupFromMenu("Work")
            settle()
            press("groupDeleteTarget:Personal")
            settle()
            capture("group-delete")
            const dialog = findable("groupDeleteDialog")
            verify(dialog !== null, "the group delete dialog exists")
            dialog.reject()
            wait(0)
            settle()
            openPreview()
            capture("import-review")
            const row = findable("importPreviewRow:c1")
            verify(row !== null, "a review row exists")
            mouseClick(row, 20, 20)
            settle()
            answerImportRow({
                "key": "c1", "title": "Shop", "status": { "kind": "conflict", "existing_id": "e1" },
                "fields": [
                    { "name": "username", "value": "buyer", "protected": false, "shown": "buyer", "masked": "buyer" },
                    { "name": "password", "value": "fresh-secret", "protected": true, "shown": "fresh-secret", "masked": "••••••" }
                ],
                "existing": { "id": "e1", "title": "Shop", "fields": [
                    { "name": "username", "value": "buyer", "protected": false, "shown": "buyer", "masked": "buyer" },
                    { "name": "password", "value": "old-secret", "protected": true, "shown": "old-secret", "masked": "••••••" }
                ] },
                "history": [{ "at": 1700000000000, "fields": [
                    { "name": "password", "value": "older-secret", "protected": true, "shown": "older-secret", "masked": "••••••" }
                ] }]
            })
            settle()
            capture("import-row-preview")
            press("importPreviewShow")
            settle()
            findable("importPreviewCheckPassword").text = "secret"
            settle()
            press("importPreviewCheckConfirm")
            main.setPasswordChecked(true, "")
            settle()
            capture("import-row-revealed")
            press("importPreviewClose")
            settle()
            main.section = "passwords"
            settle()
        }
    }

    function setVisible(node, shown) {
        if (node) {
            node.close()
        }
    }
}
