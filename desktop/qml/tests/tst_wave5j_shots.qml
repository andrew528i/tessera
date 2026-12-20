import QtQuick
import QtTest
import ".."

TestCase {
    id: testCase
    name: "Wave5JShots"
    when: windowShown

    property var main: null
    property var fake: null
    property string language: "en"
    property string mode: "light"
    property bool canShoot: false

    readonly property string base: "/home/master/Workspace/mine/tessera-specs/integration-5r-shots/desktop/"

    function rows() {
        return [
            { "title": "Bank", "url": "https://bank.example.com", "username": "person", "group": "Personal", "path": "/Personal/Bank", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" }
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
        main.height = 820
        main.setEntries(rows(), ["Personal"])
        const request = new XMLHttpRequest()
        request.open("GET", "file:///home/master/.hermes/cache/scratch/w5r-qml-lang.txt", false)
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
        fake.systemDark = value === "dark"
        fake.prefs.theme = value
        main.reloadSettings()
        settle()
    }

    function test_shots() {
        if (!canShoot) {
            return
        }
        for (const value of ["light", "dark"]) {
            applyMode(value)
            fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false, "hidden": false, "hiddenStatus": null })
            main.reloadStatus()
            main.welcomeMode = "create"
            settle()
            press("createHiddenToggle")
            settle()
            verify(findable("createHiddenPassword") !== null)
            capture("create-hidden")

            fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false, "hidden": false, "hiddenStatus": null })
            main.reloadStatus()
            settle()
            capture("unlock")

            fake.info = Object.assign({}, fake.info, {
                "vault": true, "unlocked": true, "hidden": true,
                "hiddenStatus": { "waitingForDevices": true, "weakerDeniability": false, "entries": 1, "opaqueRows": 64 }
            })
            main.reloadStatus()
            main.section = "passwords"
            settle()
            capture("hidden-warning")
        }
    }
}
