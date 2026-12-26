import QtQuick
import QtTest

TestCase {
    id: testCase
    name: "BrowserPairing"
    when: windowShown

    property var main: null
    property var fake: null

    function init() {
        const fakeComponent = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml"))
        verify(fakeComponent.status === Component.Ready, fakeComponent.errorString())
        fake = fakeComponent.createObject(null)
        const component = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml"))
        verify(component.status === Component.Ready, component.errorString())
        main = component.createObject(null, { "api": fake })
        verify(main !== null, "cannot create MainWindow.qml")
        main.setEntries([], [])
        main.reloadSettings()
        main.reloadStatus()
        tryVerify(() => main.visible, 3000, "the window shows")
        main.requestActivate()
        wait(0)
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

    function press(name) {
        tryVerify(() => named(name) !== null && named(name).visible, 3000, "no control named " + name)
        named(name).clicked()
        wait(0)
    }

    function ask(requests) {
        fake.screenReady("browserRequests", JSON.stringify(requests))
        wait(0)
    }

    function pairingDialog() {
        return findChild(main, "browserPairingDialog")
    }

    function setUnlocked(unlocked) {
        fake.info = Object.assign({}, fake.info, { "unlocked": unlocked })
        main.reloadStatus()
        wait(0)
    }

    function test_a_request_shows_the_browser_and_its_grouped_code_with_refuse_focused() {
        verify(fake.count("loadBrowserRequests") > 0, "the unlocked window asks for pairing requests")
        ask([{ "code": "482913", "name": "Firefox" }])
        const dialog = pairingDialog()
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        compare(dialog.title, "Allow this browser?")
        compare(named("browserPairingName").text, "Firefox")
        compare(named("browserPairingCode").text, "482 913")
        verify(named("browserPairingRefuse").activeFocus, "Don't allow has the focus")
        keyClick(Qt.Key_Return)
        compare(fake.last("answerBrowser"), ["answerBrowser", "482913", false], "Enter never allows by accident")
        tryVerify(() => !dialog.opened, 3000, "the dialog closes")
    }

    function test_allow_pairs_the_browser_says_so_and_never_asks_again() {
        ask([{ "code": "482913", "name": "Firefox" }])
        const dialog = pairingDialog()
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        press("browserPairingAllow")
        compare(fake.last("answerBrowser"), ["answerBrowser", "482913", true])
        tryVerify(() => !dialog.opened, 3000, "the dialog closes")
        fake.screenReady("browserAnswer", JSON.stringify({ "code": "482913", "allow": true }))
        compare(main.messageText, "Browser paired: Firefox")
        verify(!main.messageError)
        ask([{ "code": "482913", "name": "Firefox" }])
        verify(!dialog.opened, "an answered request is not shown again")
        compare(fake.count("answerBrowser"), 1)
    }

    function test_refusing_and_an_expired_answer_are_reported_and_the_next_request_follows() {
        ask([{ "code": "111222", "name": "Brave" }, { "code": "333444", "name": "Chromium" }])
        const dialog = pairingDialog()
        tryVerify(() => dialog.opened, 3000, "the first request opens")
        compare(named("browserPairingName").text, "Brave")
        press("browserPairingRefuse")
        compare(fake.last("answerBrowser"), ["answerBrowser", "111222", false])
        fake.screenReady("browserAnswer", JSON.stringify({ "code": "111222", "allow": false }))
        compare(main.messageText, "Browser not paired: Brave")
        tryVerify(() => !dialog.opened, 3000, "one dialog at a time")
        ask([{ "code": "111222", "name": "Brave" }, { "code": "333444", "name": "Chromium" }])
        tryVerify(() => dialog.opened, 3000, "the next request opens")
        compare(named("browserPairingName").text, "Chromium")
        press("browserPairingAllow")
        fake.screenReady("browserAnswer", JSON.stringify({ "code": "333444", "allow": true, "error": "This pairing request has expired. Ask again from the browser." }))
        compare(main.messageText, "This pairing request has expired. Ask again from the browser.")
        verify(main.messageError)
    }

    function test_a_request_that_expires_while_shown_closes_with_a_message() {
        ask([{ "code": "482913", "name": "Firefox" }])
        const dialog = pairingDialog()
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        ask([])
        tryVerify(() => !dialog.opened, 3000, "the dialog closes")
        compare(main.messageText, "This pairing request has expired. Ask again from the browser.")
        compare(fake.last("answerBrowser"), null, "nothing is answered for the user")
    }

    function test_locking_closes_the_request_and_unlocking_shows_it_again() {
        ask([{ "code": "482913", "name": "Firefox" }])
        const dialog = pairingDialog()
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        setUnlocked(false)
        tryVerify(() => !dialog.opened, 3000, "locking closes the dialog")
        const polls = fake.count("loadBrowserRequests")
        ask([{ "code": "482913", "name": "Firefox" }])
        verify(!dialog.opened, "a locked window shows no request")
        setUnlocked(true)
        verify(fake.count("loadBrowserRequests") > polls, "unlocking asks again right away")
        ask([{ "code": "482913", "name": "Firefox" }])
        tryVerify(() => dialog.opened, 3000, "the unanswered request shows again")
        compare(fake.last("answerBrowser"), null)
    }

    function test_a_hidden_window_announces_each_request_once_and_shows_it_when_opened() {
        main.hide()
        tryVerify(() => !main.visible, 3000, "the window hides")
        const polls = fake.count("loadBrowserRequests")
        tryVerify(() => fake.count("loadBrowserRequests") > polls, 3000, "a hidden unlocked window keeps asking")
        ask([{ "code": "482913", "name": "Firefox" }])
        compare(fake.last("notifyBrowser"), ["notifyBrowser", "Firefox"], "the request is announced")
        ask([{ "code": "482913", "name": "Firefox" }])
        compare(fake.count("notifyBrowser"), 1, "the same request is announced once")
        const dialog = pairingDialog()
        verify(!dialog.opened, "a hidden window opens no dialog")
        const shown = fake.count("loadBrowserRequests")
        main.present()
        tryVerify(() => main.visible, 3000, "the window shows")
        verify(fake.count("loadBrowserRequests") > shown, "showing the window asks again right away")
        ask([{ "code": "482913", "name": "Firefox" }])
        tryVerify(() => dialog.opened, 3000, "the announced request shows")
        compare(fake.last("answerBrowser"), null, "nothing is answered for the user")
    }

    function test_a_locked_hidden_window_announces_nothing() {
        main.hide()
        setUnlocked(false)
        ask([{ "code": "482913", "name": "Firefox" }])
        compare(fake.count("notifyBrowser"), 0)
    }

    function test_browsers_on_this_computer_show_where_each_stands_and_firefox_gets_the_shipped_extension() {
        main.selectSection("settings")
        wait(0)
        press("browsersOpen")
        fake.screenReady("browsers", JSON.stringify([{ "id": "b1", "name": "Google Chrome", "added": Date.UTC(2026, 11, 20, 12) }]))
        const found = state => ({ "state": "installed", "browsers": ["Edge"], "found": [
            { "name": "Chrome", "state": "installed", "installs": false },
            { "name": "Edge", "state": "installed", "installs": false },
            { "name": "Firefox", "state": state, "installs": true },
            { "name": "Brave", "state": "missing", "installs": false },
            { "name": "Vivaldi", "state": "unknown", "installs": false },
            { "name": "Chromium", "state": "missing", "installs": false, "apart": "snap" }
        ] })
        fake.screenReady("extension", JSON.stringify(found("missing")))
        tryVerify(() => named("browserRow:Vivaldi") !== null, 3000)
        const text = name => named("browserState:" + name).text
        compare(named("browserRow:Chrome"), null, "a connected browser is listed once")
        verify(text("Google Chrome").startsWith("Connected since "))
        verify(text("Edge").indexOf("Open it from the browser") > 0, text("Edge"))
        compare(text("Firefox"), "Tessera fills passwords here once the extension is added.")
        compare(named("installExtension:Firefox").text, "Add to Firefox")
        compare(text("Brave"), "The extension for this browser is coming.")
        compare(text("Vivaldi"), "The extension for this browser is coming.")
        verify(text("Chromium").startsWith("Chromium is installed as a Snap"), "a browser Tessera cannot reach is named with the reason")
        for (const name of ["Google Chrome", "Edge", "Brave", "Vivaldi", "Chromium"]) {
            verify(!named("installExtension:" + name).visible, name + " offers nothing it cannot do")
        }
        verify(!named("removeBrowser:Firefox").visible)
        press("installExtension:Firefox")
        compare(fake.last("installExtension"), ["installExtension", "Firefox"])
        verify(text("Firefox").startsWith("Firefox asks whether to add"), text("Firefox"))
        fake.screenReady("extension", JSON.stringify(found("installed")))
        tryVerify(() => text("Firefox") === "Added, waiting for you to allow it.")
        const looked = fake.count("lookForExtension")
        tryVerify(() => fake.count("lookForExtension") > looked, 4000, "the page follows the browser by itself")
        verify(!named("installExtension:Firefox").visible)
        fake.screenReady("browsers", JSON.stringify([{ "id": "b2", "name": "Firefox", "added": Date.UTC(2026, 11, 21, 12) }]))
        tryVerify(() => named("browserState:Firefox").text.startsWith("Connected since "), 3000)
        fake.screenReady("extension", JSON.stringify({ "state": "missing", "browsers": [], "found": [{ "name": "Firefox", "state": "missing", "installs": true }] }))
        tryVerify(() => named("removeBrowser:Firefox") !== null && named("installExtension:Firefox").visible, 3000, "a paired browser that lost the extension can get it again")
        verify(named("removeBrowser:Firefox").visible)
    }

    function test_settings_lists_paired_browsers_and_removes_one_after_confirmation() {
        main.selectSection("settings")
        wait(0)
        press("browsersOpen")
        verify(fake.last("loadBrowsers") !== null, "opening the page loads the list")
        verify(named("browsersLoading").visible, "the page waits for the list before saying it is empty")
        verify(!named("browsersEmpty").visible)
        fake.screenReady("browsers", JSON.stringify([
            { "id": "b1", "name": "Firefox", "added": Date.UTC(2026, 11, 20, 12) },
            { "id": "b2", "name": "Brave", "added": Date.UTC(2026, 11, 21, 12) }
        ]))
        wait(0)
        tryVerify(() => named("browserRow:Firefox") !== null, 3000, "Firefox is listed")
        verify(named("browserState:Firefox").text.startsWith("Connected since "), named("browserState:Firefox").text)
        verify(named("browserState:Firefox").text.indexOf("2026") > 0)
        const dialog = findChild(main, "removeBrowserDialog")
        press("removeBrowser:Firefox")
        tryVerify(() => dialog.opened, 3000, "removing asks first")
        compare(dialog.title, "Remove Firefox?")
        compare(dialog.message, "It can no longer fill logins until you pair it again.")
        compare(named("removeBrowserAccept").variant, "danger")
        press("removeBrowserCancel")
        tryVerify(() => !dialog.opened, 3000, "Cancel closes")
        compare(fake.last("removeBrowser"), null, "Cancel removes nothing")
        press("removeBrowser:Firefox")
        tryVerify(() => dialog.opened, 3000, "the dialog opens again")
        press("removeBrowserAccept")
        compare(fake.last("removeBrowser"), ["removeBrowser", "b1"])
        fake.screenReady("browserRemoved", JSON.stringify({ "id": "b1" }))
        compare(main.messageText, "Browser removed: Firefox")
        fake.screenReady("browsers", JSON.stringify([]))
        fake.screenReady("extension", JSON.stringify({ "state": "unknown", "browsers": [], "found": [] }))
        wait(0)
        verify(named("browsersEmpty").visible, "the empty state shows")
        press("browsersBack")
        verify(named("settingsScroll").visible, "Back returns to Settings")
    }
}
