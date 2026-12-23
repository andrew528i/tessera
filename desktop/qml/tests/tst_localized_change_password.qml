import QtQuick
import QtTest

TestCase {
    id: testCase
    name: "LocalizedChangePassword"
    when: windowShown

    property var main: null
    property var fake: null

    function translationLoaded() {
        return qsTranslate("MainWindow", "Settings") !== "Settings"
    }

    function init() {
        if (!translationLoaded()) {
            return
        }
        const fakeComponent = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml"))
        verify(fakeComponent.status === Component.Ready, fakeComponent.errorString())
        fake = fakeComponent.createObject(null)
        const component = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml"))
        verify(component.status === Component.Ready, component.errorString())
        main = component.createObject(null, { "api": fake })
        verify(main !== null, "cannot create MainWindow.qml")
        main.reloadSettings()
        main.reloadStatus()
        tryVerify(() => main.visible, 3000, "the window shows")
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
        wait(20)
    }

    function named(name) {
        const stack = [main.contentItem]
        while (stack.length > 0) {
            const current = stack.pop()
            if (current.objectName === name) {
                return current
            }
            if (current.children) {
                stack.push(...current.children)
            }
        }
        return null
    }

    function press(name) {
        tryVerify(() => named(name) !== null, 3000, "no control named " + name)
        named(name).clicked()
        wait(0)
    }

    function test_change_password_result_closes_in_the_active_language() {
        if (!translationLoaded()) {
            return
        }
        main.selectSection("settings")
        settle()
        press("changePasswordButton")
        settle()
        const dialog = findChild(main, "changePasswordDialog")
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        named("changeCurrent").field.text = "correct horse"
        named("changeNew").field.text = "second ordinary"
        named("changeRepeat").field.text = "second ordinary"
        settle()
        press("changePasswordAccept")
        settle()
        compare(fake.last("changePassword"), ["changePassword", "correct horse", "second ordinary", "second ordinary", "", ""])
        main.lastError = qsTranslate("rust", "The current password is wrong")
        fake.changePasswordWrongCurrent()
        settle()
        verify(dialog.opened, "a wrong current password keeps the dialog open")
        compare(named("changeCurrent").error, qsTranslate("rust", "The current password is wrong"), "the error is next to Current password")
        compare(dialog.error, "", "the error appears once")
        named("changeCurrent").field.text = "correct horse battery"
        named("changeCurrent").edited("correct horse battery")
        settle()
        compare(named("changeCurrent").error, "", "typing clears the wrong password error")
        fake.changePasswordDone()
        settle()
        verify(!dialog.opened, "the change password result closes the dialog in the active language")
        main.changePasswordOpen = false
        tryVerify(() => findChild(main, "changePasswordDialog") === null, 3000, "the closed dialog is released")
        settle()
    }
}
