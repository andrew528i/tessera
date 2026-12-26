import QtQuick
import QtTest
import ".."
import "../Keys.js" as Shown

TestCase {
    id: testCase
    name: "MainWindowFlows"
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

    function effectivelyVisible(node) {
        for (let item = node; item; item = item.parent) {
            if (!item.visible) {
                return false
            }
        }
        return true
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

    function answerImportRow(details) {
        const view = named("mainImportExport")
        main.setImportRowDetails({ "key": view.rowKey, "details": details })
    }

    function settle() {
        wait(0)
        if (main && main.visible) {
            waitForPolish(main)
        }
    }

    function press(name) {
        tryVerify(() => named(name) !== null, 3000, "no control named " + name)
        named(name).clicked()
        wait(0)
    }

    function size() {
        wait(0)
    }

    function typeText(text) {
        for (const character of text) {
            keyClick(character)
        }
    }

    function test_dialogs_focus_the_first_field_submit_on_enter_and_explain_a_disabled_action() {
        main.selectSection("devices")
        settle()
        main.handleScreen("devices", [{ "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true, "added": 1, "seen": 2000000000000, "addresses": [] }])
        settle()
        press("renameDevice:Desk")
        const dialog = findChild(main, "renameDeviceDialog")
        tryVerify(() => dialog.opened, 3000, "the rename dialog opens")
        verify(dialog.modal, "the dialog blocks the page behind it")
        const field = named("renameDeviceName").field
        tryVerify(() => field.activeFocus, 3000, "the first field has the focus")
        field.selectAll()
        keyClick(Qt.Key_Backspace)
        compare(main.dialogName, "")
        verify(!named("renameDeviceAccept").enabled)
        verify(item("Enter a name for the device.") !== null, "the disabled action says why")
        keyClick(Qt.Key_Return)
        verify(dialog.opened, "Enter does nothing while the name is empty")
        compare(fake.last("renameDevice"), null)
        typeText("laptop")
        verify(named("renameDeviceAccept").enabled)
        verify(item("Enter a name for the device.") === null)
        keyClick(Qt.Key_Return)
        compare(fake.last("renameDevice"), ["renameDevice", "self", "laptop"])
        tryVerify(() => !dialog.opened, 3000, "Enter accepts and closes")
        verify(!main.renameDeviceOpen)
        press("renameDevice:Desk")
        tryVerify(() => dialog.opened, 3000, "the dialog opens again")
        keyClick(Qt.Key_Escape)
        tryVerify(() => !dialog.opened, 3000, "Escape closes")
        verify(!main.renameDeviceOpen)
    }

    function test_group_name_dialog_opens_again_after_cancel_escape_and_create() {
        const dialog = findChild(main, "groupNameDialog")
        main.createGroupFromMenu()
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        press("groupDialogCancel")
        tryVerify(() => !dialog.opened, 3000, "Cancel closes")
        verify(!main.groupDialogOpen)
        main.createGroupFromMenu()
        tryVerify(() => dialog.opened, 3000, "the dialog opens after Cancel")
        keyClick(Qt.Key_Escape)
        tryVerify(() => !dialog.opened, 3000, "Escape closes")
        verify(!main.groupDialogOpen)
        main.createGroupFromMenu()
        tryVerify(() => dialog.opened, 3000, "the dialog opens after Escape")
        tryVerify(() => named("groupDialogField").field.activeFocus, 3000, "the name field has the focus")
        verify(!named("groupDialogAccept").enabled, "an empty name cannot be created")
        typeText("Travel")
        keyClick(Qt.Key_Return)
        compare(fake.last("createGroup"), ["createGroup", "Travel"])
        tryVerify(() => !dialog.opened, 3000, "Enter creates and closes")
        verify(!main.groupDialogOpen)
        main.createGroupFromMenu()
        tryVerify(() => dialog.opened, 3000, "the dialog opens after a create")
        compare(named("groupDialogField").text, "", "a new group starts with an empty name")
        keyClick(Qt.Key_Escape)
    }

    function test_group_chips_show_their_whole_label() {
        for (const width of [980, 800]) {
            main.width = width
            settle()
            for (const name of ["maingroup:", "maingroup:Work", "maingroup:Personal"]) {
                const chip = named(name)
                verify(chip !== null, "no chip " + name)
                const labels = descendants(chip).filter(child => child.truncated !== undefined && child.text === chip.label)
                compare(labels.length, 1, name)
                verify(!labels[0].truncated, name + " is not cut at width " + width)
            }
        }
    }

    function test_long_group_strips_reveal_the_selected_chip_and_offer_scrolling() {
        main.width = 800
        const groups = ["One", "Two", "Three", "Four", "Five", "Six", "A very long group name here"]
        main.setEntries(entries(), groups)
        const longName = groups[groups.length - 1]
        main.currentGroup = longName
        settle()
        const list = named("maingroupList")
        tryVerify(() => named("maingroup:" + longName) !== null, 3000, "the long chip is shown")
        const chip = named("maingroup:" + longName)
        tryVerify(() => {
            const start = chip.mapToItem(list, 0, 0).x
            return start >= -1 && start + chip.width <= list.width + 1
        }, 3000, "the selected long chip is scrolled into the strip")
        verify(list.contentWidth > list.width, "more chips scroll instead of hiding under the buttons")
        tryVerify(() => named("maingroupFadeStart").visible || named("maingroupFadeEnd").visible, 3000, "a fade shows there are more chips")
        mouseClick(chip, 12, 12)
        settle()
        compare(main.currentGroup, longName)
    }

    function test_button_menus_open_under_their_button() {
        main.selectSection("settings")
        settle()
        const picker = named("languagePicker")
        picker.clicked()
        const menu = findChild(main, "languageMenu")
        tryVerify(() => menu.opened, 3000, "the language menu opens")
        const pickerEnd = picker.mapToItem(main.contentItem, picker.width, picker.height)
        const above = pickerEnd.y + menu.height > main.height
        const menuEnd = menu.background.mapToItem(main.contentItem, menu.background.width, above ? menu.background.height : 0)
        verify(Math.abs(menuEnd.x - pickerEnd.x) <= 1, "the menu ends at the end of its row: " + menuEnd.x + " " + pickerEnd.x)
        verify(Math.abs(menuEnd.y - (pickerEnd.y - (above ? picker.height : 0))) <= 1, "the menu opens under its row, or over it without room below: " + menuEnd.y + " " + pickerEnd.y)
        menu.close()
        main.selectSection("passwords")
        settle()
        const more = named("groupMenuButton")
        more.clicked()
        const groupMenu = findChild(main, "groupMenu")
        tryVerify(() => groupMenu.opened, 3000, "the group menu opens")
        const moreStart = more.mapToItem(main.contentItem, more.width, more.height)
        const groupStart = groupMenu.background.mapToItem(main.contentItem, 0, 0)
        const groupEnd = groupMenu.background.mapToItem(main.contentItem, groupMenu.background.width, 0)
        verify(Math.abs(groupEnd.x - moreStart.x) <= 1 && Math.abs(groupStart.y - moreStart.y) <= 1, "the group menu opens under its button")
        verify(groupStart.x >= 0 && groupEnd.x <= main.width + 0.5, "the group menu stays inside the window")
        groupMenu.close()
    }

    function test_icon_buttons_and_fields_have_accessible_names() {
        for (const name of ["sidebarLockButton", "sidebarSyncButton", "mainNewEntryButton", "groupMenuButton"]) {
            verify(named(name).Accessible.name.length > 0, name)
        }
        main.selectSection("settings")
        settle()
        for (const name of ["autostartToggle", "trayIconToggle", "lockOnScreenLockToggle", "websiteIconsToggle"]) {
            const toggle = named(name)
            if (toggle && toggle.visible) {
                verify(toggle.Accessible.name.length > 0 && toggle.Accessible.name !== "On or off", name + ": " + toggle.Accessible.name)
            }
        }
        compare(named("autostartToggle").Accessible.name, named("autostartToggle").parent.label)
    }

    function test_welcome_offers_create_import_and_join() {
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        settle()
        verify(named("welcome").visible)
        press("welcomeCreateButton")
        named("createPassword").field.text = "correct horse"
        named("createRepeat").field.text = "correct horse"
        press("createSubmit")
        const created = fake.last("initVault")
        verify(created !== null)
        compare(created, ["initVault", "correct horse", "correct horse", "", false, "", ""])

        main.welcomeMode = "choices"
        press("welcomeJoinButton")
        verify(fake.last("joinStart") !== null, "the code is asked for at once")
        press("joinBack")
        verify(fake.last("joinStop") !== null, "leaving the page stops waiting")
        verify(named("welcomeChoices").visible)
    }

    function openJoin() {
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        settle()
        press("welcomeJoinButton")
        settle()
    }

    function test_the_firewall_question_of_windows_is_told_before_it_comes() {
        const listen = { "enabled": false, "managed": false, "address": "", "port": 7700, "permission": "asks" }
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        settle()
        verify(fake.count("loadListen") > 0)
        main.handleScreen("listen", listen)
        press("welcomeJoinButton")
        settle()
        verify(named("joinNetworkMode").visible && !named("joinCodeMode").visible)
        verify(findChild(named("joinNetworkMode"), "networkStepNote").text.indexOf("Press Allow") > 0)
        compare(fake.count("joinStart"), 0, "nothing listens yet, so Windows does not ask yet")
        verify(!named("joinUseLink").visible && !named("joinUseCamera").visible, "the other ways come with the code")
        findChild(named("joinNetworkMode"), "networkStepContinue").clicked()
        settle()
        compare(fake.count("joinStart"), 1)
        verify(named("joinCodeMode").visible && !named("joinNetworkMode").visible)
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        settle()
        main.openAddDevice()
        main.handleScreen("listen", listen)
        settle()
        const step = findChild(main, "addDeviceNetworkMode")
        verify(step.visible, "adding a device tells it too")
        compare(fake.last("setListen"), null)
        findChild(step, "networkStepContinue").clicked()
        settle()
        compare(fake.last("setListen"), ["setListen", true, true])
        verify(!step.visible)
        main.closeAddDevice()
    }

    function test_a_new_computer_shows_a_code_and_follows_the_other_device() {
        openJoin()
        main.handleScreen("join", { "stage": "waiting", "link": "TESSERA://JOIN/AE", "expires": 1, "host": null, "note": null, "detail": null, "complete": false, "reached": null })
        settle()
        verify(named("joinQr").visible && named("joinQr").width >= 150)
        verify(named("joinInstruction").visible)
        verify(fake.count("loadListen") > 0, "the page asks whether the firewall of Windows lets others in")
        const network = findChild(named("joinCodeMode"), "networkNote")
        verify(!network.visible, "nothing is said when there is nothing to do")
        const told = permission => {
            main.handleScreen("listen", { "enabled": true, "managed": false, "address": "", "port": 7700, "permission": permission })
            return network.visible ? network.text : ""
        }
        verify(told("asks").indexOf("Press Allow") > 0, network.text)
        verify(told("blocked").indexOf("Open Windows Security") > 0, "Windows does not ask twice, so the way back is told")
        compare(told(null), "", "the sentence leaves once Windows lets others in")
        verify(!named("joinUseCamera").visible, "no camera, no camera option")
        main.handleScreen("camera", { "present": true })
        settle()
        verify(named("joinUseCamera").visible)
        main.handleScreen("join", { "stage": "confirm", "link": null, "host": "Pixel 9", "note": null })
        settle()
        compare(named("joinTitle").text, "Confirm on Pixel 9")
        verify(!named("joinQr").visible, "a scanned code leaves the screen")
        press("joinStartOver")
        compare(fake.last("joinStop"), ["joinStop"])
        main.handleScreen("join", { "stage": "waiting", "link": "TESSERA://JOIN/AE", "host": null, "note": "declined" })
        settle()
        verify(named("joinNote").visible && named("joinNote").text.indexOf("did not add") > 0, named("joinNote").text)
        main.handleScreen("join", { "stage": "no-network", "link": null, "host": null, "note": null })
        settle()
        verify(named("joinProblem").visible && !named("joinQr").visible)
        main.handleScreen("join", { "stage": "expired", "link": null, "host": null, "note": null })
        settle()
        press("joinRetry")
        verify(fake.last("joinRenew") !== null)
        main.handleScreen("join", { "stage": "copying", "link": null, "host": "Pixel 9", "note": null })
        settle()
        compare(named("joinTitle").text, "Copying your vault from Pixel 9…")
        verify(!named("joinStartOver").visible)
        main.handleScreen("join", { "stage": "joined", "link": null, "host": "Pixel 9", "note": null })
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false, "joinedThrough": "Pixel 9" })
        main.reloadStatus()
        settle()
        verify(named("joinedThrough").visible && named("joinedThrough").text.indexOf("Joined through Pixel 9.") === 0, "who answered is named before anything is typed")
        press("joinedStartOver")
        compare(fake.last("joinLeave"), ["joinLeave"])
    }

    function test_a_link_and_a_camera_join_too_and_wrong_codes_are_explained() {
        openJoin()
        main.handleScreen("camera", { "present": true })
        settle()
        press("joinUseLink")
        press("joinLinkSubmit")
        verify(named("joinLink").error.indexOf("Paste the link") === 0, "an empty field is marked instead of a dead button")
        named("joinLink").field.text = " tessera://pair?host=1 "
        press("joinLinkSubmit")
        compare(fake.last("joinLink"), ["joinLink", "tessera://pair?host=1"])
        main.handleScreen("joinLink", { "failed": "The other device is not reachable." })
        settle()
        compare(named("joinLink").error, "The other device is not reachable.")
        press("joinBack")
        press("joinUseCamera")
        compare(fake.last("openCamera"), ["openCamera", ""])
        main.handleScreen("camera", { "trouble": "busy" })
        settle()
        verify(named("cameraRetry").visible && named("cameraState").text.indexOf("Close other apps") > 0, named("cameraState").text)
        main.handleScreen("camera", { "code": "https://example.com" })
        settle()
        compare(named("cameraProblem").text, "This is not a Tessera code.")
        main.handleScreen("camera", { "code": "TESSERA://JOIN/AE" })
        settle()
        verify(named("cameraProblem").text.indexOf("another new device") > 0)
        main.handleScreen("camera", { "sources": [{ "id": "a", "name": "Front" }, { "id": "b", "name": "Desk" }], "current": "a" })
        settle()
        verify(named("cameraChoice").visible, "several cameras can be chosen from")
        main.handleScreen("camera", { "code": "tessera://pair?host=2" })
        settle()
        compare(fake.last("joinLink"), ["joinLink", "tessera://pair?host=2"])
        verify(fake.last("closeCamera") !== null, "the camera stops once the code is read")
    }

    function test_welcome_offers_the_quiet_hidden_space_option() {
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        settle()
        press("welcomeCreateButton")
        settle()
        verify(!named("createHiddenPassword").visible)
        verify(!named("createHiddenRepeat").visible)
        named("createPassword").field.text = "correct horse"
        named("createRepeat").field.text = "correct horse"
        press("createHiddenToggle")
        settle()
        verify(named("createHiddenIntro").visible, "one line says what a hidden space is")
        verify(named("createHiddenPassword").visible)
        verify(named("createHiddenRepeat").visible)
        named("createHiddenPassword").field.text = "quiet hidden"
        named("createHiddenRepeat").field.text = "quiet hidden"
        press("createSubmit")
        compare(fake.last("initVault"), ["initVault", "correct horse", "correct horse", "", false, "quiet hidden", "quiet hidden"])
        main.welcomeMode = "choices"
        main.welcomeImport = false
        settle()
    }

    function test_change_master_password_only_changes_the_master_password() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("settings")
        settle()
        press("changePasswordButton")
        settle()
        const dialog = findChild(main, "changePasswordDialog")
        verify(dialog !== null, "the change password dialog exists")
        compare(named("changeHiddenToggle"), null, "hidden spaces have their own screen")
        named("changeCurrent").field.text = "correct horse"
        named("changeNew").field.text = "second ordinary"
        named("changeRepeat").field.text = "second ordinary"
        press("changePasswordAccept")
        settle()
        compare(fake.last("changePassword"), ["changePassword", "correct horse", "second ordinary", "second ordinary"])
        main.changePasswordOpen = false
        tryVerify(() => findChild(main, "changePasswordDialog") === null, 3000, "the closed dialog is released")
        settle()
    }

    function visibleTexts(root) {
        const texts = []
        const stack = [root]
        while (stack.length > 0) {
            const current = stack.pop()
            if (!current.visible) {
                continue
            }
            if (typeof current.text === "string" && current.text.length > 0) {
                texts.push(current.text)
            }
            stack.push(...current.children)
        }
        return texts
    }

    function openHiddenSpaces() {
        main.selectSection("settings")
        settle()
        const title = named("settingsTitle")
        mousePress(title, title.width / 2, title.height / 2)
        wait(800)
        mouseRelease(title, title.width / 2, title.height / 2)
        settle()
        tryVerify(() => named("hiddenSpacesView").visible, 3000, "holding the Settings title opens Hidden spaces")
    }

    function test_hidden_spaces_open_only_by_holding_the_settings_title() {
        main.selectSection("settings")
        settle()
        const settingsView = named("settingsView")
        verify(!visibleTexts(settingsView).some(text => /hidden/i.test(text)), "Settings never names hidden spaces: " + visibleTexts(settingsView).filter(text => /hidden/i.test(text)))
        click(named("settingsTitle"))
        settle()
        verify(!named("hiddenSpacesView").visible, "a click on the title does nothing")
        openHiddenSpaces()
        verify(!named("settingsScroll").visible)
        verify(named("hiddenNewPasswordField").activeFocus, "the first field is focused")
        for (const key of [Qt.Key_Tab, Qt.Key_Return]) {
            keyClick(key)
            verify(named("hiddenRepeatPasswordField").activeFocus, "Tab and Enter lead to the repeat")
            keyClick(Qt.Key_Backtab)
            verify(named("hiddenNewPasswordField").activeFocus)
        }
        named("hiddenNewPassword").field.text = "quiet hidden"
        named("hiddenDeletePassword").field.text = "old hidden"
        keyClick(Qt.Key_Escape)
        settle()
        verify(!named("hiddenSpacesView").visible, "Escape goes back to Settings")
        verify(named("settingsScroll").visible)
        openHiddenSpaces()
        compare(named("hiddenNewPassword").text, "", "typed passwords are not kept after leaving")
        compare(named("hiddenDeletePassword").text, "", "typed passwords are not kept after leaving")
        named("hiddenNewPassword").field.text = "quiet hidden"
        main.selectSection("passwords")
        settle()
        main.selectSection("settings")
        settle()
        verify(!named("hiddenSpacesView").visible, "another section closes the screen")
        verify(named("settingsScroll").visible)
    }

    function test_creating_a_hidden_space_needs_no_master_password_and_explains_every_disabled_step() {
        const loads = fake.count("loadDevices")
        openHiddenSpaces()
        compare(fake.count("loadDevices"), loads, "the ordinary vault's hidden space screen says nothing about devices")
        compare(named("hiddenIntro").text, "A hidden space is a separate set of entries with its own password. You can make more than one. Nothing in the ordinary vault points to them.")
        verify(!named("hiddenWarning").visible, "the ordinary vault shows no private warning")
        const create = named("hiddenCreate")
        verify(!create.enabled)
        compare(named("hiddenCreateReason").text, "Enter the hidden password")
        named("hiddenNewPassword").field.text = "short"
        settle()
        verify(!create.enabled)
        compare(named("hiddenNewPassword").issue, "The hidden password needs at least 8 characters")
        named("hiddenNewPassword").field.text = "quiet hidden"
        settle()
        compare(named("hiddenCreateReason").text, "Repeat the hidden password")
        named("hiddenRepeatPassword").field.text = "quiet hiddem"
        settle()
        verify(!create.enabled)
        compare(named("hiddenRepeatPassword").issue, "The passwords do not match")
        named("hiddenRepeatPassword").field.text = "quiet hidden"
        settle()
        verify(create.enabled)
        named("hiddenRepeatPassword").field.forceActiveFocus()
        keyClick(Qt.Key_Return)
        settle()
        compare(fake.last("createHiddenSpace"), ["createHiddenSpace", "quiet hidden", "quiet hidden"], "Enter creates")
        compare(create.text, "Creating…")
        verify(!create.enabled && !named("hiddenDelete").enabled, "nothing else runs meanwhile")
        fake.hiddenSpaceFinished(false, "That password is already used by another hidden space")
        settle()
        compare(named("hiddenCreateError").text, "That password is already used by another hidden space")
        compare(named("hiddenNewPassword").text, "quiet hidden", "a refusal keeps what was typed")
        named("hiddenNewPassword").field.text = "quiet hidden room"
        named("hiddenNewPassword").edited("quiet hidden room")
        settle()
        compare(named("hiddenCreateError").text, "", "the error goes away once the user edits")
        named("hiddenRepeatPassword").field.text = "quiet hidden room"
        settle()
        const reason = named("hiddenCreateReason")
        verify(reason.visible && reason.opacity === 0, "a ready form keeps the reason line's space, so the Delete section does not move")
        press("hiddenCreate")
        fake.hiddenSpaceFinished(true, "")
        settle()
        compare(named("hiddenNewPassword").text, "")
        compare(named("hiddenRepeatPassword").text, "")
        compare(create.text, "Create")
        named("hiddenNewPassword").field.text = "third hidden room"
        named("hiddenRepeatPassword").field.text = "third hidden room"
        main.throttleSeconds = 5
        main.throttleMessage = "Too many wrong passwords. Try again in 5 s"
        settle()
        verify(!create.enabled, "a wrong guess on Create waits like every password check")
        compare(named("hiddenCreateError").text, "Too many wrong passwords. Try again in 5 s")
        main.throttleSeconds = 0
        main.throttleMessage = ""
        settle()
        verify(create.enabled)
    }

    function test_deleting_a_hidden_space_asks_first_and_shows_a_wrong_password_and_the_wait_in_place() {
        openHiddenSpaces()
        const remove = named("hiddenDelete")
        verify(!remove.enabled)
        compare(named("hiddenDeleteReason").text, "Enter the hidden space password")
        named("hiddenDeletePassword").field.text = "old hidden room"
        settle()
        verify(remove.enabled)
        press("hiddenDelete")
        const dialog = findChild(main, "hiddenDeleteDialog")
        tryVerify(() => dialog.opened, 3000, "the delete asks first")
        compare(dialog.title, "Delete hidden space?")
        verify(dialog.message.indexOf("this computer") >= 0, dialog.message)
        compare(fake.count("deleteHiddenSpace"), 0, "nothing is deleted before the confirmation")
        press("hiddenDeleteConfirm")
        compare(fake.last("deleteHiddenSpace"), ["deleteHiddenSpace", "old hidden room"])
        compare(named("hiddenDeleteConfirm").text, "Deleting…")
        fake.hiddenSpaceFinished(false, "Wrong password")
        settle()
        tryVerify(() => !dialog.visible, 3000, "the dialog closes with the answer")
        compare(named("hiddenDeleteError").text, "Wrong password")
        compare(named("hiddenDeletePassword").text, "old hidden room")
        main.throttleSeconds = 5
        main.throttleMessage = "Too many wrong passwords. Try again in 5 s"
        settle()
        verify(!remove.enabled, "the wait blocks another try")
        compare(named("hiddenDeleteError").text, "Too many wrong passwords. Try again in 5 s")
        main.throttleSeconds = 0
        main.throttleMessage = ""
        settle()
        verify(remove.enabled)
        press("hiddenDelete")
        tryVerify(() => dialog.opened, 3000)
        press("hiddenDeleteConfirm")
        fake.hiddenSpaceFinished(true, "")
        settle()
        compare(named("hiddenDeletePassword").text, "")
    }

    function test_the_private_hidden_space_warning_shows_above_the_list_only_inside_the_space() {
        main.selectSection("passwords")
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true, "hidden": false, "hiddenStatus": null })
        main.reloadStatus()
        settle()
        verify(!named("listHiddenWarning").visible)
        fake.info = Object.assign({}, fake.info, {
            "hidden": true,
            "hiddenStatus": { "waitingForDevices": false, "weakerDeniability": true, "entries": 80, "opaqueRows": 64 }
        })
        main.reloadStatus()
        settle()
        verify(named("listHiddenWarning").visible)
        compare(named("listHiddenWarning").text, "This hidden space is getting large. Someone who studies your vault could suspect it is there.")
        verify(named("statusLine").text.indexOf("hidden") < 0, "the sync line stays about sync: " + named("statusLine").text)
        fake.info = Object.assign({}, fake.info, { "hiddenStatus": { "waitingForDevices": false, "weakerDeniability": false, "entries": 1, "opaqueRows": 64 } })
        main.reloadStatus()
        settle()
        verify(!named("listHiddenWarning").visible)
        fake.info = Object.assign({}, fake.info, { "hidden": false, "hiddenStatus": null })
        main.reloadStatus()
        settle()
    }

    function test_inside_a_hidden_space_only_deleting_it_is_offered_with_its_private_warning() {
        fake.info = Object.assign({}, fake.info, {
            "vault": true, "unlocked": true, "hidden": true,
            "hiddenStatus": { "waitingForDevices": true, "waitingFor": ["Old laptop", "Pixel 7"], "weakerDeniability": false, "entries": 1, "opaqueRows": 64 }
        })
        main.reloadStatus()
        const loads = fake.count("loadDevices")
        openHiddenSpaces()
        verify(!named("hiddenCreate").visible && !named("hiddenNewPassword").visible, "a space is created from the ordinary vault")
        compare(named("hiddenIntro").text, "You are in this hidden space. Enter its password to delete it. To create another hidden space, unlock the ordinary vault with your master password.")
        compare(named("hiddenWarning").text, "Update these devices to change this hidden space: Old laptop, Pixel 7. If one is no longer in use, open Tessera with the master password and remove it in Devices.")
        compare(fake.count("loadDevices"), loads, "the hidden space screen does not look at the devices")
        verify(named("hiddenDeletePasswordField").activeFocus, "the password field is focused")
        compare(named("hiddenDelete").text, "Delete this hidden space")
    }

    function test_both_private_warnings_show_when_both_apply() {
        fake.info = Object.assign({}, fake.info, {
            "vault": true, "unlocked": true, "hidden": true,
            "hiddenStatus": { "waitingForDevices": true, "weakerDeniability": true, "entries": 80, "opaqueRows": 64 }
        })
        main.reloadStatus()
        main.selectSection("passwords")
        settle()
        compare(named("listHiddenWarning").text, "Update your other devices to change this hidden space.\nThis hidden space is getting large. Someone who studies your vault could suspect it is there.")
        openHiddenSpaces()
        compare(named("hiddenWarning").text, named("listHiddenWarning").text)
    }

    function test_holding_space_or_enter_on_the_focused_settings_title_opens_hidden_spaces_quietly() {
        main.selectSection("settings")
        settle()
        const title = named("settingsTitle")
        verify(title.activeFocusOnTab, "the title is reachable with Tab")
        title.forceActiveFocus()
        keyPress(Qt.Key_Space)
        wait(200)
        keyRelease(Qt.Key_Space)
        wait(700)
        verify(!named("hiddenSpacesView").visible, "a short press does nothing")
        keyPress(Qt.Key_Return)
        tryVerify(() => named("hiddenSpacesView").visible, 3000, "holding Enter opens Hidden spaces")
        keyRelease(Qt.Key_Return)
        verify(named("hiddenNewPasswordField").activeFocus)
    }

    function test_escape_while_creating_keeps_the_screen_and_shows_the_answer() {
        openHiddenSpaces()
        named("hiddenNewPassword").field.text = "quiet hidden"
        named("hiddenRepeatPassword").field.text = "quiet hidden"
        press("hiddenCreate")
        keyClick(Qt.Key_Escape)
        settle()
        verify(named("hiddenSpacesView").visible, "Escape waits for the running create")
        fake.hiddenSpaceFinished(false, "That password is already used by another hidden space")
        settle()
        compare(named("hiddenCreateError").text, "That password is already used by another hidden space")
        keyClick(Qt.Key_Escape)
        settle()
        verify(!named("hiddenSpacesView").visible)
    }

    function test_inside_a_hidden_space_master_password_actions_explain_why_they_are_off_and_hidden_fields_use_its_password() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true, "hidden": true, "hiddenStatus": null })
        main.reloadStatus()
        main.selectSection("settings")
        settle()
        verify(!named("changePasswordButton").enabled, "the master password cannot change from a hidden space")
        compare(named("changePasswordButton").subtitle, "Open the vault with the master password to change it")
        main.selectSection("devices")
        settle()
        verify(!named("addDeviceButton").enabled)
        verify(named("addDeviceReason").visible)
        compare(named("addDeviceReason").text, "Open the vault with the master password to add a device")
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        verify(view.hiddenSpace)
        compare(findChild(main, "importPreviewQuickText").text, "Enter this space's password to show hidden fields", "inside a hidden space its own password shows hidden fields")
        compare(findChild(main, "importPreviewCheckPassword").label, "Password")
        fake.info = Object.assign({}, fake.info, { "hidden": false })
        main.reloadStatus()
        settle()
        compare(findChild(main, "importPreviewQuickText").text, "Enter the master password to show hidden fields")
        main.selectSection("settings")
        settle()
        verify(named("changePasswordButton").enabled)
        verify(!named("addDeviceReason").visible)
    }

    function centerOf(name) {
        const node = named(name)
        const point = node.mapToItem(main.contentItem, 0, 0)
        return { "x": point.x + node.width / 2, "y": point.y + node.height / 2, "width": node.width, "height": node.height }
    }

    function test_opening_an_entry_from_the_quick_window_selects_it_in_the_main_window() {
        main.showEntry("/Work/GitHub")
        settle()
        compare(main.section, "passwords")
        compare(main.selectedPath, "/Work/GitHub")
    }

    function test_editor_values_for_another_entry_do_not_replace_the_open_editor() {
        main.selectEntry("/Work/GitHub")
        settle()
        main.startEdit()
        settle()
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "secret", "urls": "", "notes": "", "totp": "" }, "snap", [])
        settle()
        compare(main.pendingEditorPath, "/Work/GitHub")
        main.setEditorValues("/Work/GitLab", { "username": "other", "password": "other", "urls": "", "notes": "", "totp": "" }, "snap", [])
        settle()
        compare(main.pendingEditorPath, "/Work/GitHub")
        main.cancelEditor()
    }

    function test_escape_in_the_editor_asks_before_throwing_edits_away() {
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        main.startEdit()
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "secret", "urls": "", "notes": "", "totp": "" }, "snap", [])
        settle()
        const username = named("entryUsernameField")
        username.forceActiveFocus()
        keyClick(Qt.Key_Escape)
        settle()
        verify(!main.editing, "an untouched editor closes at once")
        main.startEdit()
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "secret", "urls": "", "notes": "", "totp": "" }, "snap", [])
        settle()
        named("entryUsernameField").text = "changed"
        named("entryUsernameField").forceActiveFocus()
        keyClick(Qt.Key_Escape)
        settle()
        verify(main.editing, "Escape alone never drops an edit")
        tryVerify(() => effectivelyVisible(named("discardKeepEditing")), 3000)
        press("discardKeepEditing")
        settle()
        verify(main.editing)
        compare(named("entryUsernameField").text, "changed", "keep editing keeps what was typed")
        press("laterButton")
        settle()
        press("discardAccept")
        settle()
        verify(!main.editing)
    }

    function test_a_new_entry_starts_without_the_last_entrys_icon() {
        main.setWebsiteIcon("github.com", "data:image/png;base64,AAAA", 3)
        main.entries = main.entries.map(entry => entry.path === "/Work/GitHub" ? Object.assign({}, entry, { "icon": "data:image/png;base64,AAAA" }) : entry)
        main.selectEntry("/Work/GitHub")
        settle()
        main.startNew("")
        main.setEditorValues("", { "username": "", "password": "", "urls": "", "notes": "", "totp": "" }, "", [])
        settle()
        compare(named("mainEditor").iconSource, "")
        main.cancelEditor()
    }

    function test_invalid_card_values_warn_at_the_field_and_never_block_saving() {
        main.startNew("")
        main.setEditorValues("", {}, "", [])
        settle()
        named("mainEditor").chooseKind("card")
        named("entryTitleField").text = "Visa"
        settle()
        const save = named("saveEntryButton")
        verify(save.enabled)
        named("entryCardNumberField").text = "12ab34"
        settle()
        verify(save.enabled, "a warning does not block saving")
        verify(effectivelyVisible(named("entryNumberProblem")), "the reason is shown at the field")
        compare(named("entryNumberProblem").text, "Card numbers contain only digits.")
        named("entryCardNumberField").text = "4111 1111 1111 1111"
        named("entryCardExpiryField").text = "13/99"
        settle()
        verify(save.enabled)
        verify(effectivelyVisible(named("entryExpiryProblem")))
        compare(named("entryExpiryProblem").text, "Enter the month and year, for example 08/29.")
        named("entryCardExpiryField").text = "08/29"
        named("entryUrlField").text = "https://"
        settle()
        verify(save.enabled)
        verify(effectivelyVisible(named("entryWebsiteProblem")))
        compare(named("entryWebsiteProblem").text, "A website address needs a name, for example github.com.")
        named("entryUrlField").text = "my bank"
        settle()
        compare(named("entryWebsiteProblem").text, "A website cannot contain spaces.")
        named("entryTitleField").forceActiveFocus()
        fake.calls = []
        keyClick(Qt.Key_Return, Qt.ControlModifier)
        settle()
        verify(fake.last("saveEntryFrom") !== null, "Ctrl+Enter still saves with the warning shown")
        verify(fake.last("saveEntryFrom")[2].indexOf("\"card.number\":\"4111 1111 1111 1111\"") >= 0)
        main.cancelEditor()
    }

    function test_an_old_card_with_odd_values_can_still_be_edited() {
        const card = { "title": "Old card", "url": "my bank", "username": "", "group": "", "path": "/Old card", "kind": "card", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "card" }
        main.setEntries(entries().concat([card]), ["Work", "Personal"])
        main.selectEntry("/Old card")
        settle()
        main.startEdit()
        main.setEditorValues("/Old card", { "card.holder": "J Doe", "card.number": "1234", "card.expiry": "08/29", "card.cvv": "", "card.pin": "", "urls": "my bank", "notes": "", "totp": "" }, "snap", [])
        settle()
        verify(effectivelyVisible(named("entryNumberProblem")), "the stored number is named as a warning")
        verify(effectivelyVisible(named("entryWebsiteProblem")), "the stored website is named as a warning")
        named("entryTitleField").text = "Old card fixed"
        settle()
        const save = named("saveEntryButton")
        verify(save.enabled, "the old entry stays editable")
        fake.calls = []
        click(save)
        settle()
        compare(fake.last("saveEntryFrom")[1], "main")
        verify(JSON.parse(fake.last("saveEntryFrom")[2]).title === "Old card fixed")
        main.cancelEditor()
    }

    function test_the_one_time_code_counts_down_and_refreshes_itself() {
        main.selectEntry("/Work/GitHub")
        main.detailsEntry = Object.assign({}, main.detailsEntry, { "hasTotp": true, "totpPeriod": 30 })
        verify(!effectivelyVisible(named("mainDetails")), "nothing of the entry is drawn before its values arrive")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "482913", Date.now() / 1000 + 60)
        settle()
        verify(effectivelyVisible(named("mainDetails")))
        compare(named("detailsTotpCode").text, "482 913", "the code is there in the first frame")
        const seconds = named("totpSeconds")
        const first = Number(seconds.text)
        verify(first >= 55 && first <= 60, "seconds: " + seconds.text)
        tryVerify(() => Number(seconds.text) < first, 2500, "the countdown ticks")
        fake.calls = []
        main.detailsExpires = Date.now() / 1000 - 1
        tryVerify(() => named("detailsTotpCode").text === "··· ···", 2000, "an expired code is never shown")
        tryVerify(() => fake.last("loadDetails") !== null, 2000, "an expired code asks for the next one")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "551204", Date.now() / 1000 + 30)
        settle()
        compare(named("detailsTotpCode").text, "551 204")
        verify(Number(named("totpSeconds").text) > 25)
    }

    function test_a_mutation_refreshes_the_open_entry_details() {
        main.selectEntry("/Work/GitHub")
        settle()
        fake.calls = []
        main.mutationFinished("Version restored")
        settle()
        compare(fake.last("loadDetails"), ["loadDetails", "/Work/GitHub"])
        compare(main.messageText, "Version restored")
    }

    function test_section_stays_in_step_with_the_backend_after_a_sidebar_click() {
        main.section = "devices"
        settle()
        fake.mainSection = "settings"
        settle()
        compare(main.section, "settings")
        verify(named("settingsView") !== null && effectivelyVisible(named("settingsView")))
    }

    function test_welcome_and_onboarding_are_centered_with_consistent_widths() {
        main.width = 980
        main.height = 660
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        main.welcomeMode = "choices"
        settle()
        verify(named("welcomeMark").visible)
        compare(named("welcomeTitle").text, "Tessera")
        verify(named("welcomeSubtitle").height + 0.5 >= named("welcomeSubtitle").contentHeight)
        const choices = centerOf("welcomeChoices")
        verify(Math.abs(choices.x - main.width / 2) <= 1.5, "welcome is centered horizontally")
        compare(named("welcomeChoices").width, 400, "the setup column has one constant width")
        compare(named("welcomeCreateButton").width, 400, "the main action spans the column")
        compare(named("welcomeImportButton").variant, "quiet")
        compare(named("welcomeJoinButton").text, "I already use Tessera on another device")
        press("welcomeImportButton")
        settle()
        const form = centerOf("welcomeCreate")
        verify(Math.abs(form.x - main.width / 2) <= 1.5, "the create form is centered horizontally")
        compare(named("welcomeCreate").width, 400)
        compare(named("createTitle").text, "First a master password, then the import")
        main.welcomeMode = "choices"
        main.welcomeImport = false
        settle()

        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        fake.finishOnboarding()
        wait(60)
        verify(!named("sidebar").visible, "the onboarding import hides the sidebar")
        const view = named("mainImportExport")
        verify(view.onboarding)
        verify(view.width <= 420.5, "the onboarding column uses the shared width")
        const column = centerOf("mainImportExport")
        verify(Math.abs(column.x - main.width / 2) <= 1.5, "the onboarding column is centered horizontally")
        verify(Math.abs(column.y - main.height / 2) <= 1.5, "the onboarding column is centered vertically")
        for (const button of ["importSourceTessera", "importSourceKeepass", "importSourceOnepassword", "importSourceBitwarden"]) {
            compare(named(button).width, view.width, "every source row has the column width")
        }
        press("importSourceKeepass")
        view.pickFile(fixture("keepassxc.xml"))
        view.openFailed("this file needs the password", "wrong-password")
        wait(40)
        verify(named("importFileName").visible)
        verify(named("importFileNameIcon").source.toString().indexOf("source-keepassxc.svg") >= 0, "the header shows the source logo")
        verify(named("chooseImportKeyFile").visible, "the key file is offered before a password fails")
        verify(!named("importKeyFileName").visible, "no key file status line")
        verify(!named("importIssueTitle").visible)
        compare(named("importPasswordLabel").mapToItem(main.contentItem, 0, 0).x, named("importPassword").parent.mapToItem(main.contentItem, 0, 0).x)
        verify(named("importPreviewButton").width < view.width - 20, "the primary action is sized to its content")
        compare(named("importPreviewButton").height, 34, "the primary action has the platform height")
        compare(named("importPreviewButton").text, "Continue")
        compare(named("importPreviewButton").variant, "primary")
        view.setPreview({ "format": "keepass-xml", "source": "keepassxc", "needsPassword": false, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] })
        wait(40)
        verify(named("importNextButton").width < view.width - 20, "the primary action is sized to its content")
        compare(named("importNextButton").variant, "primary")
        press("importNextButton")
        main.setImportReport({ "activity": "a", "added": 19, "groups": 4, "weak": 0, "reused": 0, "replaced": 0, "copied": 0, "updated": 0, "duplicates": 0, "renamed": 0, "skipped": [] })
        wait(40)
        compare(named("importSummaryText").text, "19 entries imported")
        compare(named("importGroupsText").text, "4 groups")
        compare(named("importDoneButton").text, "Done")
        verify(named("importDoneButton").width < view.width - 20, "Done is not a giant full-width bar")
        compare(named("importDoneButton").variant, "primary")
        verify(!named("openHealth").visible)
        verify(!named("importHealthCounts").visible)
        press("importDoneButton")
        settle()
        verify(named("sidebar").visible)
        compare(main.section, "passwords")
    }

    function test_done_screen_shows_health_link_only_with_findings() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.welcomeMode = "choices"
        main.welcomeImport = true
        main.section = "importExport"
        named("mainImportExport").startOnboarding()
        settle()
        const view = named("mainImportExport")
        main.setImportReport({ "activity": "a", "added": 3, "groups": 1, "weak": 3, "reused": 1, "replaced": 0, "copied": 0, "updated": 0, "skipped": [] })
        settle()
        verify(named("openHealth").visible)
        verify(named("importHealthCounts").visible)
        compare(named("importHealthCounts").text, "3 weak passwords · 1 reused password")
        compare(named("openHealth").text, "Review")
        press("openHealth")
        settle()
        compare(main.section, "health")
        verify(fake.last("loadHealth") !== null)
        main.section = "importExport"
        view.startOnboarding()
        main.setImportReport({ "activity": "b", "added": 2, "groups": 1, "weak": 0, "reused": 2, "replaced": 0, "copied": 0, "updated": 0, "skipped": [] })
        settle()
        verify(named("openHealth").visible)
        compare(named("importHealthCounts").text, "2 reused passwords")
        compare(named("openHealth").text, "Review")
    }

    function fixture(name) {
        return decodeURIComponent(Qt.resolvedUrl("../../../core/tests/fixtures/" + name).toString().replace(/^file:\/\//, ""))
    }

    function test_welcome_import_flow_works_for_every_source_with_its_fixture() {
        const cases = [
            { "button": "importSourceTessera", "source": "tessera", "file": fixture("backup.tessera"), "password": "correct horse", "placement": "folders", "group": "",
                "preview": { "format": "tessera-backup", "source": "tessera", "needsPassword": true, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] } },
            { "button": "importSourceKeepass", "source": "keepass", "file": fixture("keepassxc.xml"), "password": "", "placement": "folders", "group": "KeePassXC",
                "preview": { "format": "keepass-xml", "source": "keepassxc", "needsPassword": false, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] } },
            { "button": "importSourceOnepassword", "source": "onepassword", "file": fixture("onepassword.1pux"), "password": "", "placement": "folders", "group": "1Password",
                "preview": { "format": "1password 1pux", "source": "1password", "needsPassword": false, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] } },
            { "button": "importSourceBitwarden", "source": "bitwarden", "file": fixture("bitwarden.json"), "password": "", "placement": "folders", "group": "Bitwarden",
                "preview": { "format": "bitwarden json", "source": "bitwarden", "needsPassword": false, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] } }
        ]
        for (const item of cases) {
            fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
            main.reloadStatus()
            main.welcomeMode = "choices"
            main.welcomeImport = false
            settle()
            verify(named("welcome").visible)
            press("welcomeImportButton")
            named("createPassword").field.text = "correct horse"
            named("createRepeat").field.text = "correct horse"
                press("createSubmit")
            compare(fake.last("initVault"), ["initVault", "correct horse", "correct horse", "", true, "", ""])
            fake.finishOnboarding()
            settle()
            const view = named("mainImportExport")
            verify(view.visible)
            compare(view.stage, "source")
            verify(named("importSourceTessera") !== null)
            verify(named("importSourceKeepass") !== null)
            verify(named("importSourceOnepassword") !== null)
            verify(named("importSourceBitwarden") !== null)
            press(item.button)
            compare(view.source, item.source)
            compare(view.stage, "pick")
            view.pickFile(item.file)
            if (item.source === "tessera") {
                compare(view.stage, "credentials")
                view.password = item.password
                press("importPreviewButton")
            } else {
                compare(view.stage, "pick")
            }
            compare(view.placement, "folders")
            compare(fake.last("previewImport"), ["previewImport", item.file, item.password, ""])
            main.setImportPreview(item.preview)
            settle()
            compare(view.stage, "preview")
            press("importNextButton")
            const request = fake.last("importFile")[6]
            verify(request > 0)
            compare(fake.last("importFile"), ["importFile", item.file, item.password, "", item.placement, item.group, request])
            const stage = view.stage
            main.setImportReport({ "activity": "overlay", "added": 9, "skipped": [] }, request + 1)
            main.importFailed("Wrong password", "wrong-password", request + 1)
            compare(view.stage, stage, "the overlay's import answer leaves the main window alone")
            main.setImportReport({ "activity": "a", "added": 1, "groups": 2, "weak": 0, "reused": 0, "replaced": 0, "copied": 0, "updated": 0, "skipped": [] }, request)
            settle()
            compare(view.stage, "summary")
            compare(named("importSummaryText").text, "1 entry imported")
            compare(named("importGroupsText").text, "2 groups")
            press("importDoneButton")
            settle()
            compare(view.stage, "home")
            compare(main.section, "passwords")
        }
    }

    function test_passwords_show_groups_in_vault_order_and_entries() {
        main.setEntries(entries(), ["Zeta", "Work", "Personal"])
        settle()
        verify(named("passwordsView").visible)
        const list = named("mainEntryList")
        compare(list.count, 3)
        const strip = named("mainGroupStrip")
        compare(strip.model[1].label, "Zeta  0")
        compare(strip.model[2].label, "Work  2")
        compare(strip.model[3].label, "Personal  1")
    }

    function test_moving_one_entry_to_the_trash_needs_no_confirmation() {
        main.selectEntry("/Work/GitHub")
        settle()
        main.deleteSelected()
        compare(fake.last("deleteEntries"), ["deleteEntries", "[\"/Work/GitHub\"]"])
        verify(item("Move this entry to the trash?") === null, "a single entry moves to the trash without a confirmation")
    }

    function test_selecting_entries_multi_select_and_moving_to_trash_offers_undo() {
        settle()
        const github = named("entryRow:GitHub")
        const gitlab = named("entryRow:GitLab")
        verify(github !== null && gitlab !== null)
        mouseClick(github, 20, 20)
        compare(fake.last("loadDetails"), ["loadDetails", "/Work/GitHub"])
        mouseClick(github, 20, 20, Qt.LeftButton, Qt.ControlModifier)
        mouseClick(gitlab, 20, 20, Qt.LeftButton, Qt.ControlModifier)
        compare(named("selectionBar").visible, true)
        compare(named("selectionCount").text, "2 selected")
        main.deleteSelected()
        verify(fake.last("deleteEntries") === null, "nothing is deleted before the confirmation")
        verify(item("Move 2 entries to the trash?") !== null, "the trash confirmation asks first")
        press("deleteConfirmAccept")
        compare(fake.last("deleteEntries"), ["deleteEntries", "[\"/Work/GitHub\",\"/Work/GitLab\"]"])
        compare(main.selectedPaths.length, 0)
        compare(named("selectionBar").visible, false)
    }

    function test_selection_moves_to_a_chosen_group_from_the_header() {
        main.selectedPath = "/Work/GitHub"
        main.selectedPaths = ["/Work/GitHub", "/Work/GitLab"]
        settle()
        const bar = named("selectionBar")
        for (const controlName of ["selectionCount", "selectionSelectAll", "selectionMove", "selectionTrash", "selectionClear"]) {
            const control = named(controlName)
            verify(effectivelyVisible(control), controlName + " is visible")
            verify(control.mapToItem(bar, control.width, 0).x <= bar.width + 0.5, controlName + " stays inside the selection bar")
        }
        press("selectionMove")
        settle()
        const target = findChild(main, "selectionMoveGroup:Personal")
        verify(target !== null, "the move menu lists the groups")
        verify(findChild(main, "selectionMoveGroup:Work") === null, "the group the entries are already in is left out")
        verify(findChild(main, "selectionMoveGeneral").visible, "General is still offered")
        target.triggered()
        wait(0)
        const moved = fake.last("moveEntries")
        compare(moved[3], "Personal")
        const selectionMoves = JSON.parse(moved[1])
        compare(selectionMoves.length, 2)
        verify(selectionMoves.every(move => move.group === "Personal"), JSON.stringify(selectionMoves))
        compare(JSON.parse(moved[2]).length, 2)
        compare(main.selectedPaths.length, 0)
    }

    function test_selection_moves_into_a_new_group_named_in_the_dialog() {
        main.selectedPath = "/Work/GitHub"
        main.selectedPaths = ["/Work/GitHub", "/Work/GitLab"]
        settle()
        press("selectionMove")
        settle()
        const item = findChild(main, "selectionMoveNewGroup")
        verify(item !== null && item.visible, "the move menu offers a new group")
        item.triggered()
        const dialog = findChild(main, "groupNameDialog")
        tryVerify(() => dialog.opened, 3000, "the name dialog opens")
        tryVerify(() => named("groupDialogField").field.activeFocus, 3000, "the name field has the focus")
        typeText("Travel")
        keyClick(Qt.Key_Return)
        tryVerify(() => !dialog.opened, 3000, "Enter creates and closes")
        const call = fake.last("createGroupAndMove")
        verify(call !== null, "the group is created and the entries moved in one step")
        compare(call[1], "Travel")
        const moves = JSON.parse(call[2])
        compare(moves.length, 2)
        verify(moves.every(move => move.group === "Travel"), JSON.stringify(moves))
        compare(JSON.parse(call[3]).map(entry => entry.group), ["Work", "Work"])
        compare(main.selectedPaths.length, 0)
        main.createGroupFromMenu()
        tryVerify(() => dialog.opened, 3000, "a plain New group opens the dialog again")
        typeText("Solo")
        keyClick(Qt.Key_Return)
        compare(fake.last("createGroup"), ["createGroup", "Solo"], "a plain New group only creates")
    }

    function test_selection_new_group_cancel_keeps_the_selection() {
        main.selectedPath = "/Work/GitHub"
        main.selectedPaths = ["/Work/GitHub", "/Work/GitLab"]
        settle()
        main.createGroupFromMenu(true)
        const dialog = findChild(main, "groupNameDialog")
        tryVerify(() => dialog.opened, 3000, "the name dialog opens")
        keyClick(Qt.Key_Escape)
        tryVerify(() => !dialog.opened, 3000, "Escape closes")
        compare(main.selectedPaths.length, 2, "the selection is kept")
        compare(fake.last("createGroupAndMove"), null)
    }

    function test_selection_leaves_out_general_when_every_entry_is_already_there() {
        main.setEntries([
            { "title": "Draft", "url": "", "username": "", "group": "", "path": "/Draft", "kind": "note", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" }
        ], ["Work", "Personal"])
        main.selectedPath = "/Draft"
        main.selectedPaths = ["/Draft"]
        settle()
        press("selectionMove")
        settle()
        verify(findChild(main, "selectionMoveGeneral").visible === false, "General is left out when every entry is already there")
        verify(findChild(main, "selectionMoveGroup:Work") !== null, "the other groups are offered")
    }

    function test_group_delete_dialog_asks_where_the_entries_go() {
        main.currentGroup = "Work"
        main.deleteGroupFromMenu("Work")
        settle()
        compare(named("groupDeleteTitle").text, "Delete the group “Work”?")
        compare(named("groupDeleteCount").text, "It has 2 entries.")
        verify(named("groupDeleteTarget:Personal") !== null, "the other groups are offered")
        press("groupDeleteTarget:Personal")
        press("groupDeleteConfirm")
        compare(fake.last("deleteGroup"), ["deleteGroup", "Work", "{\"kind\":\"group\",\"name\":\"Personal\"}"])
        main.deleteGroupFromMenu("Work")
        settle()
        press("groupDeleteTrash")
        press("groupDeleteConfirm")
        compare(fake.last("deleteGroup"), ["deleteGroup", "Work", "{\"kind\":\"trash\"}"])
        main.deleteGroupFromMenu("Work")
        settle()
        press("groupDeleteCancel")
        compare(fake.count("deleteGroup"), 2)
    }

    function test_import_review_rows_open_a_preview_with_hidden_fields() {
        main.section = "importExport"
        settle()
        const rows = [
            { "key": "k1", "title": "Shop", "username": "me", "status": { "kind": "conflict", "existing_id": "e1" }, "in_recycle_bin": false, "changed_fields": ["password"] },
            { "key": "k2", "title": "New one", "username": "you", "status": { "kind": "new" }, "in_recycle_bin": false, "changed_fields": [] },
            { "key": "k3", "title": "Old", "username": "", "status": { "kind": "copy", "existing_id": "e2" }, "in_recycle_bin": false, "changed_fields": [] },
            { "key": "k4", "title": "Gone", "username": "", "status": { "kind": "copy", "existing_id": "e3" }, "in_recycle_bin": true, "changed_fields": [] }
        ]
        main.setImportPreview({ "total": 4, "added": 1, "replaced": 0, "copied": 2, "updated": 0, "skipped": [], "rows": rows, "groups": 0, "health": {} })
        main.importSources = [{ "id": "tessera", "origin": "file", "path": "", "logo": "tessera" }]
        settle()
        const view = named("mainImportExport")
        compare(named("importPreviewConflicts").text, "Conflicts · 1")
        compare(named("importPreviewNew").text, "New entries · 1")
        compare(named("importPreviewAlready").text, "Already in Tessera · 1")
        press("importPreviewRow:k1")
        compare(fake.last("previewImportRow")[4], "k1")
        answerImportRow({
            "key": "k1", "title": "Shop", "status": { "kind": "conflict", "existing_id": "e1" },
            "fields": [
                { "name": "username", "value": "me", "protected": false, "shown": "me", "masked": "me" },
                { "name": "password", "value": "fresh-secret", "protected": true, "shown": "fresh-secret", "masked": "••••••" }
            ],
            "existing": {
                "id": "e1", "title": "Shop", "fields": [
                    { "name": "username", "value": "me", "protected": false, "shown": "me", "masked": "me" },
                    { "name": "password", "value": "old-secret", "protected": true, "shown": "old-secret", "masked": "••••••" }
                ]
            },
            "history": [{ "at": 1700000000000, "fields": [{ "name": "password", "value": "older-secret", "protected": true, "shown": "older-secret", "masked": "••••••" }] }]
        })
        settle()
        verify(named("importPreviewTitle") !== null && named("importPreviewTitle").visible, "the row preview opens")
        compare(named("importPreviewTitle").text, "Shop")
        compare(named("importPreviewStatus").text, "Conflicts with “Shop”")
        compare(named("importPreviewFile:password").text, "••••••")
        compare(named("importPreviewExisting:password").text, "••••••")
        compare(named("importPreviewHistory").text, "History · 1")
        compare(named("importPreviewVersionField:password").text, "••••••")
        press("importPreviewShow")
        settle()
        verify(named("importPreviewCheckPassword") !== null, "the quick check asks for the master password")
        named("importPreviewCheckPassword").text = "horse battery"
        press("importPreviewCheckConfirm")
        compare(fake.last("verifyPassword"), ["verifyPassword", "horse battery"])
        fake.answerPassword(false, "Wrong password")
        settle()
        verify(named("importPreviewCheckError").visible)
        compare(named("importPreviewFile:password").text, "••••••")
        named("importPreviewCheckPassword").text = "horse battery"
        press("importPreviewCheckConfirm")
        fake.answerPassword(true, "")
        settle()
        compare(named("importPreviewFile:password").text, "fresh-secret")
        // compare(named("importPreviewExisting:password").text, "old-secret")
        compare(named("importPreviewVersionField:password").text, "older-secret")
        press("importPreviewClose")
        settle()
        verify(named("importPreviewTitle") === null || !named("importPreviewTitle").visible)
        press("importPreviewRow:k2")
        answerImportRow({
            "key": "k2", "title": "New one", "status": { "kind": "new" },
            "fields": [{ "name": "username", "value": "you", "protected": false, "shown": "you", "masked": "you" }],
            "history": []
        })
        settle()
        compare(named("importPreviewStatus").text, "New entry")
        compare(named("importPreviewField:username").text, "you")
        verify(named("importPreviewShow") === null || !named("importPreviewShow").visible, "nothing is hidden in a new entry")
        press("importPreviewClose")
    }

    function test_choosing_entries_for_a_group_shows_the_delta_and_moves_in_one_request() {
        settle()
        main.chooseEntriesFor("Work")
        settle()
        const dialog = findChild(main, "chooseEntriesDialog")
        verify(dialog.visible)
        compare(main.chooseDelta(), { "added": 0, "removed": 0 })
        verify(!named("chooseSave").enabled)
        main.chooseToggled("/Work/GitHub")
        main.chooseToggled("/Personal/Mail")
        compare(main.chooseDelta(), { "added": 1, "removed": 1 })
        compare(named("chooseSave").text, "Save · +1 −1")
        verify(named("chooseSave").enabled)
        press("chooseSave")
        const moved = fake.last("moveEntries")
        verify(moved !== null)
        const moves = JSON.parse(moved[1])
        const previous = JSON.parse(moved[2])
        compare(moves.length, 2)
        compare(previous.length, 2)
        compare(moves.find(move => move.id === "/Work/GitHub").group, null, "an unticked entry goes back to General")
        compare(moves.find(move => move.id === "/Personal/Mail").group, "Work", "a ticked entry moves to the chosen group")
        verify(!dialog.visible)
    }

    function test_settings_groups_persist_every_choice() {
        settle()
        main.selectSection("settings")
        settle()
        verify(named("settingsView").visible)
        press("lockAfter:240")
        compare(fake.last("setLockAfter"), ["setLockAfter", 240])
        press("clipboard:60")
        compare(fake.last("setClipboardSeconds"), ["setClipboardSeconds", 60])
        press("autostartToggle")
        compare(fake.last("setAutostart"), ["setAutostart", true])
        const picker = named("languagePicker")
        verify(picker !== null, "the language row opens a menu")
        compare(picker.value, "System default")
        press("languagePicker")
        settle()
        tryVerify(() => findChild(main, "language:ru") !== null, 1000, "the language menu lists Russian")
        const ruItem = findChild(main, "language:ru")
        ruItem.triggered()
        wait(0)
        compare(fake.last("setLanguage"), ["setLanguage", "ru"])
        press("websiteIconsToggle")
        compare(fake.last("setWebsiteIcons"), ["setWebsiteIcons", false])
        press("lockOnScreenLockToggle")
        compare(fake.last("setLockOnScreenLock"), ["setLockOnScreenLock", false])
        press("generatorStyle:words")
        compare(fake.last("setGenerator"), ["setGenerator", "words", 4])
        press("settingsQuit")
        verify(fake.last("quitApp") !== null)
    }

    function test_a_settings_switch_left_behind_on_another_page_ignores_the_keyboard() {
        main.handleScreen("listen", { "enabled": false, "managed": false, "address": "", "port": 7700 })
        const switches = { "autostartToggle": "setAutostart", "trayIconToggle": "setTrayIcon", "lockOnScreenLockToggle": "setLockOnScreenLock", "websiteIconsToggle": "setWebsiteIcons", "listenToggle": "setListen" }
        for (const name in switches) {
            main.selectSection("settings")
            settle()
            const toggle = named(name)
            verify(toggle !== null && toggle.visible, name)
            toggle.forceActiveFocus()
            verify(toggle.activeFocus, name)
            const before = fake.count(switches[name])
            main.selectSection("passwords")
            settle()
            verify(!toggle.activeFocus, name + " gives the keyboard up when its page hides")
            keyClick(Qt.Key_Space)
            keyClick(Qt.Key_Return)
            settle()
            compare(fake.count(switches[name]), before, name + " does not change behind the user's back")
            keyClick(Qt.Key_Tab)
            verify(main.activeFocusItem && effectivelyVisible(main.activeFocusItem) && main.activeFocusItem.objectName !== "focusHome", "Tab goes on from there: " + main.activeFocusItem)
            main.selectSection("settings")
            settle()
            toggle.forceActiveFocus()
            keyClick(Qt.Key_Space)
            settle()
            compare(fake.count(switches[name]), before + 1, name + " still answers Space while it is shown")
            compare(fake.last(switches[name])[1], name === "listenToggle" ? !main.listen.enabled : toggle.checked, name + " asks for the flipped value")
        }
    }

    function test_a_control_hidden_inside_an_open_dialog_keeps_the_keyboard_in_the_dialog() {
        main.openAddDevice()
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
        settle()
        const scan = named("addDeviceUseLink")
        tryVerify(() => scan.visible && scan.enabled, 3000)
        scan.forceActiveFocus()
        verify(scan.activeFocus)
        main.handleScreen("guest", { "fingerprint": "new", "name": "Laptop", "kind": "desktop", "known": false, "state": "asking", "reached": null })
        settle()
        verify(!scan.visible)
        verify(main.activeFocusItem !== null && main.activeFocusItem.objectName !== "focusHome", "the keyboard stays in the dialog: " + main.activeFocusItem)
        verify(main.activeFocusItem.visible, "the focus is on something visible: " + main.activeFocusItem)
    }

    function test_settings_rows_share_one_style_and_fallback_actions_live_in_the_change_flow() {
        settle()
        main.selectSection("settings")
        settle()
        const quit = named("settingsQuit")
        const change = named("changePasswordButton")
        const backup = named("tool:importExport")
        verify(quit && change && backup, "all action rows exist")
        compare(quit.height, named("languagePicker").height, "action rows with one line share one height")
        compare(change.height, backup.height, "action rows with two lines share one height")
        verify(change.height >= quit.height, "two lines keep their room: " + change.height + " " + quit.height)
        compare(quit.width, change.width, "action rows share one width")
        compare(quit.trailing, "", "Quit Tessera is an action, not navigation")
        compare(change.iconName, "lock", "Change master password uses a lock")
        compare(backup.iconName, "transfer", "Import and export keeps its icon")
        compare(named("languagePicker").value, "System default")
        verify(named("shortcutChange").visible)
        verify(!named("shortcutRemove").visible)
        verify(!named("shortcutConfigure").visible, "a portal without shortcut settings offers none")
        fake.prefs = Object.assign({}, fake.prefs, { "shortcutConfigurable": true })
        fake.commit()
        main.reloadSettings()
        settle()
        verify(named("shortcutConfigure").visible)
        press("shortcutConfigure")
        compare(fake.last("configureShortcut"), ["configureShortcut"])
        press("shortcutChange")
        settle()
        verify(named("shortcutRemove").visible)
        verify(!named("shortcutConfigure").visible, "recording shows only its own actions")
        press("shortcutCancel")
        verify(!main.recordingShortcut)
        verify(!named("shortcutRemove").visible)
        verify(named("shortcutChange").visible)
    }

    function shownKeys(text) {
        return text.replace(/Super\+(Shift\+|Ctrl\+)?P/, keys => Shown.combination(keys))
    }

    function test_every_shortcut_state_is_one_readable_sentence_with_the_right_action() {
        main.selectSection("settings")
        const show = (changes) => {
            fake.prefs = Object.assign({}, fake.prefs, { "shortcut": "Super+Shift+P", "shortcutManaged": false, "shortcutBackend": "portal", "shortcutConfigurable": true, "shortcutActive": "", "shortcutReason": "" }, changes)
            fake.commit()
            main.reloadSettings()
            settle()
            return named("shortcutValue").text
        }
        compare(show({ "shortcutState": "bound", "shortcutActive": "Super+Shift+P" }), shownKeys("Super+Shift+P"))
        verify(!named("shortcutRetry").visible)
        verify(named("shortcutConfigure").visible)
        compare(show({ "shortcutState": "pending" }), "Waiting for your answer in the desktop dialog…")
        verify(!named("shortcutChange").visible, "no second dialog while one waits")
        verify(!named("shortcutRetry").visible && !named("shortcutConfigure").visible)
        const reasons = {
            "declined": shownKeys("Super+Shift+P is off: the permission was declined"),
            "conflict": shownKeys("Super+Shift+P is off: another program uses it"),
            "unanswered": shownKeys("Super+Shift+P is off: the permission request was not answered"),
            "nokeys": shownKeys("Super+Shift+P is off: the desktop keeps this shortcut without keys"),
            "stopped": shownKeys("Super+Shift+P is off: the desktop stopped it"),
            "unasked": shownKeys("Super+Shift+P is not turned on yet"),
            "failed": shownKeys("Super+Shift+P is off: the desktop could not set it up")
        }
        for (const reason in reasons) {
            compare(show({ "shortcutState": "off", "shortcutReason": reason }), reasons[reason])
            verify(named("shortcutRetry").visible && named("shortcutConfigure").visible && named("shortcutChange").visible, reason)
            compare(named("shortcutRetry").text, reason === "unasked" ? "Turn on" : "Try again")
        }
        verify(!named("shortcutSuperHeld").visible)
        show({ "shortcutState": "bound", "shortcutReason": "", "shortcutLosesSuper": true })
        verify(named("shortcutSuperHeld").visible, "a shortcut that the menu of the desktop swallows is not praised")
        show({ "shortcutState": "off", "shortcutReason": "failed", "shortcutLosesSuper": false })
        press("shortcutRetry")
        compare(fake.last("setShortcut"), ["setShortcut", "Super+Shift+P"])
        compare(show({ "shortcutState": "manual", "shortcutBackend": "manual" }), shownKeys("Bind Super+Shift+P in your desktop settings"))
        verify(!named("shortcutRetry").visible, "without a shortcut service there is nothing to retry")
        compare(named("shortcutCommand").text, "tessera-desktop --quick")
        compare(show({ "shortcutState": "off", "shortcutReason": "conflict", "shortcutBackend": "system", "shortcutConfigurable": false }), shownKeys("Super+Shift+P is off: another program uses it"))
        verify(named("shortcutRetry").visible && !named("shortcutConfigure").visible)
    }

    function test_shortcuts_are_shown_the_way_the_computer_shows_them() {
        compare(Shown.hint("Esc / Ctrl+D", false), "Esc / Ctrl+D")
        compare(Shown.hint("Ctrl+Alt+1…5", true), "⌥⌘1…5")
        compare(Shown.hint("Journal (Ctrl+Shift+A)", true), "Journal (⇧⌘A)")
        compare(Shown.hint("Strg+Umschalt+A", true), "⇧⌘A")
        compare(Shown.hint("Ctrl+Enter", true), "⌘↩")
        compare(Shown.hint("Copy", true), "Copy")
        compare(Shown.combination("Super+Ctrl+P", true), "⌃⌘P")
        compare(Shown.combination("Super+Ctrl+P", false), Qt.platform.os === "windows" ? "Win+Ctrl+P" : "Super+Ctrl+P")
        compare(Shown.combination("", true), "")
        compare(Shown.recorded(true, false, false, true, false), "Super+Shift+")
        compare(Shown.recorded(true, false, false, true, true), "Ctrl+Shift+", "Qt calls the Control key of a Mac Meta")
        compare(Shown.recorded(false, true, true, false, true), "Super+Alt+")
    }

    function test_permissions_are_shown_only_where_the_system_has_them_and_follow_it() {
        main.selectSection("settings")
        settle()
        verify(!named("permissionsCard").visible, "Linux has no such list")
        main.selectSection("passwords")
        fake.granted = [{ "id": "accessibility", "state": "off" }, { "id": "notifications", "state": "unasked" }]
        main.selectSection("settings")
        settle()
        tryVerify(() => named("permissionsCard").visible)
        verify(!named("permission-notifications").visible, "a permission nobody asked for yet needs no button")
        named("permission-accessibility").clicked()
        compare(fake.last("openPermission"), ["openPermission", "accessibility"])
        fake.granted = [{ "id": "accessibility", "state": "granted" }, { "id": "notifications", "state": "denied" }]
        tryVerify(() => !named("permission-accessibility").visible, 4000, "a permission given in the system settings is noticed")
        verify(named("permission-notifications").visible)
        fake.granted = [{ "id": "accessibility", "state": "off" }, { "id": "notifications", "state": "denied" }]
        tryVerify(() => named("permission-accessibility").visible, 4000, "and so is one that was taken back")
        fake.granted = []
    }

    function test_recording_a_shortcut_never_keeps_the_keyboard() {
        main.selectSection("settings")
        settle()
        press("shortcutChange")
        verify(main.recordingShortcut)
        tryVerify(() => named("shortcutRecorder").activeFocus, 3000, "the recorder listens at once")
        keyClick(Qt.Key_Tab)
        verify(!named("shortcutRecorder").activeFocus, "Tab leaves the recorder for Remove and Cancel")
        verify(main.recordingShortcut)
        compare(fake.last("grabShortcutKeys"), ["grabShortcutKeys", true])
        main.selectSection("passwords")
        verify(!main.recordingShortcut, "leaving Settings ends the recording")
        compare(fake.last("grabShortcutKeys"), ["grabShortcutKeys", false])
        main.selectSection("settings")
        settle()
        press("shortcutChange")
        main.close()
        verify(!main.recordingShortcut, "hiding the window ends the recording")
        compare(fake.last("grabShortcutKeys"), ["grabShortcutKeys", false])
    }

    function test_the_shortcut_recorder_records_keeps_and_cancels() {
        settle()
        main.selectSection("settings")
        settle()
        compare(named("shortcutValue").text, shownKeys("Super+Shift+P"))
        verify(named("shortcutChange").visible)
        verify(!named("shortcutRemove").visible)
        press("shortcutChange")
        verify(main.recordingShortcut)
        verify(!named("shortcutChange").visible)
        verify(named("shortcutRemove").visible, "Remove lives inside the Change flow")
        verify(named("shortcutCancel").visible)
        settle()
        tryVerify(() => named("shortcutRecorder").activeFocus, 3000, "the recorder listens at once")
        keyClick(Qt.Key_W, Qt.ControlModifier)
        verify(main.visible, "the window's own shortcuts wait while a shortcut is recorded")
        keyClick(Qt.Key_P, Qt.ControlModifier | Qt.MetaModifier)
        compare(named("shortcutValue").text, shownKeys("Super+Ctrl+P"), "the recorder spells the logo key Super")
        keyClick(Qt.Key_P, Qt.ControlModifier)
        keyClick(Qt.Key_Enter)
        const kept = Qt.platform.os === "osx" ? "Super+P" : "Ctrl+P"
        compare(fake.last("setShortcut"), ["setShortcut", kept])
        verify(!main.recordingShortcut)
        fake.prefs = Object.assign({}, fake.prefs, { "shortcutState": "bound", "shortcutActive": "Ctrl+P" })
        fake.commit()
        main.reloadSettings()
        settle()
        verify(named("shortcutChange").visible)
        verify(!named("shortcutRemove").visible)
        press("shortcutChange")
        settle()
        tryVerify(() => named("shortcutRecorder").activeFocus, 3000, "the recorder listens at once")
        keyClick(Qt.Key_K, Qt.AltModifier)
        keyClick(Qt.Key_Escape)
        verify(!main.recordingShortcut)
        compare(fake.last("setShortcut"), ["setShortcut", kept], "escape keeps the old shortcut")
        press("shortcutChange")
        settle()
        press("shortcutRemove")
        compare(fake.last("setShortcut"), ["setShortcut", ""])
        verify(!main.recordingShortcut)
        fake.prefs = Object.assign({}, fake.prefs, { "shortcut": "Meta+Alt+K", "shortcutManaged": true, "shortcutState": "bound", "shortcutActive": "Meta+Alt+K" })
        fake.commit()
        main.selectSection("settings")
        settle()
        compare(named("shortcutValue").text, "Meta+Alt+K", "a configured shortcut shows its real state")
        verify(item(qsTranslate("MainWindow", "Set by your system configuration")) !== null, "and says where it comes from")
        verify(!named("shortcutChange").visible)
        verify(!named("shortcutRemove").visible)
        fake.prefs = Object.assign({}, fake.prefs, { "shortcutState": "off", "shortcutReason": "conflict", "shortcutActive": "" })
        fake.commit()
        settle()
        compare(named("shortcutValue").text, "Meta+Alt+K is off: another program uses it", "a configured shortcut that does not work says why")
        verify(named("shortcutRetry").visible)
        press("shortcutRetry")
        compare(fake.last("setShortcut"), ["setShortcut", "Meta+Alt+K"])
        fake.prefs = Object.assign({}, fake.prefs, { "shortcutState": "", "shortcutReason": "", "shortcutManaged": false })
        fake.commit()
    }

    function test_devices_add_a_device_with_a_qr_and_detect_it_joining() {
        fake.prefs = Object.assign({}, fake.prefs, { "shortcut": "Super+P", "shortcutManaged": false })
        fake.commit()
        main.selectSection("devices")
        settle()
        main.handleScreen("devices", [
            { "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true, "added": 1, "seen": 2000000000000, "addresses": ["10.0.0.2:7700"] },
            { "fingerprint": "phone1", "name": "Pixel 9", "kind": "mobile", "this": false, "added": 1, "seen": 1999990000000, "addresses": [] }
        ])
        settle()
        tryVerify(() => named("deviceRow:Desk") !== null, 3000, "the list shows this computer")
        tryVerify(() => named("deviceRow:Pixel 9") !== null, 3000, "the list shows the other device")
        press("addDeviceButton")
        verify(findChild(main, "addDeviceDialog").visible)
        verify(fake.last("loadListen") !== null)
        main.handleScreen("listen", { "enabled": false, "managed": false, "address": "", "port": 7700 })
        settle()
        compare(fake.last("setListen"), ["setListen", true, true], "opening the dialog lets the new device in for as long as it is open")
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
        settle()
        compare(fake.last("addDevice"), ["addDevice", ""])
        main.handleScreen("invite", { "link": "tessera://PAIR", "expires": 2000000060000 })
        settle()
        verify(named("addDeviceQr").visible)
        compare(named("addDeviceQr").width, named("addDeviceQr").height)
        verify(named("addDeviceQr").width > 100)
        press("addDeviceUseLink")
        press("copyPairingLink")
        const [, link, message, until] = fake.last("copyLink")
        compare(link, "tessera://PAIR")
        verify(Math.abs(until - Date.now() / 1000 - 300) < 5, "never longer than five minutes")
        verify(message.indexOf(new Date(until * 1000).toLocaleTimeString(Qt.locale(), Locale.ShortFormat)) > 0, message)
        press("addDeviceBack")
        press("cancelAddDevice")
        verify(!findChild(main, "addDeviceDialog").visible)
        compare(fake.last("setListen"), ["setListen", false, true], "cancelling releases only the listener it turned on")

        press("addDeviceButton")
        main.handleScreen("listen", { "enabled": false, "managed": false, "address": "", "port": 7700 })
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
        main.handleScreen("invite", { "link": "tessera://PAIR", "expires": 2000000060000 })
        main.handleScreen("devices", [
            { "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true, "added": 1, "seen": 2000000000000, "addresses": ["10.0.0.2:7700"] },
            { "fingerprint": "phone1", "name": "Pixel 9", "kind": "mobile", "this": false, "added": 1, "seen": 1999990000000, "addresses": [] },
            { "fingerprint": "phone2", "name": "Pixel 11", "kind": "mobile", "this": false, "added": 2, "seen": 2000000000000, "addresses": [] }
        ])
        settle()
        compare(named("addDeviceTitle").text, "Pixel 11 was added")
        compare(fake.last("setListen"), ["setListen", true, false], "a device that joined can come back to sync")
        press("cancelAddDevice")
        verify(!findChild(main, "addDeviceDialog").visible)
    }

    function guest(state, more) {
        main.handleScreen("guest", Object.assign({ "fingerprint": "new", "name": "Laptop", "kind": "desktop", "known": false, "state": state, "reached": null }, more || {}))
        settle()
    }

    function test_the_code_of_a_new_device_is_scanned_confirmed_once_and_followed() {
        main.selectSection("devices")
        settle()
        press("addDeviceButton")
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
        main.handleScreen("camera", { "present": true })
        settle()
        press("addDeviceScan")
        main.handleScreen("camera", { "code": "tessera://pair?host=1" })
        settle()
        verify(named("cameraProblem").text.indexOf("already has a vault") > 0)
        main.handleScreen("camera", { "code": "TESSERA://JOIN/AE" })
        settle()
        compare(fake.last("guestExpect"), ["guestExpect", "TESSERA://JOIN/AE"])
        guest("asking")
        compare(named("addDeviceTitle").text, "Add “Laptop” to your vault?")
        verify(named("guestText").text.indexOf("This computer gets a copy of everything") === 0)
        press("guestAllow")
        compare(fake.last("guestAnswer"), ["guestAnswer", true])
        guest("connecting", { "name": "", "obstacle": "no-network", "vpn": false })
        compare(named("addDeviceTitle").text, "This computer is not connected to a network")
        verify(!named("guestReasons").visible)
        guest("unreachable", { "name": "", "obstacle": "no-answer", "vpn": true })
        compare(named("addDeviceTitle").text, "The new device does not answer")
        verify(named("guestReasons").visible && named("guestReasons").children[0].text.indexOf("This computer uses a VPN") === 0, "what is known for sure comes first")
        guest("unreachable", { "name": "", "obstacle": "other-network", "vpn": true })
        verify(named("guestReasons").children[0].text.indexOf("another Wi-Fi") > 0)
        guest("lost")
        verify(named("guestText").text.indexOf("tries again by itself") > 0)
        guest("copying")
        compare(named("addDeviceTitle").text, "Copying your vault to Laptop…")
        guest("joined", { "reached": false })
        compare(named("addDeviceTitle").text, "Laptop was added")
        verify(named("guestBlocked").visible, "the firewall is a quiet second line")
        main.handleScreen("devices", [
            { "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true, "added": 1, "addresses": [] },
            { "fingerprint": "old", "name": "Laptop", "kind": "desktop", "this": false, "added": 2, "addresses": [] },
            { "fingerprint": "new", "name": "Laptop", "kind": "desktop", "this": false, "added": 3, "addresses": [], "twin": "old" }
        ])
        settle()
        verify(named("twinText").visible && named("twinText").text.indexOf("Is it the same device") > 0)
        compare(fake.last("removeDevice"), null, "nothing is removed by itself")
        press("twinRemove")
        compare(fake.last("removeDevice"), ["removeDevice", "old"])
        verify(named("twinText").text.indexOf("Is it the same device") > 0, "nothing is called removed before it is")
        verify(!named("twinRemove").enabled)
        main.lastError = "The vault is busy. Try again in a moment."
        settle()
        compare(named("twinProblem").text, "The vault is busy. Try again in a moment.")
        press("twinRemove")
        main.handleScreen("devices", main.devices.filter(device => device.fingerprint !== "old"))
        settle()
        compare(named("twinText").text, "The old entry “Laptop” was removed.")
        guest("taken")
        press("guestAgain")
        compare(fake.last("guestStop"), ["guestStop"])
        verify(named("addDeviceInstruction").visible)
        press("cancelAddDevice")
    }

    function test_a_blocked_computer_says_what_to_open_without_alarm() {
        main.selectSection("devices")
        settle()
        verify(!named("firewallNote").visible)
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "", "port": 7700, "firewall": { "system": "nixos", "command": "services.tessera.listen.enable = true;", "port": 7700 } })
        settle()
        verify(named("firewallNote").visible)
        compare(named("firewallCommand").text, "services.tessera.listen.enable = true;")
        press("firewallCopy")
        compare(fake.last("copyValue")[1], "services.tessera.listen.enable = true;")
        press("firewallDismiss")
        compare(fake.last("firewallSeen"), ["firewallSeen"])
    }

    function test_auto_lock_while_add_a_device_is_open_closes_it_with_a_message() {
        main.selectSection("devices")
        settle()
        press("addDeviceButton")
        main.handleScreen("listen", { "enabled": false, "managed": false, "address": "", "port": 7700 })
        settle()
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
        settle()
        verify(findChild(main, "addDeviceDialog").visible)
        main.clearSecrets()
        settle()
        verify(!findChild(main, "addDeviceDialog").visible, "the dialog closes when the vault locks")
        verify(main.messageText.indexOf("locked") >= 0, "the user is told why: " + main.messageText)
    }

    function test_a_temporary_listener_that_ends_closes_add_a_device_with_a_message() {
        main.selectSection("devices")
        settle()
        press("addDeviceButton")
        main.handleScreen("listen", { "enabled": false, "managed": false, "address": "", "port": 7700 })
        settle()
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
        settle()
        main.handleScreen("listen", { "enabled": false, "managed": false, "address": "", "port": 7700 })
        settle()
        verify(!findChild(main, "addDeviceDialog").visible, "the dialog closes when its listener ends")
        verify(main.messageText.indexOf("locked") >= 0, "the user is told why: " + main.messageText)
    }

    function test_master_password_forms_show_the_throttle_wait_and_disable_submit() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false })
        main.reloadStatus()
        settle()
        main.throttled = true
        main.throttleSeconds = 5
        main.throttleMessage = "Too many wrong passwords. Try again in 5 s"
        named("mainUnlockPassword").field.text = "master"
        settle()
        verify(!named("mainUnlockButton").enabled, "Unlock is disabled during the wait")
        verify(named("mainUnlockThrottle").visible)
        compare(named("mainUnlockThrottle").text, "Too many wrong passwords. Try again in 5 s")
        fake.info = Object.assign({}, fake.info, { "unlocked": true })
        main.reloadStatus()
        settle()
        main.selectSection("importExport")
        settle()
        press("exportTesseraButton")
        main.throttleSeconds = 5
        main.throttleMessage = "Too many wrong passwords. Try again in 5 s"
        settle()
        const view = named("mainImportExport")
        view.password = "master"
        settle()
        verify(!named("exportChooseButton").enabled, "Choose file and export is disabled during the wait")
        main.throttleSeconds = 0
        main.throttleMessage = ""
        main.throttled = false
        settle()
        verify(named("exportChooseButton").enabled)
    }

    function test_trash_restores_and_deletes_forever_with_confirmation() {
        main.selectSection("trash")
        settle()
        main.handleScreen("trash", [
            { "path": "/old/One", "title": "One", "trashed": 2000000000000 - 2 * 86400000 },
            { "path": "/old/Two", "title": "Two", "trashed": 2000000000000 - 86400000 }
        ])
        settle()
        verify(named("trashRow:One") !== null)
        tryVerify(() => named("restoreTrash:One") !== null, 3000, "the first row offers Restore")
        tryVerify(() => named("purgeTrash:Two") !== null, 3000, "the second row offers Delete forever")
        compare(named("restoreTrash:One").iconName, "restore", "Restore is marked by an icon, not only by colour")
        compare(named("purgeTrash:Two").iconName, "trash", "Delete forever is marked by an icon, not only by colour")
        press("restoreTrash:One")
        compare(fake.last("restoreEntries"), ["restoreEntries", "[\"/old/One\"]"])
        press("purgeTrash:Two")
        verify(main.purgePath === "/old/Two")
        main.purgePath = ""
        press("emptyTrashButton")
        verify(main.emptyTrashOpen)
        main.emptyTrashOpen = false
        main.handleScreen("trash", [])
        settle()
        compare(main.trash.length, 0)
    }

    function historyForTest(path) {
        return { "path": path, "now": [{ "name": "password", "label": "Password", "kind": "changed" }], "versions": [
            { "version": { "m": 2000, "c": 1, "d": "00000000000000000000000000000000" }, "at": 2000000000000 - 600000, "differs": [], "changes": [{ "name": "username", "label": "Username", "kind": "changed" }], "fields": [
                { "name": "username", "label": "Username", "value": "octocat", "shown": "octocat", "masked": "••••••••••", "secret": false, "multiline": false, "differs": false }
            ] },
            { "version": { "m": 1000, "c": 1, "d": "00000000000000000000000000000000" }, "at": 2000000000000 - 3600000, "differs": ["Username", "Password"], "changes": [{ "name": "password", "label": "Password", "kind": "changed" }, { "name": "urls", "label": "Website", "kind": "added" }, { "name": "notes", "label": "Notes", "kind": "removed" }], "fields": [
                { "name": "username", "label": "Username", "value": "old-cat", "shown": "old-cat", "masked": "••••••••••", "secret": false, "multiline": false, "differs": true },
                { "name": "password", "label": "Password", "value": "hunter2", "shown": "hunter2", "masked": "••••••••••", "secret": true, "multiline": false, "differs": true }
            ] }
        ] }
    }

    function test_history_shows_what_changed_and_restores_a_confirmed_version() {
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        press("historyTab")
        compare(main.detailsTab, "history")
        compare(fake.last("loadHistory"), ["loadHistory", "/Work/GitHub"])
        verify(effectivelyVisible(item("Loading history…")), "the list never claims to be empty before it loads")
        verify(!effectivelyVisible(named("historyEmpty")))
        main.handleScreen("history", historyForTest("/Work/GitHub"))
        settle()
        tryVerify(() => named("versionSummary:1") !== null, 3000, "the versions are listed")
        compare(named("versionNowSummary").text, "Changed: Password", "the list starts with what the latest save changed")
        compare(named("versionSummary:0").text, "Changed: Username", "each version says what that save changed")
        compare(named("versionDiffers:0").text, "Same as now")
        compare(named("versionSummary:1").text, "Changed: Password  ·  Added: Website  ·  Removed: Notes")
        compare(named("versionDiffers:1").text, "Different from now: Username, Password")
        verify(named("versionSummary:1").color !== named("versionDiffers:1").color, "changed in that save and different from now never look alike")
        verify(named("versionDate:1").text.startsWith("Until "), "the date is when the version was replaced, not when it was saved")
        verify(named("restoreVersion:1000") === null || !effectivelyVisible(named("restoreVersion:1000")), "a closed version shows no actions")
        press("version:1")
        settle()
        compare(named("versionValue:username").text, "old-cat")
        compare(named("versionValue:password").text, "••••••••••")
        tryVerify(() => effectivelyVisible(named("versionChangeTint:password")), 2000, "the field changed by that save is tinted")
        compare(named("versionChange:password").text, "Changed")
        verify(!effectivelyVisible(named("versionChangeTint:username")), "a field only different from now is not marked as changed there")
        compare(named("versionLabel:username").text, "Username", "an open version does not repeat what the Different from now line says")
        tryVerify(() => effectivelyVisible(named("versionRemoved:1")), 2000)
        compare(named("versionRemoved:1").text, "Removed: Notes")
        press("versionShow:password")
        compare(named("versionValue:password").text, "hunter2")
        press("versionCopy:password")
        compare(fake.last("copyValue").slice(1, 2), ["hunter2"])
        press("restoreVersion:1000")
        settle()
        press("restoreVersionAccept")
        const restored = fake.last("revertVersion")
        compare(restored.slice(0, 2), ["revertVersion", "/Work/GitHub"])
        compare(JSON.parse(restored[2]), { "m": 1000, "c": 1, "d": "00000000000000000000000000000000" })
        verify(restored[3].indexOf("GitHub") >= 0, "the message names the restored entry: " + restored[3])
        compare(main.detailsTab, "details")
    }

    function test_a_markdown_note_in_a_version_is_formatted_and_tinted_when_it_changed() {
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest().concat([{ "name": "notes", "label": "Notes", "value": "# Plan\n- [x] done", "shown": "# Plan\n- [x] done", "masked": "", "secret": false, "multiline": true, "markdown": true }]), [], "", 0)
        settle()
        main.openHistory()
        main.handleScreen("history", { "path": "/Work/GitHub", "now": [], "versions": [
            { "version": { "m": 3000, "c": 1, "d": "00" }, "at": 2000000000000, "differs": ["Notes"], "changes": [{ "name": "notes", "label": "Notes", "kind": "changed" }], "fields": [
                { "name": "notes", "label": "Notes", "value": "# Plan\n- [ ] done", "shown": "# Plan\n- [ ] done", "masked": "", "secret": false, "multiline": true, "differs": true }
            ] },
            { "version": { "m": 2000, "c": 1, "d": "00" }, "at": 2000000000000 - 60000, "differs": ["Notes"], "fields": [] }
        ] })
        settle()
        tryVerify(() => named("versionNowSummary") !== null && named("versionSummary:1") !== null, 2000, "both versions are listed")
        compare(named("versionNowSummary").text, "No visible changes")
        compare(named("versionSummary:1").text, "Oldest saved version")
        press("version:0")
        tryVerify(() => named("versionNote") !== null && effectivelyVisible(named("versionNote")), 2000, "the note is formatted like in the details")
        const note = named("versionNote")
        compare(note.interactive, false, "checklists in an old version cannot be ticked")
        verify(note.color.a > 0 && note.color.a < 0.5, "the whole note carries the change tint: " + note.color)
        compare(note.badge, "Changed", "the change is the same accent word as on other fields")
        verify(!effectivelyVisible(named("versionValue:notes")), "the raw Markdown is not shown as well")
    }

    function test_history_never_shows_another_entrys_versions() {
        main.selectEntry("/Work/GitHub")
        settle()
        main.openHistory()
        main.selectEntry("/Work/GitLab")
        main.openHistory()
        main.handleScreen("history", historyForTest("/Work/GitHub"))
        settle()
        verify(!effectivelyVisible(named("historyList")), "a late reply for GitHub is not shown under GitLab")
        verify(named("restoreVersion:1000") === null || !effectivelyVisible(named("restoreVersion:1000")))
        main.handleScreen("history", { "path": "/Work/GitLab", "versions": [] })
        settle()
        verify(effectivelyVisible(named("historyEmpty")))
    }

    function test_a_failed_history_load_shows_an_error_with_retry() {
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        main.openHistory()
        main.handleScreen("history", { "path": "/Work/GitLab", "error": "The Tessera daemon is not running" })
        settle()
        verify(!effectivelyVisible(named("historyErrorState")), "a late failure for another entry is not shown here")
        main.handleScreen("history", { "path": "/Work/GitHub", "error": "The Tessera daemon is not running" })
        settle()
        verify(effectivelyVisible(named("historyErrorState")), "history shows an error instead of loading forever")
        verify(item("Loading history…") === null, "history shows an error instead of loading forever")
        compare(item("The Tessera daemon is not running").text, "The Tessera daemon is not running")
        fake.calls = []
        press("historyRetryButton")
        compare(fake.last("loadHistory"), ["loadHistory", "/Work/GitHub"])
        main.handleScreen("history", { "path": "/Work/GitHub", "versions": [] })
        settle()
        verify(!effectivelyVisible(named("historyErrorState")))
        verify(effectivelyVisible(named("historyEmpty")))
    }

    function test_history_version_values_load_only_when_the_version_opens() {
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        main.openHistory()
        const version = { "m": 3000, "c": 1, "d": "00000000000000000000000000000000" }
        main.handleScreen("history", { "path": "/Work/GitHub", "versions": [{
            "version": version, "at": 2000000000000 - 60, "differs": ["Password"], "loaded": false,
            "fields": [{ "name": "password", "label": "Password", "value": "", "shown": "", "masked": "••••••••••", "secret": true, "multiline": false, "differs": true }]
        }] })
        settle()
        fake.calls = []
        press("version:0")
        settle()
        const sent = fake.last("loadHistoryVersion")
        compare(sent[1], "/Work/GitHub")
        const sentVersion = JSON.parse(sent[2])
        compare(sentVersion.m, version.m)
        compare(sentVersion.c, version.c)
        compare(sentVersion.d, version.d)
        compare(main.versionKey(main.historyVersions.versions[0].version), main.versionKey(sent[2]))
        verify(effectivelyVisible(named("versionLoading:0")), "the opened version says it is loading")
        verify(named("versionValue:password") === null)
        main.handleScreen("historyVersion", { "path": "/Work/GitHub", "version": sent[2], "fields": [
            { "name": "password", "label": "Password", "value": "old-secret", "shown": "old-secret", "masked": "••••••••••", "secret": true, "multiline": false, "differs": true }
        ] })
        settle()
        verify(!effectivelyVisible(named("versionLoading:0")))
        compare(named("versionValue:password").text, "••••••••••")
        press("versionShow:password")
        compare(named("versionValue:password").text, "old-secret")
    }

    function test_a_failed_details_load_shows_an_error_with_retry() {
        main.selectEntry("/Work/GitHub")
        settle()
        main.handleScreen("detailsError", { "path": "/Work/GitHub", "error": "The Tessera daemon is not running" })
        settle()
        verify(effectivelyVisible(named("detailsErrorState")), "details show an error instead of loading forever")
        verify(!effectivelyVisible(named("detailsLoading")))
        compare(item("The Tessera daemon is not running").text, "The Tessera daemon is not running")
        fake.calls = []
        press("detailsRetryButton")
        compare(fake.last("loadDetails"), ["loadDetails", "/Work/GitHub"])
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        verify(effectivelyVisible(named("mainDetails")))
        verify(!effectivelyVisible(named("detailsErrorState")))
    }

    function openPendingHistoryVersion() {
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        main.openHistory()
        const versions = [{
            "version": { "m": 3000, "c": 1, "d": "00000000000000000000000000000000" }, "at": 2000000000000 - 60, "differs": ["Password"], "loaded": false,
            "fields": [{ "name": "password", "label": "Password", "value": "", "shown": "", "masked": "••••••••••", "secret": true, "multiline": false, "differs": true }]
        }, {
            "version": { "m": 2000, "c": 1, "d": "00000000000000000000000000000000" }, "at": 2000000000000 - 120, "differs": [], "loaded": true,
            "fields": [{ "name": "title", "label": "Title", "value": "GitHub", "shown": "GitHub", "masked": "", "secret": false, "multiline": false, "differs": false }]
        }]
        main.handleScreen("history", { "path": "/Work/GitHub", "versions": versions })
        settle()
        fake.calls = []
        press("version:0")
        settle()
        compare(fake.count("loadHistoryVersion"), 1)
        return versions
    }

    function test_an_open_history_version_loads_again_after_a_language_switch() {
        const versions = openPendingHistoryVersion()
        const sent = fake.last("loadHistoryVersion")
        main.handleScreen("historyVersion", { "path": "/Work/GitHub", "version": sent[2], "fields": [
            { "name": "password", "label": "Password", "value": "old-secret", "shown": "old-secret", "masked": "••••••••••", "secret": true, "multiline": false, "differs": true }
        ] })
        settle()
        fake.calls = []
        fake.setLanguage("ru")
        settle()
        compare(fake.count("loadHistory"), 1)
        main.handleScreen("history", { "path": "/Work/GitHub", "versions": versions })
        settle()
        compare(fake.count("loadHistoryVersion"), 1, "the open version asks for its values again")
        verify(effectivelyVisible(named("versionLoading:0")))
        main.handleScreen("historyVersion", { "path": "/Work/GitHub", "version": fake.last("loadHistoryVersion")[2], "fields": [
            { "name": "password", "label": "Пароль", "value": "old-secret", "shown": "old-secret", "masked": "••••••••••", "secret": true, "multiline": false, "differs": true }
        ] })
        settle()
        verify(!effectivelyVisible(named("versionLoading:0")))
        verify(effectivelyVisible(named("versionValue:password")))
    }

    function test_a_failed_history_version_keeps_the_other_versions() {
        openPendingHistoryVersion()
        main.handleScreen("historyVersion", { "path": "/Work/GitHub", "version": fake.last("loadHistoryVersion")[2], "error": "That version is no longer there" })
        settle()
        verify(effectivelyVisible(named("historyList")), "the other versions stay listed")
        verify(!effectivelyVisible(named("historyErrorState")))
        verify(named("version:1") !== null)
        verify(effectivelyVisible(named("versionError:0")))
        verify(!effectivelyVisible(named("versionLoading:0")))
        compare(item("That version is no longer there").text, "That version is no longer there")
        fake.calls = []
        press("versionRetry:0")
        settle()
        compare(fake.count("loadHistoryVersion"), 1, "Try again asks for this version only")
        compare(fake.count("loadHistory"), 0)
        verify(effectivelyVisible(named("versionLoading:0")))
        verify(!effectivelyVisible(named("versionError:0")))
    }

    function test_move_to_trash_in_the_editor_asks_before_dropping_edits() {
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        main.startEdit()
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "secret", "urls": "https://github.com", "notes": "", "totp": "" }, "1", [])
        settle()
        named("entryTitleField").text = "Changed title"
        settle()
        fake.calls = []
        click(named("entryTrashButton"))
        settle()
        compare(fake.last("deleteEntries"), null, "nothing is trashed before the answer")
        verify(findChild(main, "trashDraftDialog").opened)
        press("trashDraftKeepEditing")
        settle()
        verify(main.editing, "keeping editing keeps the editor open")
        compare(named("entryTitleField").text, "Changed title")
        fake.calls = []
        click(named("entryTrashButton"))
        settle()
        press("trashDraftAccept")
        settle()
        compare(fake.last("deleteEntries"), ["deleteEntries", JSON.stringify(["/Work/GitHub"])])
        verify(!main.editing)
    }

    function test_many_groups_keep_the_editor_compact_and_the_group_visible() {
        const groups = []
        for (let index = 0; index < 14; ++index) {
            groups.push("Group " + String(index).padStart(2, "0"))
        }
        groups.push("A very long group name that does not fit anywhere in the editor picker")
        const entry = Object.assign({}, entries()[0], { "title": "Last group", "path": "/Group 13/Last group", "group": "Group 13" })
        main.setEntries([entry], groups)
        main.selectEntry("/Group 13/Last group")
        settle()
        main.startEdit()
        main.setEditorValues("/Group 13/Last group", { "username": "octocat", "password": "secret", "urls": "", "notes": "", "totp": "" }, "1", [])
        settle()
        const scroller = named("groupScroller")
        verify(scroller.height <= 2 * 32 + 6 + 0.5, "the group picker uses at most two rows: " + scroller.height)
        const bar = Array.from(scroller.parent.children).find(child => child.thickness !== undefined)
        verify(bar && bar.visible && bar.height === scroller.height, "a scrollbar shows that there are more groups")
        verify(bar.x + bar.width <= scroller.parent.width, "and stands inside the card, not on its edge")
        tryVerify(() => scroller.contentY > 0, 2000, "the selected group scrolls into view")
        const selected = named("groupChoice:Group 13")
        const top = selected.mapToItem(scroller, 0, 0).y
        verify(top >= 0 && top + selected.height <= scroller.height + 0.5, "the selected group is visible: " + top)
        const longPill = named("groupChoice:A very long group name that does not fit anywhere in the editor picker")
        verify(longPill.width <= scroller.width + 0.5, "a long group name stays inside the picker: " + longPill.width)
        main.cancelEditor()
    }

    function test_details_tag_pills_use_the_shared_labels() {
        const tagged = Object.assign({}, entries()[0], { "tags": "card,note,ssh,files,wifi,app,totp,passkey" })
        main.setEntries([tagged], ["Work"])
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        for (const [tag, label] of [["card", "Card"], ["note", "Note"], ["ssh", "SSH key"], ["files", "Files"], ["wifi", "Wi-Fi"], ["app", "App"], ["totp", "2FA"], ["passkey", "Passkey"]]) {
            const pill = named("detailsTag:" + tag)
            verify(pill !== null && effectivelyVisible(pill), tag)
            const text = descendants(pill).find(node => node.text === label)
            verify(text !== null, "the " + tag + " tag shows its label")
        }
    }

    function test_password_health_groups_and_opens_entries() {
        main.selectSection("health")
        settle()
        verify(fake.last("loadHealth") !== null)
        main.handleScreen("health", {
            "reused": [[{ "id": "/Work/GitHub", "title": "GitHub" }, { "id": "/Work/GitLab", "title": "GitLab" }]],
            "weak": [{ "id": "/Personal/Mail", "title": "Mail", "score": 1 }]
        })
        settle()
        press("healthReused:/Work/GitHub")
        compare(main.section, "passwords")
        compare(main.selectedPath, "/Work/GitHub")
        main.selectSection("health")
        settle()
        const weak = named("healthEntry:/Personal/Mail")
        verify(weak.activeFocusOnTab, "Tab reaches a weak password row")
        weak.forceActiveFocus()
        compare(weak.border.width, 2, "the focused row shows the focus ring")
        keyClick(Qt.Key_Return)
        compare(main.section, "passwords", "Enter opens the entry")
        compare(main.selectedPath, "/Personal/Mail")
    }

    function test_closing_the_window_keeps_tessera_running_and_explains_it_once_without_a_tray() {
        fake.tray = false
        fake.prefs = Object.assign({}, fake.prefs, { "backgroundNotified": false })
        fake.commit()
        main.close()
        compare(fake.last("closeMain"), ["closeMain"])
        verify(fake.last("notify") !== null, JSON.stringify(fake.calls))
        console.log("NOTIFY", JSON.stringify(fake.last("notify")))
        verify(fake.last("notify")[1].indexOf("keeps running in the background") >= 0, JSON.stringify(fake.last("notify")))
        verify(fake.last("markBackgroundNotified") !== null)
    }

    function answerSteps(devices, browsers, extension) {
        main.handleScreen("devices", [{ "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true }].concat(devices))
        fake.screenReady("browsers", JSON.stringify(browsers))
        fake.screenReady("extension", JSON.stringify(extension))
        settle()
    }

    function shownSteps() {
        return ["phone", "browser", "import", "shortcut", "autostart"].filter(id => named("nextStep:" + id).visible)
    }

    function test_next_steps_lead_to_the_page_of_each_step() {
        fake.prefs = Object.assign({}, fake.prefs, { "setupDone": false, "shortcutState": "off", "shortcutReason": "", "autostart": false, "autostartManaged": false })
        fake.commit()
        main.setEntries([], [])
        answerSteps([], [], { "state": "unknown" })
        for (const [step, section] of [["phone", "devices"], ["browser", "settings"], ["import", "importExport"]]) {
            main.selectSection("passwords")
            settle()
            answerSteps([], [], { "state": "unknown" })
            press("nextStepAction:" + step)
            settle()
            compare(main.section, section, step)
            compare(fake.last("openMain"), ["openMain", section], step)
        }
        main.selectSection("passwords")
        settle()
        main.startNew()
        settle()
        verify(main.creatingEntry && !named("nextSteps").visible, "the editor gets the whole height for the first entry")
        main.cancelEditor()
        settle()
        tryVerify(() => named("nextSteps").visible, 3000, "the card is back after the editor")
        press("nextStepAction:phone")
        verify(main.addDeviceOpen, "the code for the phone opens at once")
        main.closeAddDevice(true)
    }

    function test_next_steps_card_offers_each_step_once_in_plain_words() {
        fake.prefs = Object.assign({}, fake.prefs, { "setupDone": false, "shortcutState": "off", "shortcutReason": "", "autostart": false, "autostartManaged": false })
        fake.commit()
        settle()
        verify(fake.last("loadBrowsers") !== null, "the card learns whether a browser is paired")
        fake.screenReady("browsers", "[]")
        settle()
        verify(!named("nextSteps").visible, "nothing is offered before every answer is there")
        answerSteps([{ "fingerprint": "p", "name": "Pixel", "kind": "mobile" }], [], { "state": "missing", "browsers": [], "found": [{ "name": "Firefox", "state": "missing", "installs": true }] })
        tryVerify(() => named("nextSteps").visible, 3000, "the card is offered " + JSON.stringify(main.settings))
        compare(named("nextStepsTitle").text, "Next steps")
        compare(shownSteps(), ["browser", "shortcut", "autostart"], "a vault with a phone is not offered one")
        const texts = () => descendants(named("nextStep:browser")).map(item => item.text).filter(text => text)
        verify(texts().indexOf("With the Tessera extension. Firefox asks you once.") >= 0, JSON.stringify(texts()))
        press("nextStepAction:browser")
        compare(fake.last("installExtension"), ["installExtension", "Firefox"], "one press hands the extension to the browser")
        verify(texts().indexOf("Firefox asks whether to add the extension. Confirm it there.") >= 0, JSON.stringify(texts()))
        fake.screenReady("extension", JSON.stringify({ "state": "unknown" }))
        settle()
        verify(texts().indexOf("With the Tessera extension.") >= 0 && !texts().some(text => /Add to/.test(text)), "an unknown state claims nothing: " + JSON.stringify(texts()))
        fake.screenReady("extension", JSON.stringify({ "state": "installed", "browsers": ["Firefox", "Brave"] }))
        settle()
        verify(texts().indexOf("Connect") >= 0 && texts().indexOf("Added, waiting for you to allow it.") >= 0, JSON.stringify(texts()))
        fake.screenReady("extension", JSON.stringify({ "state": "installed", "browsers": ["Brave"] }))
        settle()
        verify(texts().some(text => text.indexOf("is in Brave.") > 0), JSON.stringify(texts()))
        fake.screenReady("browsers", "[{\"id\": \"1\", \"name\": \"Firefox\"}]")
        settle()
        verify(!named("nextStep:browser").visible, "a paired browser is not offered again")
        verify(!named("nextStep:import").visible, "a vault with entries is not offered an import")
        named("passwordsView").nextStep("import")
        settle()
        verify(effectivelyVisible(named("importSourceKeepass")), "Import asks where the passwords come from at once")
        main.selectSection("passwords")
        settle()
        verify(named("nextStep:shortcut").visible)
        press("nextStepAction:shortcut")
        compare(fake.last("setShortcut"), ["setShortcut", "Super+Shift+P"], "the desktop dialog opens only when the person asks")
        fake.prefs = Object.assign({}, fake.prefs, { "shortcutState": "bound", "shortcutActive": "Super+Shift+P" })
        fake.commit()
        settle()
        verify(!named("nextStep:shortcut").visible, "a working shortcut is not offered again")
        fake.prefs = Object.assign({}, fake.prefs, { "shortcutBackend": "manual", "shortcutState": "manual" })
        fake.commit()
        settle()
        verify(!named("nextStepAction:shortcut").visible, "no button a manual desktop cannot keep")
        fake.prefs = Object.assign({}, fake.prefs, { "shortcutBackend": "portal" })
        fake.commit()
        press("nextStepAction:autostart")
        compare(fake.last("setAutostart"), ["setAutostart", true])
        fake.prefs = Object.assign({}, fake.prefs, { "autostart": true })
        fake.commit()
        settle()
        verify(!named("nextStep:autostart").visible, "autostart that is on is not offered again")
        main.selectEntry("/Work/GitHub")
        settle()
        press("setupDismiss")
        verify(fake.last("dismissSetup") !== null, JSON.stringify(fake.calls))
        fake.prefs = Object.assign({}, fake.prefs, { "setupDone": true })
        fake.commit()
        settle()
        verify(!named("nextSteps").visible, "a hidden card stays hidden")
        const pane = named("detailsPane")
        const list = named("mainEntryList")
        compare(pane.mapToItem(main.contentItem, 0, 0).y, list.mapToItem(main.contentItem, 0, 0).y, "the details pane starts with the list once the banner is gone")
        verify(pane.mapToItem(main.contentItem, 0, pane.height).y <= main.contentItem.height + 0.5, "the pane stays inside the window")
        const details = named("mainDetails")
        verify(details.mapToItem(pane, 0, 0).y <= 24, "details start at the top of the pane, not lower")
    }

    function test_next_steps_close_one_by_one_and_leave_room_for_the_entries() {
        fake.prefs = Object.assign({}, fake.prefs, { "setupDone": false, "shortcutState": "off", "shortcutReason": "", "autostart": false, "autostartManaged": false })
        fake.commit()
        main.setEntries([], [])
        answerSteps([{ "fingerprint": "l", "name": "Laptop", "kind": "desktop" }], [], { "state": "unknown" })
        tryVerify(() => shownSteps().length > 0, 3000)
        compare(shownSteps(), ["phone", "browser", "import"], "computers alone still lack a phone, and three steps are enough at a time")
        verify(named("nextStepClose:phone").Accessible.name.indexOf("Add your phone") > 0, named("nextStepClose:phone").Accessible.name)
        press("nextStepClose:phone")
        press("nextStepClose:browser")
        settle()
        compare(fake.count("closeStep"), 1, "a second click that lands on the next step closes nothing")
        compare(shownSteps(), ["browser", "import", "shortcut"])
        main.setEntries(Array.from({ "length": 20 }, (_, index) => Object.assign({}, entries()[0], { "title": "Entry " + index, "path": "/Entry " + index })), [])
        settle()
        compare(shownSteps(), ["browser", "shortcut", "autostart"])
        main.width = 980
        main.height = 660
        const list = named("mainEntryList")
        tryVerify(() => list.height >= 5 * 50, 3000, "five entries stay visible")
        wait(300)
        verify(list.height >= 5 * 50, "five entries stay visible: " + list.height)
        const card = named("nextSteps")
        mouseMove(card, 40, 10)
        fake.screenReady("browsers", "[{\"id\": \"1\", \"name\": \"Firefox\"}]")
        settle()
        verify(named("nextStep:browser").visible && !named("nextStepAction:browser").enabled, "a finished step stays in place under the pointer")
        mouseMove(list, 40, list.height - 10)
        tryVerify(() => !named("nextStep:browser").visible, 3000, "and goes once the pointer is elsewhere")
        for (const step of ["shortcut", "autostart"]) {
            wait(450)
            press("nextStepClose:" + step)
        }
        tryVerify(() => !card.visible, 3000, "the card goes with its last step")
        main.selectSection("settings")
        settle()
        press("settingsShowSetup")
        compare(fake.last("showSetup"), ["showSetup"], "the steps closed one by one can be shown again")
    }

    function test_every_page_has_the_same_margins_at_every_width() {
        const all = [["passwords", "passwordsView"], ["devices", "devicesView"], ["health", "healthView"], ["activity", "mainActivity"], ["importExport", "mainImportExport"], ["trash", "trashView"], ["settings", "settingsView"]]
        for (const width of [600, 720, 880, 980, 1200]) {
            main.width = width
            settle()
            const side = named("sidebar").width
            for (const [section, name] of all) {
                main.selectSection(section)
                settle()
                const page = named(name)
                const start = page.mapToItem(main.contentItem, 0, 0)
                compare(start.y, 16, section + " starts 16 px under the edge at " + width)
                compare(main.height - start.y - page.height, 16, section + " ends 16 px above the edge at " + width)
                verify(start.x - side >= 16 && main.width - start.x - page.width >= 16, section + " keeps its side margins at " + width)
                if (width <= 980) verify(Math.abs(start.x - side - 16) <= 1, section + " fills the width at " + width + ": " + (start.x - side))
            }
        }
        main.selectSection("devices")
        main.handleScreen("devices", Array.from({ "length": 20 }, (_, index) => ({ "fingerprint": "f" + index, "name": "Device " + index, "kind": "mobile", "this": index === 0 })))
        settle()
        const list = named("devicesList")
        compare(Math.round(main.height - list.mapToItem(main.contentItem, 0, list.height).y), 16, "a long list reaches down to the margin")
    }

    function test_a_window_that_was_only_set_up_gets_the_list_size_after_joining() {
        const newFake = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml")).createObject(null)
        newFake.info = Object.assign({}, newFake.info, { "vault": false, "unlocked": false })
        const fresh = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml")).createObject(null, { "api": newFake })
        fresh.reloadStatus()
        fresh.welcomeMode = "join"
        fresh.handleScreen("join", { "stage": "joined", "link": null, "host": "Pixel 9", "note": null })
        waitForPolish(fresh)
        tryCompare(fresh, "height", fresh.wantedHeight, 3000)
        newFake.info = Object.assign({}, newFake.info, { "vault": true, "unlocked": false, "joinedThrough": "Pixel 9" })
        fresh.reloadStatus()
        tryCompare(fresh, "width", 460, 3000, "the locked window is small")
        newFake.info = Object.assign({}, newFake.info, { "unlocked": true })
        fresh.reloadStatus()
        tryCompare(fresh, "width", Math.min(1080, fresh.roomWidth), 3000, "unlocking opens the list at its own size, not at the size of the setup")
        compare(fresh.height, Math.min(720, fresh.roomHeight))
        fresh.close()
        fresh.destroy()
        newFake.destroy()
    }

    function test_a_code_is_replaced_before_it_expires() {
        main.openAddDevice()
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
        main.handleScreen("invite", { "link": "tessera://PAIR?x=1", "expires": 2000000065000 })
        settle()
        main.countdownNow = main.inviteShownAt
        compare(main.countdownSeconds, 65)
        const asked = fake.count("addDevice")
        main.countdownNow = main.inviteShownAt + 30000
        compare(fake.count("addDevice"), asked, "a code that still lasts stays")
        main.countdownNow = main.inviteShownAt + 36000
        settle()
        compare(fake.count("addDevice"), asked + 1, "the next code is asked for in time")
    }

    function test_rows_show_the_website_icon_path_from_the_backend_and_update_it() {
        const github = Object.assign({}, entries()[0], { "icon": "file:///tmp/github.png", "site": "github.com", "sites": "github.com" })
        main.setEntries([github], ["Work"])
        settle()
        const row = named("entryRow:GitHub")
        verify(row !== null)
        const image = descendants(row).find(current => current.objectName === "entryIconImage")
        verify(image !== null, "the row has an icon image")
        compare(image.source, "file:///tmp/github.png")
        fake.websiteIconReady("github.com", "file:///tmp/github-2.png", 3)
        settle()
        compare(descendants(named("entryRow:GitHub")).find(current => current.objectName === "entryIconImage").source, "file:///tmp/github-2.png")
    }

    function descendants(start) {
        const found = []
        const stack = [start]
        while (stack.length > 0) {
            const current = stack.pop()
            found.push(current)
            stack.push(...current.children)
        }
        return found
    }

    function test_the_sidebar_header_and_status_line_share_the_content_edge() {
        main.width = 980
        main.selectSection("passwords")
        settle()
        const sidebar = named("sidebar")
        const status = named("statusLine")
        const mark = named("sidebarMark")
        const sections = descendants(sidebar).filter(item => item.objectName && item.objectName.indexOf("section:") === 0)
        verify(sidebar !== null && status !== null && mark !== null, "the sidebar header and status are shown")
        verify(sections.length > 0, "the sidebar sections are shown")
        const edge = sidebar.margin + (sidebar.rowWidth - 16) / 2
        compare(status.mapToItem(sidebar, 0, 0).x, edge, "the status line shares the edge of the icons")
        for (const section of sections) {
            const icon = descendants(section).find(item => item.name !== undefined && item.known === true)
            compare(icon.mapToItem(sidebar, 0, 0).x, edge, section.objectName + " stands on the same edge")
        }
        const toggle = named("sidebarToggle")
        compare(toggle.mapToItem(sidebar, toggle.width / 2, 0).x, edge + 8, "the switch stands over the icons")
    }

    function test_the_sidebar_can_show_names_or_only_icons_and_nothing_else_moves() {
        const sidebar = named("sidebar")
        const place = name => { const item = named(name); return JSON.stringify(item.mapToItem(sidebar, item.width / 2, item.height / 2)) }
        const kept = ["section:passwords", "section:devices", "section:trash", "section:settings", "sidebarLockButton"]
        main.width = 1080
        main.height = 720
        settle()
        verify(!sidebar.rail, "a new person reads the names")
        settle()
        const width = main.width
        const toggle = place("sidebarToggle")
        const rows = kept.map(name => named(name).mapToItem(sidebar, 0, 0).y)
        named("sidebarToggle").forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(fake.last("setSidebarNarrow"), ["setSidebarNarrow", true], "the choice is kept on this computer")
        tryCompare(sidebar, "width", sidebar.narrowWidth, 3000)
        settle()
        verify(sidebar.rail)
        compare(main.width, width, "the window keeps its size")
        compare(place("sidebarToggle"), toggle, "the switch stays under the pointer")
        for (let index = 0; index < 3; ++index) {
            compare(named(kept[index]).mapToItem(sidebar, 0, 0).y, rows[index], kept[index] + " stays on its line")
        }
        verify(named("sidebarToggle").hint !== "" && named("sidebarToggle").Accessible.name !== "", "the switch says what it does")
        fake.info = Object.assign({}, fake.info, { "offline": ["Workstation"], "syncError": "" })
        main.reloadStatus()
        settle()
        verify(named("sidebarAwayDot").visible, "the icon tells that a device is away")
        verify(named("sidebarSyncButton").hint.indexOf(main.statusLine()) >= 0, "its hint says it in words")
        fake.info = Object.assign({}, fake.info, { "syncError": "no answer" })
        main.reloadStatus()
        settle()
        verify(named("sidebarAttentionButton").visible && !named("sidebarAwayDot").visible)
        press("sidebarToggle")
        compare(fake.last("setSidebarNarrow"), ["setSidebarNarrow", false])
        tryCompare(sidebar, "width", sidebar.fullWidth, 3000)
        verify(named("statusLine").visible && !named("sidebarAttentionButton").visible)
        main.width = 720
        settle()
        verify(sidebar.rail && !named("sidebarToggle").visible, "a window without room for the names offers no switch")
        verify(named("sidebarMark").visible)
    }

    function test_the_moved_pages_open_from_settings_and_lead_back() {
        for (const name of ["health", "activity", "importExport"]) {
            verify(named("section:" + name) === null, name + " is not in the sidebar")
            main.selectSection("settings")
            settle()
            const row = named("tool:" + name)
            verify(row.visible && row.text.length > 0 && row.subtitle.length > 0 && row.iconName.length > 0, name + " is explained")
            row.clicked()
            settle()
            compare(main.section, name)
            verify(named("section:settings").Accessible.checked, "Settings stays marked")
            press({ "health": "healthBack", "activity": "activityBack", "importExport": "importExportBack" }[name])
            settle()
            compare(main.section, "settings")
            tryVerify(() => row.activeFocus, 3000, "the keyboard is back on " + name)
        }
    }

    function test_every_other_way_still_lands_on_the_moved_pages() {
        const at = name => { settle(); compare(main.section, name); verify(named("section:settings").Accessible.checked); main.selectSection("passwords"); settle() }
        main.requestActivate()
        for (const [key, name] of [[Qt.Key_3, "health"], [Qt.Key_4, "activity"], [Qt.Key_5, "importExport"]]) {
            keyClick(key, Qt.ControlModifier)
            at(name)
        }
        named("mainImportExport").healthRequested()
        at("health")
        main.openImport("/tmp/vault.tessera")
        settle()
        compare(fake.last("previewImport") === null && named("mainImportExport").stage === "home", false, "a file opened from outside starts its import")
        at("importExport")
        fake.mainSection = "activity"
        at("activity")
        named("mainActivity").importRequested()
        compare(named("mainImportExport").stage, "source")
        at("importExport")
    }

    function test_the_sidebar_shows_every_section_name_in_full() {
        for (const width of [900, 980, 1200]) {
            main.width = width
            settle()
            const labels = descendants(named("sidebar")).filter(item => item.objectName === "sectionLabel")
            compare(labels.length, 4)
            compare(labels.filter(label => label.truncated).map(label => label.text), [], "no name is cut at " + width)
        }
    }

    function test_a_device_that_is_switched_off_is_a_quiet_line_and_a_real_failure_is_red() {
        fake.info = Object.assign({}, fake.info, { "offline": ["Workstation"], "syncError": "" })
        main.reloadStatus()
        settle()
        const status = named("statusLine")
        verify(status.text.startsWith("Workstation is offline · synced ") && status.text.endsWith("ago"), status.text)
        verify(status.text.indexOf("127.0.0.1") < 0 && status.text.indexOf("os error") < 0, "no transport details in the sidebar")
        verify(!Qt.colorEqual(status.color, named("sidebarLockButton").dangerColor), "an everyday state is not an alarm")
        fake.info = Object.assign({}, fake.info, { "offline": ["Workstation", "Phone"] })
        main.reloadStatus()
        settle()
        verify(status.text.startsWith("Some devices are offline · synced "), status.text)
        fake.info = Object.assign({}, fake.info, { "waiting": ["Workstation"] })
        main.reloadStatus()
        settle()
        compare(status.text, "Workstation has not heard of this computer yet, it will sync by itself soon")
        verify(!Qt.colorEqual(status.color, named("sidebarLockButton").dangerColor), "a new computer waits calmly")
        fake.info = Object.assign({}, fake.info, { "waiting": [], "offline": [], "syncError": "Phone: the vault there is damaged" })
        main.reloadStatus()
        settle()
        verify(Qt.colorEqual(status.color, named("sidebarLockButton").dangerColor), "something to act on stays red")
        fake.info = Object.assign({}, fake.info, { "offline": [], "syncError": "" })
        main.reloadStatus()
    }

    function test_ctrl_a_and_shift_arrows_select_the_passwords_list() {
        settle()
        main.selectAllVisible()
        compare(fake.last("loadDetails"), ["loadDetails", "/Work/GitHub"], "the entry shown beside the selection is read, not left loading")
        main.selectedPaths = []
        main.selectedPath = ""
        mouseClick(named("entryRow:GitHub"), 20, 20)
        settle()
        keyClick(Qt.Key_Down, Qt.ShiftModifier)
        settle()
        compare(main.selectedPaths.length, 2)
        verify(main.selectedPaths.indexOf("/Work/GitHub") >= 0 && main.selectedPaths.indexOf("/Work/GitLab") >= 0)
        keyClick(Qt.Key_A, Qt.ControlModifier)
        settle()
        compare(main.selectedPaths.length, 3)
    }

    function test_groups_reorder_by_drag_signal_and_keep_the_menu_alternative() {
        settle()
        const strip = named("mainGroupStrip")
        verify(strip.reorderable)
        strip.moved(1, 2)
        settle()
        compare(fake.last("moveGroup"), ["moveGroup", "Work", 1])
        main.currentGroup = "Personal"
        settle()
        main.moveCurrentGroup(-1)
        settle()
        compare(fake.last("moveGroup"), ["moveGroup", "Personal", 0])
        main.currentGroup = "Work"
        settle()
        main.moveCurrentGroup(1)
        settle()
        compare(fake.last("moveGroup"), ["moveGroup", "Work", 1])
        main.moveCurrentGroup(-1)
        settle()
        compare(fake.last("moveGroup"), ["moveGroup", "Work", 1], "the first group does not move above the top")
    }

    function test_recovery_banner_opens_the_dialog_and_recovers_with_the_other_password() {
        fake.info.recovery = true
        main.reloadStatus()
        settle()
        verify(named("recoveryBanner").visible)
        press("recoveryBannerButton")
        settle()
        verify(main.recoverOpen)
        named("recoverPassword").field.text = "other-secret"
        press("recoverSubmit")
        compare(fake.last("recover"), ["recover", "other-secret"])
    }

    function test_newer_format_status_asks_to_update_and_hides_when_gone() {
        main.width = 980
        fake.info.newerFormat = true
        main.reloadStatus()
        settle()
        const status = named("statusLine")
        compare(status.text, "Synced · Update ›")
        verify(named("newerFormatBanner") === null)
        mouseClick(status, status.width / 2, status.height / 2)
        settle()
        verify(main.newerFormatOpen)
        compare(named("newerFormatHelp").text, "Another device has a newer version, so some things are hidden here.")
        verify(named("newerFormatLater") !== null)
        verify(named("newerFormatUpdate") !== null)
        press("newerFormatLater")
        settle()
        verify(!main.newerFormatOpen)
        compare(fake.count("openUrl"), 0)
        mouseClick(status, status.width / 2, status.height / 2)
        settle()
        verify(main.newerFormatOpen)
        press("newerFormatUpdate")
        settle()
        compare(fake.last("openUrl"), ["openUrl", "https://andrew528i.github.io/tessera/"])
        verify(!main.newerFormatOpen)
        fake.info.newerFormat = false
        main.reloadStatus()
        settle()
        verify(status.text.indexOf("Update") < 0)
        mouseClick(status, status.width / 2, status.height / 2)
        settle()
        verify(!main.newerFormatOpen, "the status line only opens the help when an update is needed")
    }

    function test_a_scanned_code_offer_asks_with_the_entry_and_accounts() {
        main.showTotpOffer({
            "uri": "otpauth://totp/Google:new%40example.com?secret=KRSXG5DSMRVXIZLT&issuer=Google",
            "existing": false, "replace": false, "title": "Google",
            "username": "new@example.com", "oldAccount": "", "newAccount": "new@example.com"
        })
        settle()
        let dialog = findChild(main, "totpOfferDialog")
        verify(dialog !== null && dialog.visible)
        verify(dialog.title.indexOf("Google") >= 0, dialog.title)
        compare(findChild(dialog, "totpOfferMessage").text, "new@example.com")
        compare(findChild(dialog, "totpOfferAccept").text, "Save")
        compare(findChild(dialog, "totpOfferReject").text, "Cancel")
        verify(Math.abs(dialog.x + dialog.width / 2 - dialog.parent.width / 2) <= 1, "the offer is centered over the window")
        verify(Math.abs(dialog.y + dialog.height / 2 - dialog.parent.height / 2) <= 1, "the offer is vertically centered over the window")
        verify(dialog.x >= 0 && dialog.x + dialog.width <= dialog.parent.width + 1, "the offer stays inside the window")
        verify(dialog.y >= 0 && dialog.y + dialog.height <= dialog.parent.height + 1, "the offer stays inside the window vertically")
        findChild(dialog, "totpOfferAccept").clicked()
        settle()
        compare(fake.last("acceptTotpOffer"), ["acceptTotpOffer"])
        main.showTotpOffer({
            "uri": "otpauth://totp/Google:new%40example.com?secret=KRSXG5DSMRVXIZLT&issuer=Google",
            "existing": true, "replace": true, "title": "Google",
            "username": "work@example.com", "oldAccount": "old@example.com", "newAccount": "new@example.com"
        })
        settle()
        dialog = findChild(main, "totpOfferDialog")
        verify(dialog.visible)
        verify(dialog.title.indexOf("new@example.com") >= 0, dialog.title)
        verify(dialog.title.indexOf("Google") >= 0, dialog.title)
        verify(findChild(dialog, "totpOfferMessage").text.indexOf("old@example.com") >= 0)
        compare(findChild(dialog, "totpOfferAccept").text, "Replace")
        compare(findChild(dialog, "totpOfferReject").text, "Keep the old one")
        findChild(dialog, "totpOfferReject").clicked()
        settle()
        compare(fake.last("rejectTotpOffer"), ["rejectTotpOffer"])
    }

    function test_a_locked_main_editor_reloads_and_saves_only_the_change() {
        main.selectEntry("/Work/GitHub")
        settle()
        main.startEdit()
        settle()
        const values = { "username": "octocat", "password": "secret", "urls": "https://github.com", "notes": "", "totp": "" }
        main.setEditorValues("/Work/GitHub", values, "snap-1", [])
        settle()
        named("entryUsernameField").text = "changed"
        fake.info = Object.assign({}, fake.info, { "unlocked": false })
        main.reloadStatus()
        settle()
        verify(!main.status.unlocked)
        fake.info = Object.assign({}, fake.info, { "unlocked": true })
        main.reloadStatus()
        settle()
        compare(fake.last("editEntry"), ["editEntry", "/Work/GitHub"])
        main.setEditorValues("/Work/GitHub", values, "snap-1", [])
        settle()
        compare(named("entryUsernameField").text, "changed")
        press("saveEntryButton")
        const saved = fake.last("saveEntryFrom")
        verify(saved !== null)
        const request = JSON.parse(saved[2])
        compare(request.values, { "username": "changed" })
        compare(request.snapshot, "snap-1")
    }

    function test_the_main_editor_takes_captured_codes_and_offers_others_again() {
        main.selectEntry("/Work/GitHub")
        main.startEdit()
        settle()
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "secret", "urls": "https://github.com", "totp": "" }, "snapshot")
        settle()
        named("entryUsernameField").text = "octocat2"
        const uri = "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP"
        main.setEditorTotp("/Work/GitHub", uri, false, "", "", "GitHub")
        settle()
        compare(named("entryTotpField").text, uri)
        const saved = fake.last("saveEntryFrom")
        verify(saved !== null, "the read code saves the entry without pressing Save")
        const request = JSON.parse(saved[2])
        compare(request.values.totp, uri)
        compare(request.values.username, "octocat2", "the other unsaved edit goes into the same save")
        compare(request.capturedTotp, true)
        compare(request.otherChanges, true)
        main.setEditorTotp("/Work/GitLab", "otpauth://totp/GitLab?secret=KRSXG5DSMRVXIZLT", false, "", "", "GitLab")
        settle()
        compare(fake.last("reofferTotp"), ["reofferTotp", "otpauth://totp/GitLab?secret=KRSXG5DSMRVXIZLT"])
        compare(named("entryTotpField").text, uri)
        main.cancelEditor()
        settle()
    }

    function test_a_code_read_into_a_new_entry_saves_only_when_the_entry_can_be_saved() {
        main.startNew("")
        settle()
        const path = main.pendingEditorPath
        const before = fake.count("saveEntryFrom")
        main.setEditorTotp(path, "otpauth://totp/?secret=JBSWY3DPEHPK3PXP", false, "", "", "")
        settle()
        compare(fake.count("saveEntryFrom"), before, "a new entry without a title is not saved")
        compare(main.messageText, "The 2FA code is filled in. Add what is missing, then save.")
        verify(main.creatingEntry, "the editor stays open")
        named("entryTotpField").text = ""
        main.setEditorTotp(path, "otpauth://totp/Steam:alexmorgan_42?secret=KRSXG5DSMRVXIZLT&issuer=Steam", false, "", "", "")
        settle()
        compare(fake.count("saveEntryFrom"), before + 1, "the issuer gives the title, so it saves")
        const request = JSON.parse(fake.last("saveEntryFrom")[2])
        compare(request.title, "Steam")
        compare(request.values.username, "alexmorgan_42")
        compare(request.capturedTotp, true)
    }

    function test_buttons_show_their_real_shortcut_in_the_hint() {
        settle()
        const add = named("mainNewEntryButton")
        mouseMove(add, add.width / 2, add.height / 2)
        const addHint = findChild(add, "buttonHintLoader")
        tryVerify(() => addHint.item && addHint.item.opened, 3000)
        compare(findChild(addHint.item.contentItem, "hintLabel").text, "New entry")
        compare(findChild(addHint.item.contentItem, "hintKeys").text, Shown.hint("Ctrl+N"))
        compare(add.Accessible.description, Shown.hint("Ctrl+N"))
        const lock = named("sidebarLockButton")
        mouseMove(lock, lock.width / 2, lock.height / 2)
        verify(!addHint.active, "the hint leaves with the pointer")
        const lockHint = findChild(lock, "buttonHintLoader")
        tryVerify(() => lockHint.item && lockHint.item.opened, 3000)
        compare(findChild(lockHint.item.contentItem, "hintKeys").text, Shown.hint("Ctrl+L"))
        const sync = named("sidebarSyncButton")
        mouseMove(sync, sync.width / 2, sync.height / 2)
        const syncHint = findChild(sync, "buttonHintLoader")
        tryVerify(() => syncHint.item !== null, 1000)
        compare(syncHint.item.delay, 0, "moving to the next control shows its hint at once")
        compare(findChild(syncHint.item.contentItem, "hintKeys").text, "F5")
        mouseMove(named("mainEntryList"), 5, 5)
        tryVerify(() => !syncHint.active, 1000)
    }

    function test_duplicate_dialog_opens_the_saved_entry_or_keeps_editing() {
        settle()
        main.showDuplicate("/Work/GitHub", "This entry already exists. Open it from the list to change it.")
        settle()
        verify(main.duplicateOpen)
        press("duplicateKeepEditing")
        verify(!main.duplicateOpen)
        main.showDuplicate("/Work/GitLab", "This entry already exists.")
        settle()
        press("duplicateOpenSaved")
        settle()
        compare(main.selectedPath, "/Work/GitLab")
        compare(main.detailsTab, "details")
    }
    function test_search_field_uses_the_shared_magnifier_icon() {
        const icon = named("searchIcon")
        verify(icon !== null)
        verify(icon.width >= 15 && icon.height >= 15)
        compare(icon.children.length, 2)
        const lens = icon.children[0]
        const handle = icon.children[1]
        verify(lens.radius > 0 && lens.border.width > 0)
        verify(handle.rotation === 45, "the handle points down and to the right")
    }

    function test_note_text_matches_arrive_after_typing_and_show_in_the_list() {
        main.selectSection("passwords")
        fake.searchPending = true
        main.searchText = "colosseum"
        settle()
        const list = named("mainEntryList")
        compare(list.count, 0)
        verify(!effectivelyVisible(named("mainEmptyState")), "nothing is called missing while the notes are still searched")
        const asked = fake.last("searchEntries")
        compare(asked[2].slice().sort(), ["/Personal/Mail", "/Work/GitHub", "/Work/GitLab"], "the search names every entry so the note text can be read")
        fake.noteMatches = ["/Personal/Mail"]
        fake.searchPending = false
        fake.searchReady()
        settle()
        compare(list.count, 1, "a match in the note text shows without typing again")
        compare(main.filtered().map(entry => entry.path), ["/Personal/Mail"])
        fake.noteMatches = []
        fake.searchReady()
        settle()
        verify(effectivelyVisible(named("mainEmptyState")), "once the answer is in, an empty result says so")
        main.searchText = ""
    }

    function test_typing_a_word_from_the_open_note_keeps_it_open() {
        main.selectSection("passwords")
        main.selectEntry("/Personal/Mail")
        settle()
        fake.searchPending = true
        main.searchText = "colosseum"
        settle()
        compare(main.selectedPath, "/Personal/Mail", "the open entry stays while its note text is searched")
        fake.noteMatches = ["/Personal/Mail"]
        fake.searchPending = false
        fake.searchReady()
        settle()
        compare(main.selectedPath, "/Personal/Mail")
        compare(named("mainEntryList").count, 1)
        fake.noteMatches = []
        fake.searchReady()
        settle()
        compare(main.selectedPath, "", "an entry that no longer matches is closed when the answer comes")
        main.searchText = ""
    }

    function test_ticking_a_checklist_item_saves_it_through_the_core_and_a_masked_note_cannot_be_ticked() {
        const note = { "title": "Trip", "url": "", "username": "", "group": "", "path": "/Trip", "kind": "note", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "note" }
        main.setEntries(entries().concat([note]), ["Work", "Personal"])
        main.selectSection("passwords")
        main.selectEntry("/Trip")
        const source = "# Rome\n- [x] Passport\n- [ ] Tickets"
        const details = { "name": "notes", "label": "Notes", "value": source, "shown": source, "masked": "••••••••••", "secret": false, "multiline": true, "markdown": true, "revision": "rev-1" }
        main.setDetails("/Trip", [details], [], "", 0)
        settle()
        const panel = named("detailsMarkdownNote")
        tryVerify(() => panel !== null && findChild(panel, "markdownUnchecked") !== null, 3000)
        const open = findChild(panel, "markdownUnchecked")
        mouseClick(findChild(open, "markdownTaskBox"))
        compare(fake.last("markTask"), ["markTask", "/Trip", "rev-1", 2, true, "Tickets"])
        mouseClick(findChild(findChild(panel, "markdownUnchecked"), "markdownTaskBox"))
        compare(fake.count("markTask"), 1, "a second click while the first one saves sends nothing")
        const loads = fake.count("loadDetails")
        main.mutationFinished("Marked “Tickets” as done")
        verify(main.detailsLoaded, "the note stays on screen while it reloads")
        compare(fake.count("loadDetails"), loads + 1)
        verify(findChild(panel, "markdownUnchecked") !== null, "the same note keeps its place")
        main.setDetails("/Trip", [Object.assign({}, details, { "value": source.replace("- [ ] Tickets", "- [x] Tickets"), "revision": "rev-2" })], [], "", 0)
        settle()
        tryVerify(() => findChild(panel, "markdownUnchecked") === null, 3000, "the box shows the saved state")
        findChild(panel, "markdownChecked").Accessible.toggleAction()
        compare(fake.last("markTask"), ["markTask", "/Trip", "rev-2", 1, false, "Passport"], "a screen reader can untick it too")
        main.setDetails("/Trip", [details], [], "", 0)
        settle()

        main.setDetails("/Trip", [Object.assign({}, details, { "secret": true })], [], "", 0)
        settle()
        verify(!findChild(panel, "detailsMarkdown").visible, "a protected note stays masked")
        compare(findChild(panel, "markdownUnchecked"), null, "a masked note shows no box to tick")
        panel.shown = true
        tryVerify(() => findChild(panel, "markdownUnchecked") !== null, 3000)
        const ticks = fake.count("markTask")
        mouseClick(findChild(findChild(panel, "markdownUnchecked"), "markdownTaskBox"))
        compare(fake.count("markTask"), ticks + 1, "a shown protected note can be ticked")

        main.setDetails("/Trip", [Object.assign({}, details, { "revision": "" })], [], "", 0)
        settle()
        tryVerify(() => findChild(panel, "markdownUnchecked") !== null, 3000)
        mouseClick(findChild(findChild(panel, "markdownUnchecked"), "markdownTaskBox"))
        compare(fake.count("markTask"), ticks + 1, "without a loaded revision nothing is saved")
    }

    function test_a_copy_is_confirmed_on_its_button_even_when_the_details_reload() {
        main.selectSection("passwords")
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        const copy = named("detailsCopyButton:username")
        verify(copy !== null && !copy.confirmed)
        fake.copyHook = () => main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        press("detailsCopyButton:username")
        fake.copyHook = null
        compare(fake.last("copyValue")[1], "octocat")
        verify(named("detailsCopyButton:username").confirmed, "the pressed button shows a check")
        verify(!named("detailsCopyButton:website:1").confirmed, "only the pressed one")
        main.reloadStatus()
        main.reloadSettings()
        main.showMessage("Username copied", false)
        main.setEntries(entries(), ["Work", "Personal"])
        settle()
        verify(named("detailsCopyButton:username").confirmed, "status, settings and list updates keep the check")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        verify(named("detailsCopyButton:username").confirmed, "a reload of the fields keeps the check")
        main.selectEntry("/Work/GitLab")
        main.setDetails("/Work/GitLab", detailsFieldsForTest(), [], "", 0)
        settle()
        verify(!named("detailsCopyButton:username").confirmed, "another entry starts without a check")
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "", 0)
        settle()
        tryVerify(() => !named("detailsCopyButton:username").confirmed, 3000, "the check goes away by itself")
    }

    function test_a_formatted_note_reads_copies_and_asks_before_opening_a_link() {
        const note = { "title": "Trip", "url": "", "username": "", "group": "", "path": "/Trip", "kind": "note", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "note" }
        main.setEntries(entries().concat([note]), ["Work", "Personal"])
        main.selectSection("passwords")
        main.selectEntry("/Trip")
        const source = "# Rome\n- [x] Passport\nBook [the tour](https://tours.example.com)\n[Mail me](mailto:me@example.com)"
        main.setDetails("/Trip", [{ "name": "notes", "label": "Notes", "value": source, "shown": source, "masked": "••••••••••", "secret": false, "multiline": true, "markdown": true }], [], "", 0)
        settle()
        const panel = named("detailsMarkdownNote")
        tryVerify(() => panel !== null && effectivelyVisible(panel), 3000, "the formatted note is shown")
        verify(named("detailsValue:notes") === null, "the raw note row is replaced")
        const rendered = fake.last("markdown")
        verify(/^#[0-9a-f]{6}$/.test(rendered[2]) && /^#[0-9a-f]{6}$/.test(rendered[3]), "the theme colours go to the renderer")
        const heading = findChild(panel, "markdownHeading")
        verify(heading !== null && heading.text.indexOf("Rome") >= 0)
        verify(findChild(panel, "markdownChecked") !== null, "a done item shows its mark")
        press("detailsMarkdownCopyText")
        compare(fake.last("copyValue")[2], "Notes copied")
        compare(fake.last("copyValue")[1], source.replace(/[#*]/g, "").trim(), "Copy text copies the text without Markdown")
        press("detailsMarkdownCopySource")
        compare(fake.last("copyValue")[1], source, "Copy Markdown copies the source")

        const paragraphs = []
        const stack = [panel]
        while (stack.length > 0) {
            const current = stack.pop()
            if (current.objectName === "markdownParagraph") paragraphs.push(current)
            stack.push(...current.children)
        }
        const web = paragraphs.find(paragraph => paragraph.text.indexOf("tour") >= 0)
        web.linkActivated("0")
        const dialog = findChild(main, "detailsLinkDialog")
        tryVerify(() => dialog.opened, 3000, "a link asks first")
        compare(findChild(dialog, "markdownLinkTarget").text, "https://tours.example.com")
        verify(fake.last("openUrl") === null, "nothing opens before the answer")
        findChild(dialog, "markdownLinkOpen").clicked()
        compare(fake.last("openUrl"), ["openUrl", "https://tours.example.com"])
        const mail = paragraphs.find(paragraph => paragraph.text.indexOf("Mail me") >= 0)
        mail.linkActivated("1")
        tryVerify(() => dialog.opened, 3000, "a mail link asks too")
        verify(findChild(dialog, "markdownLinkOpen") === null || !findChild(dialog, "markdownLinkOpen").visible, "only web links open")
        findChild(dialog, "markdownLinkCopy").clicked()
        compare(fake.last("copyValue")[1], "mailto:me@example.com")
        compare(fake.last("copyValue")[2], "Link copied")
        compare(fake.count("openUrl"), 1)
    }

    function test_a_protected_formatted_note_stays_masked_until_shown() {
        const note = { "title": "Diary", "url": "", "username": "", "group": "", "path": "/Diary", "kind": "note", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "note" }
        main.setEntries(entries().concat([note]), ["Work", "Personal"])
        main.selectSection("passwords")
        main.selectEntry("/Diary")
        main.setDetails("/Diary", [{ "name": "notes", "label": "Notes", "value": "# Secret plan", "shown": "# Secret plan", "masked": "••••••••••", "secret": true, "multiline": true, "markdown": true }], [], "", 0)
        settle()
        tryVerify(() => named("detailsMarkdownMasked") !== null && effectivelyVisible(named("detailsMarkdownMasked")), 3000, "the protected note is masked")
        verify(!effectivelyVisible(named("detailsMarkdown")), "nothing of the note is shown")
        press("detailsMarkdownShow")
        verify(effectivelyVisible(named("detailsMarkdown")))
        verify(!effectivelyVisible(named("detailsMarkdownMasked")))
        press("detailsMarkdownCopySource")
        compare(fake.last("copyValue")[2], "Notes copied. The clipboard clears in 15 seconds.", "a protected note is copied as a secret")
        main.selectEntry("/Work/GitHub")
        main.selectEntry("/Diary")
        main.setDetails("/Diary", [{ "name": "notes", "label": "Notes", "value": "# Secret plan", "shown": "# Secret plan", "masked": "••••••••••", "secret": true, "multiline": true, "markdown": true }], [], "", 0)
        settle()
        verify(effectivelyVisible(named("detailsMarkdownMasked")), "another entry hides it again")
    }

    function detailsFieldsForTest() {
        return [
            { "name": "username", "label": "Username", "value": "octocat", "shown": "octocat", "masked": "octocat", "secret": false, "multiline": false },
            { "name": "password", "label": "Password", "value": null, "shown": "••••••••••", "masked": "••••••••••", "secret": true, "multiline": false },
            { "name": "website:1", "label": "Website", "value": "https://github.com", "shown": "https://github.com", "masked": "https://github.com", "secret": false, "multiline": false }
        ]
    }

    function test_the_only_entry_is_shown_right_away() {
        const only = { "title": "Testing", "url": "", "username": "", "group": "", "path": "/Testing", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" }
        main.setEntries([only], [])
        settle()
        compare(main.selectedPath, "/Testing", "a vault with one entry opens it instead of an empty details pane")
        verify(!effectivelyVisible(named("detailsEmpty")))
        const row = named("entryRow:Testing")
        const title = findChild(row, "entryTitle")
        const middle = title.mapToItem(row, 0, title.height / 2).y
        verify(Math.abs(middle - row.height / 2) <= 1, "a row without a subtitle centres its title: " + middle + " of " + row.height)
    }

    function test_details_pane_shows_only_the_placeholder_when_nothing_is_selected() {
        settle()
        compare(main.selectedPath, "")
        compare(main.detailsLoading, false)
        verify(effectivelyVisible(named("detailsEmpty")))
        verify(!effectivelyVisible(named("detailsTab")))
        verify(!effectivelyVisible(named("historyTab")))
        verify(!effectivelyVisible(named("mainDetails")))
        verify(!effectivelyVisible(named("detailsEditButton")))
        verify(named("detailsDeleteButton") === null, "the details view has no Move to trash")
        verify(named("detailsIcon") === null || !effectivelyVisible(named("detailsIcon")))
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "482913", 2000000030)
        settle()
        verify(named("mainDetails").visible)
        verify(!named("detailsEmpty").visible)
        main.selectedPath = ""
        settle()
        verify(effectivelyVisible(named("detailsEmpty")))
        verify(!effectivelyVisible(named("mainDetails")))
        compare(main.detailsLoading, false)
        compare(main.detailsLoaded, false)
        compare(Object.keys(main.detailsEntry).length, 0)
    }

    function test_edit_is_a_header_action_and_move_to_trash_lives_in_the_editor() {
        main.width = 720
        main.height = 480
        settle()
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "482913", 2000000030)
        settle()
        const edit = named("detailsEditButton")
        const title = named("detailsTitle")
        const column = named("detailsColumn")
        verify(effectivelyVisible(edit))
        verify(named("detailsDeleteButton") === null, "the details view has no Move to trash")
        const editMiddle = edit.mapToItem(main.contentItem, 0, edit.height / 2).y
        const titleTop = title.mapToItem(main.contentItem, 0, 0).y
        verify(editMiddle >= titleTop - 8 && editMiddle <= titleTop + title.height + 8, "Edit sits in the header next to the title")
        verify(edit.mapToItem(main.contentItem, edit.width, 0).x <= column.mapToItem(main.contentItem, column.width, 0).x + 0.5)
        click(edit)
        compare(fake.last("editEntry"), ["editEntry", "/Work/GitHub"])
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "secret", "urls": "https://github.com", "notes": "", "totp": "" }, "1", [])
        settle()
        const trash = named("entryTrashButton")
        const pane = named("detailsPane")
        verify(effectivelyVisible(trash))
        const bottom = pane.mapToItem(main.contentItem, 0, pane.height).y
        const right = pane.mapToItem(main.contentItem, pane.width, 0).x
        verify(trash.mapToItem(main.contentItem, 0, trash.height).y <= bottom + 0.5, "Move to trash is inside the pane")
        verify(trash.mapToItem(main.contentItem, 0, trash.height).y >= bottom - 40, "Move to trash sits at the bottom")
        const left = pane.mapToItem(main.contentItem, 0, 0).x
        verify(trash.mapToItem(main.contentItem, 0, 0).x <= left + 40, "Move to trash sits at the left, away from Save")
        const save = named("saveEntryButton")
        verify(save.mapToItem(main.contentItem, 0, save.height).y <= pane.mapToItem(main.contentItem, 0, 0).y + 80, "Save is in the editor header")
        click(trash)
        compare(fake.last("deleteEntries"), ["deleteEntries", JSON.stringify(["/Work/GitHub"])])
        verify(!main.editing)
    }

    function test_narrow_window_keeps_the_long_label_wrapped_and_actions_fitting() {
        const source = "Lock when the screen locks or the computer sleeps"
        const translated = qsTranslate("MainWindow", source)
        if (translated === source) {
            return
        }
        main.width = 720
        main.height = 480
        main.selectSection("settings")
        settle()
        const label = item(translated)
        verify(label !== null, "the long setting label is shown")
        const sidebar = named("sidebar")
        const labelPos = label.mapToItem(main.contentItem, 0, 0)
        const sidebarRight = sidebar.mapToItem(main.contentItem, sidebar.width, 0).x
        verify(labelPos.x >= sidebarRight - 0.5, "the label starts inside the settings pane")
        verify(labelPos.x + label.width <= main.width + 0.5, "the label fits inside the window")
        verify(label.height + 0.5 >= label.contentHeight, "the wrapped label is not clipped vertically")
        verify(label.lineCount >= 1)
        main.selectSection("passwords")
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", detailsFieldsForTest(), [], "482913", 2000000030)
        settle()
        verify(named("detailsOpenButton") === null)
        const edit = named("detailsEditButton")
        const pane = named("detailsPane")
        verify(edit && pane)
        verify(effectivelyVisible(edit))
        const left = pane.mapToItem(main.contentItem, 0, 0).x
        verify(edit.mapToItem(main.contentItem, 0, 0).x >= left - 0.5)
        verify(edit.mapToItem(main.contentItem, edit.width, 0).x <= left + pane.width + 0.5, "Edit fits in the details pane")
    }

    function test_every_settings_label_starts_on_the_same_x() {
        main.selectSection("settings")
        settle()
        const labels = ["Shortcut", "Start at login", Qt.platform.os === "osx" ? "Show icon in the menu bar" : "Show icon in the tray", "Language", "Quit Tessera", "Lock after", "Lock when the screen locks or the computer sleeps", "Clear copied passwords after", "Change master password"]
        let expected = -1
        for (const text of labels) {
            let found = null
            const stack = [main.contentItem]
            while (stack.length > 0) {
                const current = stack.pop()
                if (current.text === text && current.visible && current.color !== undefined) {
                    found = current
                    break
                }
                stack.push(...current.children)
            }
            verify(found !== null, "missing settings label " + text)
            const x = found.mapToItem(main.contentItem, 0, 0).x
            if (expected < 0) {
                expected = x
            }
            compare(x, expected, "label starts on the content edge: " + text)
        }
    }

    function test_the_language_value_sits_on_the_right_edge_of_its_row() {
        main.selectSection("settings")
        settle()
        const picker = named("languagePicker")
        verify(picker !== null)
        const row = picker.mapToItem(main.contentItem, 0, 0)
        const children = descendants(picker).filter(current => current.visible && current.text !== undefined && current.text.length > 0)
        const label = children.find(current => current.text === qsTranslate("MainWindow", "Language"))
        const value = children.find(current => current.text === picker.value)
        const chevron = children.find(current => current.text === "▾")
        verify(label !== null && value !== null && chevron !== null)
        const labelPos = label.mapToItem(main.contentItem, 0, 0)
        const valuePos = value.mapToItem(main.contentItem, 0, 0)
        const chevronPos = chevron.mapToItem(main.contentItem, 0, 0)
        verify(labelPos.x <= row.x + 48, "the language label starts at the row's content edge")
        verify(valuePos.x > row.x + picker.width / 2, "the current language sits on the right")
        verify(chevronPos.x >= valuePos.x + value.width - 0.5, "the chevron follows the value")
        verify(chevronPos.x + chevron.width <= row.x + picker.width - 10, "the selector shares the right edge with other controls")
        const toggle = named("lockOnScreenLockToggle")
        verify(toggle !== null)
        const toggleRight = toggle.mapToItem(main.contentItem, toggle.width, 0).x
        verify(Math.abs((chevronPos.x + chevron.width) - toggleRight) <= 8, "the selector and the switches end on the same right edge")
    }

    function test_opening_a_tessera_file_opens_the_import_at_its_password_step() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false })
        main.reloadStatus()
        main.openImport("/tmp/opened.tessera")
        settle()
        compare(main.section, "importExport")
        compare(main.pendingImportPath, "/tmp/opened.tessera")
        fake.info = Object.assign({}, fake.info, { "unlocked": true })
        main.reloadStatus()
        settle()
        compare(main.pendingImportPath, "")
        const view = named("mainImportExport")
        compare(view.stage, "credentials")
        compare(view.source, "tessera")
        compare(view.filePath, "/tmp/opened.tessera")
        verify(named("importExportBack").visible, "the embedded import flow has a back button")
        verify(named("importExportCancel").visible, "the embedded import flow has a cancel button")
        main.setImportPreview({ "format": "tessera-backup", "source": "tessera", "needsPassword": true, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] })
        compare(view.stage, "preview")
        main.setImportReport({ "activity": "a1", "added": 1, "duplicates": 0, "renamed": 0, "skipped": [] })
        compare(view.stage, "summary")
        main.exportFinished("Exported to /tmp/out.tessera")
        compare(view.stage, "home")
        compare(main.messageText, "Exported to /tmp/out.tessera")
    }

    function test_import_sources_come_from_the_backend_and_found_profiles_are_offered() {
        fake.sources = fake.sources.concat([
            { "id": "firefox-device", "origin": "device", "path": "/home/person/.mozilla/firefox/abc.default-release", "installed": true },
            { "id": "chrome-device", "origin": "device", "path": "/home/person/.config/google-chrome/Default", "installed": true }
        ])
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        verify(view.visible)
        press("importButton")
        settle()
        compare(view.stage, "source")
        compare(view.sources.length, 9)
        verify(named("importSourceChrome") !== null)
        verify(named("importSourceFirefox") !== null)
        verify(named("importSourceApple") !== null)
        verify(!view.browsersExpanded)
        verify(!named("importSourceChrome").parent.visible)
        verify(!named("importSourceFirefox").parent.visible)
        verify(named("importSourceApple").parent.visible)
        press("importSourceFirefoxDevice")
        compare(view.source, "firefox-device")
        compare(fake.last("previewImport"), ["previewImport", "/home/person/.mozilla/firefox/abc.default-release", "", ""])
        view.reset()
        press("importSourceChromeDevice")
        compare(view.source, "chrome-device")
        compare(view.stage, "pick")
    }

    function test_installed_browsers_are_grouped_first_with_icons_and_hints() {
        fake.sources = [
            { "id": "tessera", "origin": "file", "path": "", "installed": false },
            { "id": "brave-device", "origin": "file", "path": "", "installed": true, "helpKey": "import_source_brave_subtitle" },
            { "id": "firefox-device", "origin": "device", "path": "/home/person/.mozilla/firefox/abc.default-release", "installed": true, "helpKey": "import_source_firefox_device_subtitle" },
            { "id": "chrome", "origin": "file", "path": "", "installed": false }
        ]
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        verify(view.visible)
        press("importButton")
        settle()
        compare(view.stage, "source")
        compare(view.installedSources.length, 2)
        compare(view.otherSources.length, 2)
        compare(view.toolSources.length, 1)
        compare(view.hiddenBrowserSources.length, 1)
        verify(named("importSourceBraveDevice") !== null)
        verify(named("importSourceFirefoxDevice") !== null)
        verify(named("importOtherBrowsers") !== null)
        verify(!named("importSourceChrome").parent.visible)
        verify(view.sourceIcon("brave-device").toString().endsWith("source-brave.svg"))
        press("importSourceBraveDevice")
        compare(view.source, "brave-device")
        compare(view.stage, "pick")
        compare(view.sourceHelpKey, "import_source_brave_subtitle")
        compare(view.sourceHelpText(view.sourceHelpKey), "Brave → Settings → Passwords → Export")
        compare(view.sourceHelpText("import_source_firefox_device_subtitle"), "Reads saved logins from Firefox on this computer")
        view.reset()
        press("importButton")
        settle()
        press("importOtherBrowsers")
        verify(view.browsersExpanded)
        verify(named("importSourceChrome").parent.visible)
        press("importSourceChrome")
        compare(view.source, "chrome")
        compare(view.stage, "pick")
        compare(view.sourceIcon("chrome").toString().endsWith("source-chrome.svg"), true)
    }

    function test_every_source_has_a_logo_and_firefox_profiles_are_chosen_inside_the_source() {
        fake.sources = [
            {
                "id": "firefox-device", "logo": "firefox", "origin": "device",
                "path": "/home/person/.mozilla/firefox/aaa.default-release", "installed": true,
                "helpKey": "import_source_firefox_device_subtitle",
                "profiles": [
                    { "name": "Default", "path": "/home/person/.mozilla/firefox/aaa.default-release" },
                    { "name": "Work", "path": "/home/person/.mozilla/firefox/bbb.work" }
                ]
            },
            { "id": "tessera", "logo": "tessera", "origin": "file", "path": "", "installed": false },
            { "id": "chrome", "logo": "chrome", "origin": "file", "path": "", "installed": false }
        ]
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        verify(view.visible)
        press("importButton")
        settle()
        compare(view.stage, "source")
        const logos = ["tessera", "keepassxc", "1password", "bitwarden", "apple", "chrome", "chromium", "firefox", "librewolf", "brave", "vivaldi", "edge", "opera", "samsung-internet", "duckduckgo", "vanadium"]
        for (let index = 0; index < logos.length; ++index) {
            verify(view.sourceIcon(logos[index]).toString().endsWith("source-" + logos[index] + ".svg"), logos[index])
        }
        press("importSourceFirefoxDevice")
        compare(view.stage, "profile")
        compare(view.source, "firefox-device")
        verify(named("importProfile_0") !== null)
        verify(named("importProfile_1") !== null)
        compare(named("importProfile_0").text, "Default")
        compare(named("importProfile_1").text, "Work")
        press("importProfile_1")
        compare(view.filePath, "/home/person/.mozilla/firefox/bbb.work")
        compare(fake.last("previewImport"), ["previewImport", "/home/person/.mozilla/firefox/bbb.work", "", ""])
    }

    function test_header_back_sits_left_of_title_and_other_browsers_expands_in_place() {
        fake.sources = [
            { "id": "tessera", "logo": "tessera", "origin": "file", "path": "", "installed": false },
            { "id": "chrome", "logo": "chrome", "origin": "file", "path": "", "installed": false },
            { "id": "firefox", "logo": "firefox", "origin": "file", "path": "", "installed": false }
        ]
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        view.embedded = false
        wait(40)
        const back = named("importExportBack")
        const title = named("importExportTitle")
        verify(back !== null && title !== null)
        verify(back.x < title.x, "back arrow sits to the left of the title")
        verify(Math.abs((back.y + back.height / 2) - (title.y + title.height / 2)) < 12, "back arrow and title share the header line")
        press("importButton")
        settle()
        compare(view.stage, "source")
        verify(!view.browsersExpanded)
        compare(view.toolSources.length, 1)
        compare(view.hiddenBrowserSources.length, 2)
        press("importOtherBrowsers")
        verify(view.browsersExpanded)
        verify(named("importSourceChrome").parent.visible)
        verify(named("importSourceFirefox").parent.visible)
        press("importOtherBrowsers")
        verify(!view.browsersExpanded)
        verify(!named("importSourceChrome").parent.visible)
        press("importExportBack")
        compare(view.stage, "home")
    }

    function test_journal_lists_locked_saves_imports_and_exports() {
        fake.prefs = Object.assign({}, fake.prefs, { "language": "ru" })
        main.reloadSettings()
        main.selectSection("activity")
        settle()
        main.setActivity([
            { "id": "act-inbox", "action": "inbox", "time": 1797456700000, "device": "Phone", "format": "", "outcome": "Saved \"Mail\"", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null },
            { "id": "act-import", "action": "import", "time": 1797456600000, "device": "Laptop", "format": "keepass-xml", "outcome": "1 added, 0 replaced, 0 copied, 0 updated, 0 skipped, 0 copies skipped, 0 left in recycle bin", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }
        ])
        settle()
        compare(main.section, "activity")
        verify(named("activityBack").visible, "the journal leads back to Settings")
        compare(named("mainActivity").dateLocale.name.substr(0, 2), "ru")
        verify(item("Saved while locked") !== null)
        verify(item("Saved “Mail” to Tessera") !== null)
        verify(item("Import") !== null)
        verify(item("1 entry added") !== null)
        const list = named("activityList")
        const title = named("mainActivity").mapToItem(main.contentItem, 0, 0).y
        verify(list.mapToItem(main.contentItem, 0, 0).y - title < 80, "the journal card starts under the title, not in the middle of the window")
        main.setActivity(Array.from({ "length": 60 }, (_, index) => ({ "id": "act-" + index, "action": "inbox", "time": 1797456700000 - index, "device": "Phone", "format": "", "outcome": "Saved \"Mail\"", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null })))
        settle()
        const bar = Array.from(list.parent.children).find(child => child.thickness !== undefined)
        verify(bar && bar.visible && bar.mapToItem(list, 0, 0).x >= list.width, "the scrollbar stands beside the card, not on its edge")
    }

    function test_select_all_takes_what_the_search_shows() {
        main.searchText = "GitHub"
        main.selectedPaths = []
        settle()
        compare(main.filtered().length, 1)
        main.selectAllVisible()
        compare(main.selectedPaths, ["/Work/GitHub"])
        main.searchText = ""
        settle()
        compare(main.filtered().length, 3)
        main.selectAllVisible()
        compare(main.selectedPaths.length, 3)
        main.clearSelection()
    }

    function test_clearing_secrets_clears_the_typed_passwords() {
        main.selectSection("passwords")
        settle()
        const field = named("mainUnlockPassword")
        const unlock = named("mainUnlockButton")
        verify(field !== null && unlock !== null)
        field.text = "correct horse battery"
        settle()
        verify(unlock.enabled, "the typed password enables Unlock")
        main.clearSecrets()
        settle()
        compare(field.text, "")
        verify(!unlock.enabled, "clearing secrets disables Unlock")
        compare(main.entries.length, 0)
        compare(main.selectedPath, "")
    }

    function test_keyboard_selection_reaches_the_last_entry() {
        for (let step = 0; step < 5; ++step) {
            main.moveSelection(1, false)
        }
        settle()
        compare(main.selectedPath, "/Personal/Mail")
    }

    function test_group_rename_and_create_validate_and_select_the_group() {
        main.currentGroup = "Work"
        settle()
        main.renameGroupFromMenu("Work")
        const dialog = findChild(main, "groupNameDialog")
        tryVerify(() => dialog.opened, 3000, "the rename dialog opens")
        main.groupDialogName = "Personal"
        press("groupDialogAccept")
        verify(dialog.opened, "a duplicate name keeps the dialog open")
        verify(item("This group already exists") !== null, "the duplicate name explains itself")
        compare(fake.last("renameGroup"), null)
        main.groupDialogName = "Job"
        settle()
        verify(item("This group already exists") === null, "the error disappears once the name is fixed")
        press("groupDialogAccept")
        compare(fake.last("renameGroup"), ["renameGroup", "Work", "Job"])
        tryVerify(() => !dialog.opened, 3000, "a valid rename closes the dialog")
        const renamed = entries().map(entry => Object.assign({}, entry, { "group": entry.group === "Work" ? "Job" : entry.group, "path": entry.path.replace("/Work/", "/Job/") }))
        main.setEntries(renamed, ["Job", "Personal"])
        settle()
        compare(main.currentGroup, "Job", "the renamed group stays selected")

        main.createGroupFromMenu()
        tryVerify(() => dialog.opened, 3000, "the create dialog opens")
        main.groupDialogName = "Archive"
        press("groupDialogAccept")
        compare(fake.last("createGroup"), ["createGroup", "Archive"])
        tryVerify(() => !dialog.opened, 3000, "a valid create closes the dialog")
        main.setEntries(renamed, ["Personal", "Archive", "Job"])
        settle()
        compare(main.currentGroup, "Archive", "a new group is selected and brought into view")
        verify(main.pendingGroupSelect === "")

        main.createGroupFromMenu()
        tryVerify(() => dialog.opened, 3000, "the create dialog opens again")
        main.groupDialogName = "x".repeat(65)
        press("groupDialogAccept")
        verify(dialog.opened, "an over-long name keeps the dialog open")
        verify(item("Group names are limited to 64 characters") !== null, "the over-long name explains itself")
        compare(fake.last("createGroup"), ["createGroup", "Archive"], "the over-long name is not sent")
        main.groupDialogName = "x".repeat(64)
        press("groupDialogAccept")
        compare(fake.last("createGroup"), ["createGroup", "x".repeat(64)])
        tryVerify(() => !dialog.opened, 3000, "a 64-character name is accepted")
    }

    function test_search_and_group_changes_drop_a_hidden_selection() {
        main.selectEntry("/Work/GitHub")
        settle()
        main.searchText = "Mail"
        settle()
        compare(main.selectedPath, "", "an entry hidden by the search is no longer selected")
        main.searchText = ""
        main.selectEntry("/Work/GitHub")
        settle()
        main.currentGroup = "Personal"
        settle()
        compare(main.selectedPath, "", "an entry in another group is no longer selected")
        main.searchText = "GitHub"
        settle()
        compare(main.filtered().length, 1, "search inside a group looks through every group")
        compare(main.filtered()[0].path, "/Work/GitHub")
        main.searchText = "zzzz"
        settle()
        verify(named("mainEmptyState").visible)
        compare(named("mainEmptyState").title, "Nothing matches “zzzz”")
        verify(named("mainEmptyState").actionText === "", "a search with no matches offers no group action")
    }

    function test_enter_shows_the_selected_entry_and_list_focus_is_visible() {
        main.selectEntry("/Work/GitHub")
        settle()
        const list = named("mainEntryList")
        list.forceActiveFocus()
        settle()
        verify(named("entryListFocus").visible, "the focused list draws a focus ring")
        keyClick(Qt.Key_Return)
        settle()
        compare(main.editing, false, "Enter opens the entry details, not the editor")
        compare(fake.last("editEntry"), null)
        compare(main.selectedPath, "/Work/GitHub")
    }

    function test_a_message_stays_while_the_pointer_is_over_it() {
        let timer = null
        for (let index = 0; index < main.data.length; ++index) {
            if (main.data[index].objectName === "messageTimer") {
                timer = main.data[index]
            }
        }
        verify(timer !== null, "the message timer exists")
        main.showMessage("Password copied", false)
        settle()
        verify(timer.running, "a message hides by itself")
        mouseMove(named("messageText"), 5, 5)
        tryVerify(() => !timer.running, 1000, "the pointer over the message keeps it")
        main.showMessage("Code copied", false)
        settle()
        verify(!timer.running, "a new message under the pointer waits too")
        mouseMove(named("mainEntryList"), 5, 5)
        tryVerify(() => timer.running, 1000, "leaving the message lets it hide again")
        compare(main.messageText, "Code copied")
    }

    function test_closing_a_dialog_gives_the_keyboard_back_to_where_it_was() {
        const list = named("mainEntryList")
        const dialog = findChild(main, "deleteConfirmDialog")
        main.selectedPaths = ["/Work/GitHub", "/Personal/Mail"]
        list.forceActiveFocus()
        settle()
        keyClick(Qt.Key_Delete)
        tryVerify(() => dialog.opened, 3000, "Delete asks first for several entries")
        verify(!list.activeFocus, "the dialog has the keyboard")
        keyClick(Qt.Key_Escape)
        tryVerify(() => !dialog.opened, 3000, "Escape closes the dialog")
        tryVerify(() => list.activeFocus, 3000, "the list has the keyboard again")
    }

    function test_the_list_focus_ring_follows_the_keyboard_not_the_mouse() {
        const list = named("mainEntryList")
        mouseClick(named("entryRow:GitHub"))
        settle()
        verify(list.activeFocus, "a click gives the list the keyboard")
        verify(!named("entryListFocus").visible, "a click draws no focus ring around the list")
        keyClick(Qt.Key_Down)
        settle()
        verify(named("entryListFocus").visible, "moving with the keyboard shows the focus ring")
        mouseClick(named("entryRow:GitHub"))
        settle()
        verify(!named("entryListFocus").visible, "the next click hides it again")
    }

    function test_typing_on_the_list_starts_a_search() {
        const list = named("mainEntryList")
        const input = named("searchInput")
        list.forceActiveFocus()
        settle()
        keyClick(Qt.Key_G)
        keyClick(Qt.Key_I)
        keyClick(Qt.Key_T)
        settle()
        verify(input.activeFocus, "the search field takes the keyboard")
        compare(input.text, "git")
        compare(main.searchText, "git")
        compare(main.filtered().map(entry => entry.title), ["GitHub", "GitLab"], "the list is filtered")
        keyClick(Qt.Key_Escape)
        compare(input.text, "", "Escape clears the search")
        verify(list.activeFocus, "and gives the keyboard back to the list")
        keyClick(Qt.Key_F, Qt.ControlModifier)
        keyClick(Qt.Key_Escape)
        verify(list.activeFocus, "Escape gives the keyboard back to the list")
        keyClick(Qt.Key_A, Qt.ControlModifier)
        compare(input.text, "", "shortcuts with Ctrl are not typed into the search")
    }

    function test_search_can_be_cleared_by_escape_and_its_clear_button_is_focusable() {
        const input = named("searchInput")
        verify(input.activeFocusOnTab, "Tab reaches the search field")
        input.forceActiveFocus()
        input.text = "git"
        settle()
        keyClick(Qt.Key_Escape)
        compare(input.text, "", "Escape clears the search field")
        compare(main.searchText, "")
        input.forceActiveFocus()
        input.text = "git"
        settle()
        keyClick(Qt.Key_Tab)
        tryVerify(() => named("clearSearchControl").activeFocus, 3000, "Tab reaches the clear button")
        keyClick(Qt.Key_Space)
        compare(input.text, "", "the clear button clears the search from the keyboard")
    }

    function test_clicking_a_group_chip_filters_the_list() {
        settle()
        mouseClick(named("maingroup:Work"), 12, 12)
        settle()
        compare(main.currentGroup, "Work")
        compare(main.filtered().length, 2)
        compare(main.filtered().every(entry => entry.group === "Work"), true)
        mouseClick(named("maingroup:Personal"), 12, 12)
        settle()
        compare(main.currentGroup, "Personal")
        compare(main.filtered().length, 1)
    }

    function test_narrow_passwords_keeps_a_usable_list_and_a_single_row_selection_bar() {
        main.width = 800
        main.height = 600
        main.selectedPaths = ["/Work/GitHub", "/Work/GitLab"]
        settle()
        verify(named("mainEntryList").width >= 250, "the list stays wide at 800: " + named("mainEntryList").width)
        verify(named("detailsPane").width >= 240, "the details pane stays usable: " + named("detailsPane").width)
        const bar = named("selectionBar")
        verify(bar.height <= 40, "the selection bar fits one row: " + bar.height)
        for (const controlName of ["selectionCount", "selectionSelectAll", "selectionMove", "selectionTrash", "selectionClear"]) {
            const control = named(controlName)
            verify(effectivelyVisible(control), controlName + " is visible")
            verify(control.mapToItem(bar, control.width, 0).x <= bar.width + 0.5, controlName + " stays inside the bar")
        }
    }

    function test_trash_and_health_load_again_after_a_lock() {
        for (const [section, call] of [["trash", "loadTrash"], ["health", "loadHealth"]]) {
            main.selectSection(section)
            settle()
            const loads = fake.count(call)
            fake.info = Object.assign({}, fake.info, { "unlocked": false })
            main.reloadStatus()
            main.clearSecrets()
            settle()
            fake.info = Object.assign({}, fake.info, { "unlocked": true })
            main.reloadStatus()
            settle()
            compare(fake.count(call), loads + 1, section + " loads again after the unlock")
            verify(named(section + "Loading").visible, section + " waits for its data")
            main.handleScreen(section, section === "trash" ? [] : { "reused": [], "weak": [] })
            settle()
            verify(!named(section + "Loading").visible, section + " leaves its loading state")
        }
    }

    function test_trash_and_health_have_loading_loaded_and_error_states() {
        main.selectSection("trash")
        settle()
        verify(named("trashLoading").visible, "trash shows a loading state before its data arrives")
        verify(!named("trashEmpty").visible, "trash does not claim to be empty while loading")
        main.handleScreen("error", { "screen": "trash", "message": "The Tessera daemon is not running" })
        settle()
        verify(named("trashError").visible)
        verify(item("The Tessera daemon is not running") !== null)
        press("trashRetry")
        verify(fake.count("loadTrash") >= 2, "Try again reloads the trash")
        main.handleScreen("loading", { "screen": "trash", "loading": true })
        main.handleScreen("loading", { "screen": "trash", "loading": false })
        main.handleScreen("trash", [])
        settle()
        verify(named("trashEmpty").visible)
        verify(!named("trashLoading").visible)
        verify(!named("trashError").visible)

        main.selectSection("health")
        settle()
        verify(named("healthLoading").visible, "password check shows a loading state before its result")
        verify(!named("healthEmpty").visible, "password check does not say all is good while loading")
        main.handleScreen("health", { "reused": [], "weak": [] })
        settle()
        verify(named("healthEmpty").visible)
        verify(named("healthEmpty").iconName === "check")
        main.setEntries([], [])
        settle()
        compare(named("healthEmpty").title, "No passwords to check yet", "without a single password nothing is praised")
        verify(!named("healthLoading").visible)
    }

    function test_entries_show_their_kind_tags_and_keep_accessible_names() {
        const note = { "title": "Wi-Fi", "url": "", "username": "home", "group": "Personal", "path": "/Personal/Wi-Fi", "kind": "note", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "wifi" }
        const tagged = { "title": "All tags", "url": "", "username": "", "group": "Personal", "path": "/Personal/All tags", "kind": "login", "hasPassword": true, "hasTotp": true, "totpPeriod": 30, "recent": 0, "tags": "note,card,ssh,wifi,app,totp,passkey,files" }
        main.width = 800
        main.setEntries(entries().slice(0, 2).concat([note, tagged]), ["Work", "Personal"])
        settle()
        verify(named("entryTag:wifi") !== null && named("entryTag:wifi").visible, "the Wi-Fi entry carries its tag")
        compare(named("entryRow:GitHub").Accessible.name, "GitHub, octocat")
        compare(named("entryRow:GitHub").Accessible.role, Accessible.Button)
        verify(named("entryRow:Wi-Fi").Accessible.name.indexOf("Wi-Fi") >= 0, "the tag is in the accessible name: " + named("entryRow:Wi-Fi").Accessible.name)
        const paletteComponent = Qt.createComponent(Qt.resolvedUrl("../TesseraPalette.qml"))
        verify(paletteComponent.status === Component.Ready, paletteComponent.errorString())
        const palette = paletteComponent.createObject(null)
        const cardPill = named("entryRow:All tags")
        const cardTag = descendants(cardPill).find(child => child.objectName === "entryTag:card")
        verify(cardTag !== undefined, "the card tag is drawn")
        const cardLabel = descendants(cardTag).find(child => child.text === "Card")
        verify(cardLabel !== undefined, "the card tag is labelled")
        compare(cardLabel.color.toString().toLowerCase(), String(palette.tagTint("card")).toLowerCase(), "the list uses the shared tag tints")
        const tint = cardLabel.color
        verify(Math.abs(cardTag.color.r - tint.r) < 0.01 && Math.abs(cardTag.color.g - tint.g) < 0.01 && Math.abs(cardTag.color.a - 0.14) < 0.01, "the tag chip is filled with its own tint: " + cardTag.color)
        palette.destroy()
        const tagRow = named("entryTagRow")
        const taggedRow = named("entryRow:All tags")
        verify(taggedRow !== null && tagRow !== null)
        verify(tagRow.mapToItem(taggedRow, tagRow.width, 0).x <= taggedRow.width - 8 + 1, "the tags stay inside the row: " + tagRow.mapToItem(taggedRow, tagRow.width, 0).x + " vs " + (taggedRow.width - 8))
        verify(named("entryTitle").width > 10, "the title keeps room next to the tags: " + named("entryTitle").width)
        main.chooseEntriesFor("Work")
        settle()
        compare(named("chooseRow:GitHub").Accessible.role, Accessible.CheckBox)
        compare(named("chooseRow:GitHub").Accessible.checked, true)
        main.chooseEntriesOpen = false
    }

    function test_choose_entries_fits_a_small_window_without_overlapping_the_footer() {
        main.width = 800
        main.height = 600
        main.chooseEntriesFor("Work")
        settle()
        const dialog = findChild(main, "chooseEntriesDialog")
        tryVerify(() => dialog.opened, 3000, "the choose dialog opens")
        const list = named("chooseList")
        const save = named("chooseSave")
        verify(dialog.height <= main.height, "the dialog fits the window: " + dialog.height)
        const listBottom = list.mapToItem(dialog.contentItem, 0, list.height).y
        const footerTop = save.mapToItem(dialog.contentItem, 0, 0).y
        verify(listBottom <= footerTop + 0.5, "the list ends above the buttons: " + listBottom + " vs " + footerTop)
        const row = named("chooseRow:GitHub")
        const title = descendants(row).find(child => child.text === "GitHub" && child.font && child.font.pixelSize > 0)
        const mark = descendants(row).find(child => child.objectName === "" && child.radius === child.width / 2 && child.width === 20)
        verify(title !== undefined, "the row shows its title")
        verify(mark !== undefined, "the row draws its selection mark")
        verify(title.mapToItem(row, 0, 0).x >= mark.mapToItem(row, mark.width, 0).x, "the title starts after the selection mark")
        verify(row.Accessible.role === Accessible.CheckBox && row.Accessible.name === "GitHub")
        main.chooseEntriesOpen = false
    }

    function test_saved_entry_refreshes_the_details_pane_title() {
        main.selectEntry("/Work/GitHub")
        settle()
        compare(main.detailsEntry.title, "GitHub")
        main.editorSaved("/Work/GitHub")
        const renamed = entries().map(entry => entry.path === "/Work/GitHub" ? Object.assign({}, entry, { "title": "GitHub renamed" }) : entry)
        main.setEntries(renamed, ["Work", "Personal"])
        settle()
        compare(main.detailsEntry.title, "GitHub renamed")
    }

    function test_a_new_entry_loads_its_details_once_the_list_has_it() {
        main.editorSaved("/Work/Fresh")
        main.mutationFinished("Saved")
        settle()
        verify(main.detailsLoading)
        const before = fake.count("loadDetails")
        main.setEntries(entries().concat([{ "path": "/Work/Fresh", "title": "Fresh", "group": "Work" }]), ["Work", "Personal"])
        settle()
        compare(fake.count("loadDetails"), before + 1, "the saved entry asks for its details")
        compare(fake.last("loadDetails"), ["loadDetails", "/Work/Fresh"])
        compare(main.detailsEntry.title, "Fresh")
    }

    function test_header_spans_the_page_and_the_group_menu_stays_inside() {
        main.selectedPaths = ["/Work/GitHub", "/Work/GitLab"]
        settle()
        const page = named("passwordsView")
        const bar = named("selectionBar")
        const search = named("mainSearch")
        const menuButton = named("groupMenuButton")
        compare(search.width, bar.width, "the search field spans the page like the selection bar")
        const barRight = bar.mapToItem(page, bar.width, 0).x
        const buttonRight = menuButton.mapToItem(page, menuButton.width, 0).x
        verify(Math.abs(buttonRight - barRight) <= 1, "the chip buttons end at the page edge")
        verify(search.mapToItem(page, 0, 0).x === bar.mapToItem(page, 0, 0).x, "the header starts at the page left edge")
    }

    function test_group_menu_keeps_inapplicable_actions_visible_with_a_reason() {
        main.currentGroup = main.ungrouped
        settle()
        press("groupMenuButton")
        const menu = findChild(main, "groupMenu")
        tryVerify(() => menu.opened, 3000, "the group menu opens")
        const rename = findChild(main, "groupRename")
        const deleteGroup = findChild(main, "groupDelete")
        const choose = findChild(main, "groupChooseEntries")
        verify(rename.visible && choose.visible && deleteGroup.visible, "the actions stay in the menu")
        verify(!rename.enabled && !choose.enabled && !deleteGroup.enabled, "they are disabled when General is chosen")
        const moveUp = findChild(main, "groupMoveUp")
        verify(moveUp.visible && !moveUp.enabled, "Move up stays visible but disabled at the top")
        main.currentGroup = "Work"
        settle()
        verify(rename.enabled && choose.enabled && deleteGroup.enabled, "the actions work on a real group")
        menu.close()
    }

    function test_partially_visible_group_chips_elide_inside_the_strip() {
        main.width = 760
        const groups = []
        for (let index = 0; index < 10; ++index) {
            groups.push("Group " + index)
        }
        main.setEntries(entries(), groups)
        settle()
        const list = named("maingroupList")
        let partial = null
        for (let index = 0; index < list.count; ++index) {
            const chip = list.itemAtIndex(index)
            if (chip && (chip.x < list.contentX || chip.x + chip.width > list.contentX + list.width)) {
                partial = chip
                break
            }
        }
        verify(partial !== null, "a chip is cut by the viewport edge")
        const labels = descendants(partial).filter(child => child.truncated !== undefined && child.text === partial.label)
        compare(labels.length, 1)
        verify(labels[0].truncated, "the cut chip ends with an ellipsis instead of a broken word")
        verify(labels[0].mapToItem(list, labels[0].width, 0).x <= list.width + 1, "the elided text stays inside the strip")
    }

    function test_search_marks_all_chips_and_picking_a_group_clears_the_search() {
        main.currentGroup = "Personal"
        settle()
        main.searchText = "Git"
        settle()
        verify(!named("maingroup:Personal").selected, "a group chip is not active while search covers all groups")
        verify(named("maingroup:").selected, "All is active while searching")
        mouseClick(named("maingroup:Work"), 12, 12)
        settle()
        compare(main.searchText, "", "picking a group leaves the search")
        compare(main.currentGroup, "Work")
        verify(named("maingroup:Work").selected, "the picked group is active again")
    }

    function test_choose_entries_is_keyboard_operable_and_titles_elide_before_the_group() {
        main.width = 800
        main.height = 600
        const long = { "title": "An extremely long entry title that keeps going", "url": "", "username": "person", "group": "Personal", "path": "/Personal/Long", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" }
        main.setEntries(entries().concat([long]), ["Work", "Personal"])
        settle()
        main.chooseEntriesFor("Work")
        settle()
        const dialog = findChild(main, "chooseEntriesDialog")
        tryVerify(() => dialog.opened, 3000, "the choose dialog opens")
        const search = named("chooseSearch")
        tryVerify(() => search.activeFocus, 3000, "the search has the cursor when the dialog opens")
        settle()
        keyClick(Qt.Key_Tab)
        settle()
        verify(named("chooseList").activeFocus, "Tab reaches the entries list")
        keyClick(Qt.Key_Down)
        settle()
        keyClick(Qt.Key_Space)
        settle()
        verify(main.chooseTicked["/Work/GitLab"] === undefined, "Space unticks the focused entry")
        const row = named("chooseRow:An extremely long entry title that keeps going")
        verify(row !== null, "the long entry is listed")
        const titleLabel = descendants(row).find(child => child.text === "An extremely long entry title that keeps going")
        const groupLabel = descendants(row).find(child => child.text === "Personal")
        verify(titleLabel !== undefined && groupLabel !== undefined, "the row shows its title and group")
        verify(titleLabel.mapToItem(row, titleLabel.width, 0).x <= groupLabel.mapToItem(row, 0, 0).x + 0.5, "the title ends before the group name")
        main.chooseEntriesOpen = false
    }

    function test_language_switch_reloads_the_open_entry_labels() {
        main.selectEntry("/Work/GitHub")
        settle()
        main.openHistory()
        settle()
        const detailsBefore = fake.count("loadDetails")
        const historyBefore = fake.count("loadHistory")
        fake.setLanguage("ru")
        settle()
        compare(fake.count("loadDetails"), detailsBefore + 1, "the open entry is reloaded with the new language")
        compare(fake.count("loadHistory"), historyBefore + 1, "the open history is reloaded with the new language")
        compare(fake.last("loadDetails")[1], "/Work/GitHub")
        compare(fake.last("loadHistory")[1], "/Work/GitHub")
    }

    function test_user_activity_reaches_the_backend() {
        main.userActivity()
        compare(fake.last("touch") !== null, true, "the main window reports input to the backend")
    }

    function test_a_message_floats_over_the_page_without_moving_it() {
        const page = named("passwordsView")
        const top = page.mapToItem(main.contentItem, 0, 0).y
        main.showMessage("Moved to the trash: GitHub")
        main.lastError = "The Tessera daemon is not running"
        settle()
        const message = named("messageText")
        const error = named("errorText")
        verify(effectivelyVisible(message) && effectivelyVisible(error))
        compare(page.mapToItem(main.contentItem, 0, 0).y, top, "the page does not move down when a message appears")
        const banners = named("messageBanners")
        verify(banners.mapToItem(main.contentItem, 0, banners.height).y <= main.height, "the messages stay inside the window")
        const spot = message.mapToItem(main.contentItem, 10, message.height / 2)
        const selected = main.selectedPath
        mouseClick(main.contentItem, spot.x, spot.y)
        settle()
        compare(main.selectedPath, selected, "a click on the message does not reach the list under it")
        click(named("messageTextClose"))
        click(named("errorTextClose"))
        settle()
        compare(main.messageText, "")
        compare(main.lastError, "")
        compare(page.mapToItem(main.contentItem, 0, 0).y, top, "nor up when it goes away")
    }

    function test_locked_screen_is_a_calm_centred_unlock_with_enter_and_a_show_toggle() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false })
        main.reloadStatus()
        settle()
        verify(!named("sidebar").visible, "the sidebar stays hidden while locked")
        verify(named("mainUnlock").visible)
        verify(named("unlockMark").visible, "the Tessera mark is shown")
        const field = named("mainUnlockPassword").field
        tryVerify(() => field.activeFocus, 3000, "the password field has the focus")
        const unlock = named("mainUnlockButton")
        verify(!unlock.enabled, "Unlock is disabled without a password")
        verify(item(qsTranslate("MainWindow", "Enter your master password")) !== null, "the disabled Unlock says why")
        verify(unlock.width >= named("mainUnlockPassword").width - 1, "the Unlock button spans the form like on Android")
        const unlockTop = unlock.mapToItem(main.contentItem, 0, 0).y
        field.text = "correct horse"
        settle()
        verify(unlock.enabled)
        compare(unlock.mapToItem(main.contentItem, 0, 0).y, unlockTop, "typing does not move the Unlock button")
        compare(named("unlockHint").opacity, 0, "the hint fades out while its line stays")
        compare(field.echoMode, TextInput.Password)
        press("mainUnlockPasswordReveal")
        settle()
        compare(field.echoMode, TextInput.Normal, "the reveal toggle shows the password")
        main.lastError = "Wrong password"
        settle()
        compare(named("unlockHint").text, "Wrong password", "the error takes the hint line, so nothing moves")
        compare(unlock.mapToItem(main.contentItem, 0, 0).y, unlockTop, "an error does not move the Unlock button")
        compare(field.selectedText, "correct horse", "a wrong password is selected, so typing replaces it")
        main.clearSecrets()
        settle()
        compare(named("mainUnlockPassword").field.echoMode, TextInput.Password, "a reopened field is masked again")
        named("mainUnlockPassword").field.text = "correct horse"
        settle()
        tryVerify(() => named("mainUnlockPassword").field.activeFocus, 3000, "the password can be typed at once")
        settle()
        keyClick(Qt.Key_Return)
        settle()
        compare(fake.last("unlock"), ["unlock", "correct horse"], "Enter in the field unlocks")
    }

    function test_a_wrong_password_before_the_unlock_is_gone_after_it() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false })
        main.reloadStatus()
        settle()
        main.lastError = "Wrong password"
        settle()
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        settle()
        compare(main.lastError, "")
        compare(named("errorText").text, "", "the unlocked window shows no error from the locked screen")
    }

    function test_a_window_that_starts_locked_is_compact_from_its_first_frame() {
        const fakeComponent = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml"))
        const lockedFake = fakeComponent.createObject(null)
        lockedFake.info = Object.assign({}, lockedFake.info, { "known": false, "vault": true, "unlocked": false })
        const component = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml"))
        const fresh = component.createObject(null, { "api": lockedFake })
        wait(50)
        verify(!fresh.visible, "the window waits for the vault status before it shows")
        lockedFake.info = Object.assign({}, lockedFake.info, { "known": true })
        fresh.reloadStatus()
        verify(fresh.visible, "it shows as soon as the status is known")
        compare(fresh.width, 460, "a locked start shows the small window")
        compare(fresh.height, fresh.wantedHeight)
        const listWidth = Math.min(1080, fresh.roomWidth)
        const listHeight = Math.min(720, fresh.roomHeight)
        lockedFake.info = Object.assign({}, lockedFake.info, { "unlocked": true })
        fresh.reloadStatus()
        tryCompare(fresh, "width", listWidth, 3000, "unlocking brings the size of the list")
        compare(fresh.height, listHeight)
        fresh.close()
        fresh.destroy()
        const openFake = fakeComponent.createObject(null)
        const open = component.createObject(null, { "api": openFake })
        open.reloadStatus()
        verify(open.visible)
        compare(open.width, listWidth, "an unlocked start shows the list size right away")
        compare(open.height, listHeight)
        open.close()
        open.destroy()
    }

    function test_the_locked_window_fits_its_form_and_gives_the_size_back_after_unlock() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false })
        main.reloadStatus()
        compare(named("windowContent").opacity, 0, "the old content is hidden before the window changes size")
        settle()
        tryCompare(main, "width", 460)
        tryCompare(main, "height", main.wantedHeight)
        tryCompare(named("windowContent"), "opacity", 1, 3000, "the unlock form shows once the size is final")
        verify(main.width < 600 && main.height < 460, "the locked window is compact: " + main.width + "x" + main.height)
        const form = named("mainUnlockPassword")
        const button = named("mainUnlockButton")
        const mark = named("unlockMark")
        verify(mark.mapToItem(main.contentItem, 0, 0).y >= 0, "the mark is inside the window")
        verify(button.mapToItem(main.contentItem, 0, button.height).y <= main.height, "the Unlock button is inside the window")
        verify(form.mapToItem(main.contentItem, form.width, 0).x <= main.width, "the field is inside the window")
        main.lastError = "Wrong password"
        settle()
        verify(button.mapToItem(main.contentItem, 0, button.height).y <= main.height, "an error under the field still fits")
        main.lastError = ""
        main.showMessage("The vault locked, so other devices can no longer connect. Pair them again after you unlock the vault.", true)
        settle()
        waitForRendering(named("mainUnlock"))
        verify(!effectivelyVisible(named("messageBanners")), "no floating message over the unlock form")
        const hint = named("unlockHint")
        verify(hint.visible && hint.text.indexOf("The vault locked") === 0, "the message takes the hint line: " + hint.text)
        verify(hint.mapToItem(main.contentItem, 0, hint.height).y <= button.mapToItem(main.contentItem, 0, 0).y, "the message sits above Unlock")
        tryCompare(main, "height", main.wantedHeight)
        verify(button.mapToItem(main.contentItem, 0, button.height).y <= main.height, "the wrapped message still fits")
        const tall = main.height
        main.messageText = ""
        settle()
        waitForRendering(named("mainUnlock"))
        tryVerify(() => main.height < tall, 3000, "the window shrinks back when the message goes")
        compare(main.height, main.wantedHeight)
        fake.info = Object.assign({}, fake.info, { "known": false })
        main.reloadStatus()
        settle()
        compare(main.width, 460, "a missed status check keeps the locked window compact")
        fake.info = Object.assign({}, fake.info, { "known": true })
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        compare(named("windowContent").opacity, 0, "the unlocked content waits for the size of the list")
        settle()
        tryCompare(main, "width", Math.min(1080, main.roomWidth))
        tryCompare(main, "height", Math.min(720, main.roomHeight))
        tryCompare(named("windowContent"), "opacity", 1, 3000)
    }

    function test_a_locked_window_at_the_edge_of_the_screen_unlocks_inside_it() {
        for (const [x, y] of [[0, 0], [main.screen.width - 460, main.screen.height - 400]]) {
            fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false })
            main.reloadStatus()
            tryCompare(main, "width", 460, 3000)
            main.x = x
            main.y = y
            fake.info = Object.assign({}, fake.info, { "unlocked": true })
            main.reloadStatus()
            tryCompare(main, "width", main.wantedWidth, 3000)
            verify(main.x >= 0 && main.y >= 0 && main.x + main.width <= main.screen.width && main.y + main.height <= main.screen.height, "the window stays on the screen: " + [main.x, main.y, main.width, main.height])
        }
    }

    function test_a_person_cannot_change_the_size_of_the_window() {
        for (const [info, width, height] of [[{ "vault": true, "unlocked": true }, 1080, 720], [{ "vault": true, "unlocked": false }, 460, 0], [{ "vault": false, "unlocked": false }, 880, 0]]) {
            fake.info = Object.assign({}, fake.info, info)
            main.reloadStatus()
            settle()
            tryVerify(() => main.width === main.wantedWidth && main.height === main.wantedHeight, 3000, JSON.stringify(info))
            compare(main.width, Math.min(width, main.roomWidth), "the window is smaller only when the screen has less room")
            if (height > 0) compare(main.height, Math.min(height, main.roomHeight))
            compare([main.minimumWidth, main.maximumWidth, main.minimumHeight, main.maximumHeight], [main.width, main.width, main.height, main.height], "no edge can be dragged " + JSON.stringify(info))
        }
        verify((main.flags & Qt.WindowMaximizeButtonHint) === 0 && (main.flags & Qt.WindowFullscreenButtonHint) === 0, "no maximise and no full screen button")
        verify((main.flags & Qt.WindowMinimizeButtonHint) !== 0 && (main.flags & Qt.WindowCloseButtonHint) !== 0)
    }

    function test_welcome_forms_mark_the_missing_field_and_restore_a_backup() {
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        main.welcomeMode = "choices"
        settle()
        verify(named("welcomeRestoreButton").visible, "the welcome screen offers to restore a backup")
        verify(named("welcomeLanguage") !== null, "a language choice exists before a vault does")
        verify(named("welcomeLanguage").text !== "System default", "the language button names a language")
        press("welcomeCreateButton")
        settle()
        verify(named("createPassword").field.activeFocus, "the master password field has the focus")
        named("createPassword").field.text = "correct horse"
        named("createRepeat").field.forceActiveFocus()
        named("createRepeat").field.text = "correct"
        settle()
        compare(named("createRepeat").issue, "", "no mismatch while the second field is still being typed")
        named("createPassword").field.forceActiveFocus()
        settle()
        compare(named("createRepeat").issue, "The passwords do not match", "the mismatch shows once the field is left")
        verify(named("createPasswordNote").text.length > 0 && named("createPassword").rated, "a strength hint follows the master password")
        named("createPassword").field.text = ""
        named("createRepeat").field.text = ""
        const before = fake.calls.length
        press("createSubmit")
        settle()
        compare(fake.calls.length, before, "nothing is created while the password is missing")
        compare(named("createPassword").issue, "Type a master password", "the missing field says so")
        verify(named("createPassword").field.activeFocus, "and gets the focus")
        named("createPassword").field.text = "correct horse"
        named("createRepeat").field.text = "correct horse"
        named("createRepeat").field.forceActiveFocus()
        settle()
        keyClick(Qt.Key_Return)
        compare(fake.last("initVault"), ["initVault", "correct horse", "correct horse", "", false, "", ""], "Enter creates the vault")
        main.welcomeMode = "choices"
        press("welcomeRestoreButton")
        settle()
        press("restoreSubmit")
        settle()
        verify(named("restoreFileIssue").visible, "Restore without a file says what is missing next to the file button")
        named("restorePassword").field.text = "correct horse"
        named("welcome").restorePath = "/tmp/backup.tessera"
        settle()
        press("restoreSubmit")
        compare(fake.last("restoreBackup"), ["restoreBackup", "/tmp/backup.tessera", "correct horse", ""])
        const file = named("restoreChoose")
        const password = named("restorePassword")
        main.wizardError = "This password does not open the backup."
        main.handleScreen("wizardField", "password")
        settle()
        compare(password.issue, "This password does not open the backup.", "a wrong password is marked at the password")
        verify(!file.invalid && !named("restoreFileIssue").visible && named("restoreError").text === "", "and only there")
        password.edited("correct")
        settle()
        compare(password.issue, "", "typing again takes the mark away")
        main.wizardError = "This file cannot be read"
        main.handleScreen("wizardField", "file")
        settle()
        verify(file.invalid && named("restoreFileIssue").visible, "a problem with the file is marked at the file")
        compare(named("restoreFileIssue").text, "This file cannot be read")
        verify(password.issue === "" && named("restoreError").text === "", "and only there")
        main.wizardError = "The daemon does not answer"
        settle()
        verify(!file.invalid && password.issue === "" && named("restoreError").text !== "", "any other failure stands alone")
        press("restoreChoose")
        compare(fake.last("chooseFile"), ["chooseFile", "backup", qsTranslate("WelcomePage", "Restore from a backup"), "", -1])
        main.setFileChosen(-1, "/tmp/other.tessera", "")
        settle()
        compare(named("welcome").restorePath, "/tmp/other.tessera")
        verify(named("restoreError").text === "", "another file starts afresh")
        main.welcomeMode = "choices"
        settle()
    }

    function typed(text) {
        for (const letter of text) {
            keyClick(letter)
        }
    }

    function test_tab_leads_from_password_to_password_and_never_uncovers_one() {
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        main.welcomeMode = "choices"
        settle()
        press("welcomeCreateButton")
        tryVerify(() => named("createPasswordField").activeFocus, 3000, "the first field has the cursor")
        typed("made-up horse")
        keyClick(Qt.Key_Tab)
        verify(named("createRepeatField").activeFocus, "Tab leads to the repeat")
        typed("made-up horse")
        compare(named("createPassword").text, "made-up horse")
        compare(named("createRepeat").text, "made-up horse")
        verify(!named("createPassword").echo && !named("createRepeat").echo, "nothing is uncovered")
        keyClick(Qt.Key_Backtab)
        verify(named("createPasswordField").activeFocus, "and back")
        keyClick(Qt.Key_Return)
        verify(named("createRepeatField").activeFocus, "Enter leads on too")
        const created = fake.count("initVault")
        keyClick(Qt.Key_Return)
        compare(fake.count("initVault"), created + 1, "Enter in the last field creates the vault")
        mouseClick(named("createPasswordReveal"))
        verify(named("createPassword").echo, "the eye works by mouse")
        verify(named("createPasswordReveal").Accessible.name.length > 0)
        main.welcomeMode = "choices"
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        settle()
        main.openChangePassword()
        tryVerify(() => named("changeCurrentField") !== null && named("changeCurrentField").activeFocus, 3000, "the current password has the cursor")
        typed("an old horse")
        keyClick(Qt.Key_Tab)
        typed("a new horse")
        keyClick(Qt.Key_Tab)
        typed("a new horse")
        compare([named("changeCurrent").text, named("changeNew").text, named("changeRepeat").text], ["an old horse", "a new horse", "a new horse"])
        verify(!named("changeCurrent").echo && !named("changeNew").echo && !named("changeRepeat").echo)
        named("changeNew").text = ""
        named("changeRepeat").text = ""
        keyClick(Qt.Key_Backtab)
        keyClick(Qt.Key_Backtab)
        verify(named("changeCurrentField").activeFocus)
        keyClick(Qt.Key_Return)
        verify(named("changeNewField").activeFocus, "Enter leads from field to field")
        keyClick(Qt.Key_Return)
        verify(named("changeRepeatField").activeFocus)
        main.changePasswordOpen = false
        settle()
    }

    function test_turning_the_hidden_space_off_clears_its_validation() {
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        main.welcomeMode = "choices"
        settle()
        press("welcomeCreateButton")
        settle()
        named("createPassword").field.text = "correct horse"
        named("createRepeat").field.text = "correct horse"
        settle()
        const top = name => named(name).mapToItem(named("welcomeScroller").contentItem, 0, 0).y
        const above = top("createRepeat")
        press("createHiddenToggle")
        settle()
        compare(top("createRepeat"), above, "opening the hidden space moves nothing above it")
        named("createHiddenPassword").field.text = "abc"
        named("createHiddenRepeat").field.text = "def"
        const before = fake.calls.length
        press("createSubmit")
        settle()
        compare(fake.calls.length, before, "a short hidden password creates nothing")
        verify(named("createHiddenPassword").field.activeFocus, "the short hidden password gets the focus")
        press("createHiddenToggle")
        settle()
        verify(!named("createHiddenPassword").visible)
        press("createHiddenToggle")
        settle()
        compare(named("createHiddenPassword").field.text, "", "the hidden fields start empty when opened again")
        compare(named("createHiddenPassword").issue, "", "fields opened after a failed try stay calm until the next try")
        compare(named("createHiddenRepeat").issue, "")
        press("createHiddenToggle")
        settle()
        press("createSubmit")
        compare(fake.last("initVault"), ["initVault", "correct horse", "correct horse", "", false, "", ""])
        main.welcomeMode = "choices"
        settle()
    }

    function test_a_first_start_opens_the_setup_size_once_the_status_arrives() {
        const fakeComponent = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml"))
        const newFake = fakeComponent.createObject(null)
        newFake.info = Object.assign({}, newFake.info, { "known": false, "vault": false, "unlocked": false })
        const component = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml"))
        const fresh = component.createObject(null, { "api": newFake })
        let firstFrame = null
        fresh.visibleChanged.connect(() => { if (fresh.visible && !firstFrame) firstFrame = Qt.size(fresh.width, fresh.height) })
        wait(50)
        newFake.info = Object.assign({}, newFake.info, { "known": true })
        fresh.reloadStatus()
        verify(fresh.visible)
        compare(firstFrame, Qt.size(fresh.wantedWidth, fresh.wantedHeight), "the window maps at the setup size, because a compositor may ignore a resize right after mapping")
        settle()
        compare(fresh.width, fresh.wantedWidth, "a person without a vault meets the setup window, not the saved list size")
        tryCompare(fresh, "height", fresh.wantedHeight, 3000)
        newFake.info = Object.assign({}, newFake.info, { "vault": true, "unlocked": true })
        fresh.reloadStatus()
        tryCompare(fresh, "width", Math.min(1080, fresh.roomWidth), 3000, "the setup window grows to the size of the list")
        fresh.close()
        fresh.destroy()
        newFake.destroy()
    }

    Component {
        id: smallRoom
        Item {
            id: room
            property var api: testCase.fake
            property int roomHeight: 280
            property string welcomeMode: "choices"
            property bool welcomeImport: false
            property bool wizardBusy: false
            property string wizardError: ""
            property string wizardField: ""
            property var languages: testCase.main.languages
            property var settings: testCase.main.settings
            property var listen: testCase.main.listen
            property var join: testCase.main.join
            property var camera: testCase.main.camera
            function currentLanguageName() { return testCase.main.currentLanguageName() }
            height: roomHeight
            WelcomePage { anchors.fill: parent; main: room }
        }
    }

    function test_every_first_choice_is_in_sight_on_the_smallest_screens() {
        for (const [width, height] of [[408, 280], [579, 280], [805, 437], [807, 408], [856, 436]]) {
            const room = smallRoom.createObject(main.contentItem, { "width": width, "roomHeight": height })
            waitForPolish(main)
            for (const name of ["welcomeCreateButton", "welcomeJoinButton", "welcomeRestoreButton", "welcomeImportButton"]) {
                const button = findChild(room, name)
                const top = button.mapToItem(room, 0, 0).y
                verify(top >= 0 && top + button.height <= height, name + " is cut off at " + width + "x" + height + ": " + top)
            }
            room.destroy()
            wait(0)
        }
    }

    function test_the_setup_window_takes_the_height_of_each_step() {
        const newFake = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml")).createObject(null)
        newFake.info = Object.assign({}, newFake.info, { "vault": false, "unlocked": false })
        const fresh = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml")).createObject(null, { "api": newFake })
        fresh.reloadStatus()
        verify(fresh.visible)
        const heights = {}
        for (const mode of ["choices", "create", "join", "restore"]) {
            fresh.welcomeMode = mode
            if (mode === "join") {
                fresh.handleScreen("join", { "stage": "waiting", "link": "tessera://join", "expires": 1, "host": null, "note": null, "detail": null, "complete": false, "reached": null })
            }
            waitForPolish(fresh)
            tryCompare(fresh, "height", fresh.wantedHeight, 3000, "the window fits " + mode)
            verify(!findChild(fresh, "welcomeScroller").interactive, mode + " fits without scrolling")
            heights[mode] = fresh.height
        }
        verify(heights.join > heights.create && heights.create > heights.restore, JSON.stringify(heights))
        fresh.welcomeMode = "restore"
        waitForPolish(fresh)
        tryCompare(fresh, "height", heights.restore, 3000)
        wait(600)
        const restoreCard = findChild(fresh, "welcomeCard")
        const barEnd = findChild(fresh, "welcomeLanguage").y + findChild(fresh, "welcomeLanguage").height
        const restoreTop = restoreCard.y
        if (findChild(fresh, "welcome").split) compare(restoreTop - barEnd, fresh.height - restoreTop - restoreCard.height, "the space above and below the block is even")
        findChild(fresh, "welcome").restorePath = "/backups/vault.tessera"
        fresh.wizardError = "Wrong password"
        fresh.wizardField = "password"
        waitForPolish(fresh)
        wait(50)
        compare([restoreCard.y, fresh.height], [restoreTop, heights.restore], "an error moves neither the title nor the window")
        fresh.wizardError = ""
        fresh.welcomeMode = "create"
        waitForPolish(fresh)
        tryCompare(fresh, "height", fresh.wantedHeight, 3000)
        wait(600)
        findChild(fresh, "createPassword").field.text = "correct horse"
        findChild(fresh, "createRepeat").field.text = "correct"
        waitForPolish(fresh)
        wait(50)
        compare(fresh.height, heights.create, "a line about the password uses the room under the button, the window does not jump while typing")
        fresh.welcomeMode = "join"
        fresh.handleScreen("join", { "stage": "no-network", "link": null, "host": null, "note": null })
        waitForPolish(fresh)
        tryCompare(fresh, "height", fresh.wantedHeight, 3000)
        const card = findChild(fresh, "welcomeCard")
        const bar = findChild(fresh, "welcomeLanguage").y + findChild(fresh, "welcomeLanguage").height
        verify(!findChild(fresh, "welcome").split || Math.abs(card.y - bar - (fresh.height - card.y - card.height)) <= 1, "a short step has the same space above and below it")
        fresh.handleScreen("join", { "stage": "waiting", "link": "tessera://join", "expires": 1, "host": null, "note": null, "detail": null, "complete": false, "reached": null })
        waitForPolish(fresh)
        tryCompare(fresh, "height", heights.join, 3000)
        const code = findChild(fresh, "joinQr")
        fresh.welcomeMode = "join"
        waitForPolish(fresh)
        const page = findChild(fresh, "welcomeJoin")
        verify(Math.abs(code.mapToItem(page, code.width / 2, 0).x - page.width / 2) <= 1, "the code stands in the middle")
        fresh.close()
        fresh.destroy()
        newFake.destroy()
    }

    function test_every_setup_step_keeps_one_width_and_one_top_at_any_window_size() {
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        settle()
        for (const size of [[520, 660], [360, 480], [700, 1400], [1920, 1080]]) {
            main.width = size[0]
            main.height = size[1]
            let top = -1
            for (const mode of ["choices", "create", "join", "restore"]) {
                main.welcomeMode = mode
                settle()
                const card = named("welcomeCard")
                const where = card.mapToItem(main.contentItem, 0, 0)
                if (top < 0 && !(named("welcome").split && mode === "choices")) {
                    top = where.y
                }
                if (!(named("welcome").split && mode === "choices")) compare(where.y, top, "every step starts at the same height at " + size + " (" + mode + ")")
                const side = named("welcome").split ? named("welcomeSide").mapToItem(main.contentItem, named("welcomeSide").width, 0).x : 0
                verify(Math.abs(where.x + card.width / 2 - (side + main.width) / 2) <= 12, "the step is centred in its part of the window at " + size + " (" + mode + ")")
                verify(card.width <= main.width, "nothing runs off the side at " + size)
                compare(named({ "choices": "welcomeChoices", "create": "welcomeCreate", "join": "welcomeJoin", "restore": "welcomeRestore" }[mode]).width, Math.min(named("welcome").width >= 1200 && named("welcome").height >= 800 ? 440 : 400, named("welcome").width - 32), "one column width at " + size)
            }
        }
        wait(1100)
        main.width = 360
        main.height = 480
        main.welcomeMode = "create"
        press("createHiddenToggle")
        settle()
        main.width = 360
        main.height = 480
        settle()
        const scroller = named("welcomeScroller")
        verify(scroller.contentHeight > scroller.height, "the open hidden space scrolls in a small window")
        scroller.contentY = scroller.contentHeight - scroller.height
        settle()
        const language = named("welcomeLanguage")
        verify(language.mapToItem(main.contentItem, 0, language.height).y <= named("welcomeCard").mapToItem(main.contentItem, 0, 0).y, "the language button scrolls away with the page instead of covering the text")
        press("createHiddenToggle")
        scroller.contentY = 0
        main.welcomeMode = "join"
        main.handleScreen("join", { "stage": "waiting", "link": "tessera://join?v=1&n=" + "Qk9PS1NIRUxGLWxpbmstd2l0aC1hLXJlYWwtbGVuZ3Ro".repeat(3), "expires": 1, "host": null, "note": null, "detail": null, "complete": false, "reached": null })
        for (const size of [[520, 700], [960, 540]]) {
            main.width = size[0]
            main.height = size[1]
            settle()
            const code = named("joinQr")
            const bottom = code.mapToItem(main.contentItem, 0, code.height).y
            verify(code.width >= 280 && code.width <= 340, "the code is large enough for a weak camera and stays inside the column at " + size + ": " + code.width)
            verify(bottom <= main.height, "the whole code is visible without scrolling at " + size)
            verify(named("joinInstruction").width <= named("welcomeJoin").width + 0.5, "the instruction stays inside the column at " + size + ": " + named("joinInstruction").width + " in " + named("welcomeJoin").width)
        }
        main.welcomeMode = "choices"
        main.width = 980
        main.height = 660
        settle()
    }

    function test_every_choice_in_the_settings_shows_its_whole_name() {
        main.selectSection("settings")
        settle()
        const names = descendants(named("settingsView")).filter(item => item.visible && item.truncated !== undefined && item.text.length > 0)
        verify(names.length > 20, "the settings are shown: " + names.length)
        compare(names.filter(item => item.truncated).map(item => item.text), [], "no name is cut")
    }

    function test_nothing_in_a_setup_step_is_wider_than_its_column() {
        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        const waiting = { "stage": "waiting", "link": "tessera://join", "expires": 1, "host": null, "note": null, "detail": null, "complete": false, "reached": null }
        const camera = { "present": true, "sources": [{ "id": "a", "name": "Camera" }, { "id": "b", "name": "A camera with a very long name that no list can show in one line" }], "current": "b", "live": false, "trouble": "refused" }
        const steps = {
            "a long file name": () => { named("welcome").goto("restore"); named("welcome").restorePath = "/backups/" + "a long name of a backup ".repeat(5) + "2026-12-20.tessera" },
            "the code with a camera": () => { named("welcome").goto("join"); main.handleScreen("join", waiting); main.camera = camera },
            "the camera": () => press("joinUseCamera"),
            "the link": () => { named("welcomeJoin").goBack(); press("joinUseLink") },
            "a problem": () => { named("welcomeJoin").goBack(); main.handleScreen("join", { "failed": "The port is used by another program. ".repeat(4) }) }
        }
        for (const width of [980, 720, 400]) {
            main.width = width
            for (const name in steps) {
                steps[name]()
                settle()
                const card = named("welcomeCard")
                for (const item of descendants(card).filter(item => item.visible && item.width > 0)) {
                    const left = item.mapToItem(card, 0, 0).x
                    verify(left >= -0.5 && left + item.width <= card.width + 0.5, name + " stays inside its column at " + width + ": " + item + " " + left + " + " + item.width)
                }
            }
        }
        main.camera = { "present": false, "sources": [], "current": "", "live": false, "trouble": "" }
        named("welcome").goto("choices")
        main.width = 980
        settle()
    }

    function test_change_master_password_keeps_the_input_and_shows_the_error() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("settings")
        settle()
        press("changePasswordButton")
        settle()
        const dialog = findChild(main, "changePasswordDialog")
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        const accept = named("changePasswordAccept")
        verify(!accept.enabled, "Change password is disabled while empty")
        verify(dialog.acceptHint.length > 0, "the disabled action says why")
        named("changeCurrent").field.text = "correct horse"
        named("changeNew").field.text = "second ordinary"
        named("changeRepeat").field.text = "second ordinary"
        settle()
        verify(accept.enabled)
        press("changePasswordAccept")
        settle()
        compare(fake.last("changePassword"), ["changePassword", "correct horse", "second ordinary", "second ordinary"])
        verify(named("changePasswordAccept").enabled === false, "the dialog shows its busy state")
        main.lastError = "The current password is wrong"
        fake.changePasswordWrongCurrent()
        settle()
        verify(dialog.opened, "an error keeps the dialog open")
        compare(named("changeCurrent").field.text, "correct horse", "the input is kept")
        compare(named("changeCurrent").error, "The current password is wrong", "the error is next to Current password")
        verify(named("changeCurrent").field.activeFocus && named("changeCurrent").field.selectedText.length === named("changeCurrent").text.length, "the refused password is ready to be typed again")
        compare(dialog.error, "", "the error is shown once")
        compare(named("errorText").text, "", "no error banner behind the dialog")
        verify(named("changePasswordAccept").enabled, "the busy state resets after an error")
        main.changePasswordFinished()
        settle()
        verify(!dialog.opened, "the change password result closes it")
        main.changePasswordOpen = false
        tryVerify(() => findChild(main, "changePasswordDialog") === null, 3000, "the closed dialog is released")
        settle()
    }

    function test_change_master_password_stays_disabled_with_one_reason_for_invalid_input() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("settings")
        settle()
        press("changePasswordButton")
        settle()
        const dialog = findChild(main, "changePasswordDialog")
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        const accept = named("changePasswordAccept")
        const before = fake.count("changePassword")
        named("changeCurrent").field.text = "correct horse"
        named("changeNew").field.text = "short"
        named("changeRepeat").field.text = "short"
        settle()
        verify(!accept.enabled, "a short new password keeps Change password disabled")
        compare(named("changeNew").issue, "The master password needs at least 8 characters")
        compare(dialog.acceptHint, "", "the field issue is the only reason shown")
        named("changeNew").field.text = "second ordinary"
        named("changeRepeat").field.text = "different ordinary"
        settle()
        verify(!accept.enabled, "a mismatching repeat keeps Change password disabled")
        compare(named("changeRepeat").issue, "The passwords do not match")
        compare(descendants(dialog.contentItem).filter(item => item.text === "The passwords do not match" && item.visible).length, 1, "the mismatch is shown once")
        named("changeRepeat").field.text = ""
        settle()
        verify(!accept.enabled, "an empty repeat keeps Change password disabled")
        compare(dialog.acceptHint, "Repeat the new password", "the disabled action says what is missing")
        compare(before, fake.count("changePassword"), "no request was sent for invalid input")
        named("changeRepeat").field.text = "second ordinary"
        settle()
        verify(accept.enabled, "a complete form enables Change password")
        press("changePasswordCancel")
        settle()
    }

    function test_show_password_state_resets_when_a_form_closes_or_reopens() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("settings")
        settle()
        press("changePasswordButton")
        settle()
        const dialog = findChild(main, "changePasswordDialog")
        tryVerify(() => dialog.opened, 3000, "the dialog opens")
        named("changeCurrent").field.text = "correct horse"
        press("changeCurrentReveal")
        settle()
        compare(named("changeCurrent").field.echoMode, TextInput.Normal)
        press("changePasswordCancel")
        settle()
        press("changePasswordButton")
        settle()
        compare(named("changeCurrent").field.echoMode, TextInput.Password, "the reopened dialog masks the field again")
        main.changePasswordOpen = false
        tryVerify(() => findChild(main, "changePasswordDialog") === null, 3000, "the closed dialog is released")
        settle()

        fake.info = Object.assign({}, fake.info, { "vault": false, "unlocked": false })
        main.reloadStatus()
        main.welcomeMode = "choices"
        settle()
        press("welcomeCreateButton")
        settle()
        named("createPassword").field.text = "correct horse"
        press("createPasswordReveal")
        settle()
        compare(named("createPassword").field.echoMode, TextInput.Normal)
        press("createBack")
        settle()
        compare(named("createPassword").field.text, "", "going back clears the typed password")
        compare(named("createPassword").field.echoMode, TextInput.Password, "going back masks the field again")
    }

    function test_keyboard_can_focus_a_button_and_press_enter() {
        main.selectSection("devices")
        settle()
        const add = named("addDeviceButton")
        add.forceActiveFocus()
        settle()
        verify(add.activeFocus, "a button takes keyboard focus")
        keyClick(Qt.Key_Return)
        settle()
        verify(findChild(main, "addDeviceDialog").visible, "Enter presses the focused button")
        main.closeAddDevice()
        settle()
    }

    function test_clicking_a_button_leaves_no_focus_ring() {
        main.selectSection("passwords")
        settle()
        const sync = named("sidebarSyncButton")
        click(sync)
        settle()
        verify(!sync.activeFocus, "a mouse click does not leave a focus ring on the sync button")
        compare(sync.focusPolicy, Qt.TabFocus, "the button is still reachable with Tab")
    }

    function test_clicking_a_sidebar_section_clears_the_previous_focus_ring() {
        main.selectSection("passwords")
        settle()
        const settings = named("section:settings")
        settings.forceActiveFocus()
        settle()
        verify(settings.activeFocus, "a sidebar section takes keyboard focus")
        mouseClick(named("section:devices"), 20, 10)
        settle()
        compare(main.section, "devices")
        verify(!settings.activeFocus, "clicking another section does not leave the ring behind")
    }

    function test_devices_wait_for_the_list_before_saying_empty() {
        main.selectSection("devices")
        settle()
        main.clearSecrets()
        settle()
        verify(!main.devicesLoaded)
        verify(!named("devicesCount").visible, "no count while loading")
        verify(named("devicesLoading").visible, "a loading state is shown")
        main.handleScreen("devices", [{ "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true, "added": 1, "seen": 2000000000000, "addresses": [] }])
        settle()
        verify(main.devicesLoaded)
        verify(!named("devicesLoading").visible)
        compare(named("devicesCount").text, "1 device in this vault")
        compare(named("deviceStatus:Desk").text, "This computer  ·  Older version", "this computer has a subtitle")
        verify(named("renameDevice:Desk") !== null)
        const row = named("deviceRow:Desk")
        const rename = named("renameDevice:Desk")
        const renameEnd = rename.mapToItem(row, rename.width, 0).x
        verify(row.width - renameEnd <= 32, "Rename sits at the card's right edge: " + (row.width - renameEnd))
    }

    function test_devices_show_an_error_with_retry_after_a_failed_load() {
        main.selectSection("devices")
        settle()
        main.clearSecrets()
        settle()
        fake.screenFailed("devices")
        main.lastError = "The Tessera daemon is not running"
        settle()
        verify(!named("devicesLoading").visible, "the spinner stops on a failed load")
        verify(named("devicesError").visible, "the error is shown on the page")
        verify(named("devicesRetry").visible, "the page offers Retry")
        compare(named("errorText").text, "", "the error appears once, not in the banner too")
        press("devicesRetry")
        compare(fake.last("loadDevices"), ["loadDevices"])
        verify(named("devicesLoading").visible, "Retry shows the loading state again")
        compare(named("errorText").text, "", "Retry clears the stale error")

        fake.info = Object.assign({}, fake.info, { "unlocked": false })
        main.reloadStatus()
        settle()
        fake.info = Object.assign({}, fake.info, { "unlocked": true })
        main.reloadStatus()
        settle()
        verify(fake.count("loadDevices") >= 2, "unlocking on Devices loads the list again")
    }

    function test_device_status_does_not_claim_online_without_recent_contact() {
        const now = 2000000000000
        fake.info = Object.assign({}, fake.info, { "now": now })
        main.reloadStatus()
        main.selectSection("devices")
        settle()
        main.handleScreen("devices", [
            { "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true, "added": 1, "seen": now, "addresses": [] },
            { "fingerprint": "phone", "name": "Old phone", "kind": "mobile", "this": false, "added": 1, "seen": now - 5 * 60 * 1000 - 1, "addresses": ["10.0.0.9:7700"] },
            { "fingerprint": "tablet", "name": "Tablet", "kind": "mobile", "this": false, "added": 1, "seen": now - 5 * 60 * 1000 + 1, "addresses": [] }
        ])
        settle()
        tryVerify(() => named("deviceStatus:Old phone") !== null, 3000, "the device rows are shown")
        compare(named("deviceStatus:Old phone").text.indexOf("Synced") === 0, true, "a stale address is not shown as online")
        compare(named("deviceStatus:Tablet").text, "Online now  ·  Older version", "a contact inside five minutes is online")
    }

    function test_devices_show_their_version_and_stand_out_when_behind_or_long_silent() {
        const now = 2000000000000
        const day = 24 * 60 * 60 * 1000
        fake.info = Object.assign({}, fake.info, { "now": now })
        main.reloadStatus()
        main.selectSection("devices")
        settle()
        main.handleScreen("devices", [
            { "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true, "added": 1, "seen": now, "addresses": [], "release": "1.3.0", "protocol": 2, "last_seen": now, "behind": false, "outdated": false, "silent": false },
            { "fingerprint": "phone", "name": "Pixel 7", "kind": "mobile", "this": false, "added": 1, "seen": now - 2 * day, "addresses": [], "release": null, "protocol": 1, "last_seen": now - 2 * day, "behind": true, "outdated": true, "silent": false },
            { "fingerprint": "laptop", "name": "Old laptop", "kind": "desktop", "this": false, "added": 1, "seen": null, "addresses": [], "release": "1.3.0", "protocol": 2, "last_seen": now - 45 * day, "behind": false, "outdated": false, "silent": true },
            { "fingerprint": "tablet", "name": "Tablet", "kind": "mobile", "this": false, "added": 1, "seen": now - 3 * 60 * 60 * 1000, "addresses": [], "release": "1.2.9", "protocol": 2, "last_seen": now - 60 * 60 * 1000, "behind": false, "outdated": true, "silent": false }
        ])
        settle()
        tryVerify(() => named("deviceStatus:Pixel 7") !== null, 3000, "the device rows are shown")
        compare(named("deviceStatus:Desk").text, "This computer  ·  Version 1.3.0")
        compare(named("deviceStatus:Pixel 7").text, "Synced 2\u00a0d\u00a0ago  ·  Older version")
        compare(named("deviceStatus:Old laptop").text, "Synced 45\u00a0d\u00a0ago  ·  Version 1.3.0", "the last contact counts even without a direct exchange")
        compare(named("deviceStatus:Tablet").text, "Synced 1\u00a0h\u00a0ago  ·  Version 1.2.9", "the newest contact is shown")
        compare(named("deviceWarning:Pixel 7").text, "Needs an update", "the mark is said in words, not only by colour")
        compare(named("deviceWarning:Old laptop").text, "Not seen for 45 days")
        compare(named("deviceWarning:Tablet").text, "Needs an update", "an older release needs an update too, as on the phone")
        verify(!named("deviceWarning:Desk").visible, "this computer is never marked")
        verify(named("deviceWarning:Pixel 7").visible && named("deviceRow:Pixel 7").height > named("deviceRow:Desk").height, "the mark gets its own line")
        verify(named("removeDevice:Pixel 7").visible && named("removeDevice:Old laptop").visible, "both can be removed from their row")
    }

    function test_a_failed_listen_load_shows_an_error_with_retry() {
        main.clearSecrets()
        main.selectSection("settings")
        settle()
        fake.screenFailed("listen")
        main.lastError = "The Tessera daemon is not running"
        settle()
        verify(!named("listenToggle").visible, "no switch is shown before listen is known")
        verify(named("listenRetry").visible, "Settings offers Retry after a failed listen load")
        verify(item(qsTranslate("MainWindow", "Could not check the connection setting")) !== null, "the row says the check failed")
        compare(named("errorText").text, "", "the error appears once, not in the banner too")
        press("listenRetry")
        settle()
        verify(!named("listenRetry").visible, "Retry goes back to the checking state")
        verify(item(qsTranslate("MainWindow", "Checking…")) !== null, "the row says it is checking again")
        main.handleScreen("listen", { "enabled": false, "managed": false, "address": "", "port": 7700 })
        settle()
        verify(named("listenToggle").visible, "the switch appears once listen is loaded")
        compare(named("errorText").text, "", "a successful load leaves no error")

        press("addDeviceButton")
        settle()
        fake.screenFailed("listen")
        main.lastError = "The Tessera daemon is not running"
        settle()
        verify(named("addDeviceListenError").visible, "the Add a device dialog shows the error")
        compare(named("addDeviceListenError").text, "The Tessera daemon is not running")
        verify(named("addDeviceListenRetry").visible, "the dialog offers Retry")
        press("addDeviceListenRetry")
        settle()
        verify(!named("addDeviceListenError").visible, "Retry clears the error")
        main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
        settle()
        compare(fake.last("addDevice"), ["addDevice", ""], "the code is asked for again after Retry")
        main.closeAddDevice()
        settle()
    }

    function test_system_managed_settings_are_plain_lines_not_controls() {
        fake.prefs = Object.assign({}, fake.prefs, { "autostartManaged": true, "shortcutManaged": true })
        fake.commit()
        main.handleScreen("listen", { "enabled": true, "managed": true, "address": "", "port": 7700 })
        main.selectSection("settings")
        settle()
        verify(!named("autostartToggle").visible, "a managed start at login has no switch")
        verify(!named("listenToggle").visible, "a managed listen has no switch")
        verify(item(qsTranslate("MainWindow", "Set by your system configuration")) !== null, "the managed state is a plain line")
        const option = named("lockAfter:1440")
        verify(option.Accessible.checked, "the chosen option exposes its state")
        verify(named("lockAfter:240").Accessible.checked === false)
    }

    function test_sidebar_sections_are_focusable_and_expose_their_state() {
        main.selectSection("devices")
        settle()
        const section = named("section:devices")
        verify(section !== null)
        verify(section.activeFocusOnTab, "sidebar sections take part in Tab")
        verify(section.Accessible.checked, "the current section reports it is selected")
        verify(!named("section:settings").Accessible.checked)
        const status = named("statusLine")
        const link = descendants(named("sidebar")).find(current => current.Accessible && current.Accessible.role === Accessible.Link && current.Accessible.name === status.text)
        verify(link === undefined || link.Accessible.ignored, "the status is not exposed twice")
    }
    function test_leaving_import_and_export_resets_the_flow_and_back_works_in_the_main_window() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        const top = view.mapToItem(main.contentItem, 0, 0).y
        verify(named("importButton").mapToItem(main.contentItem, 0, 0).y - top < 120, "the import and export rows start at the top")
        press("importButton")
        settle()
        compare(view.stage, "source")
        press("importExportBack")
        settle()
        compare(view.stage, "home")
        press("importButton")
        settle()
        compare(view.stage, "source")
        keyClick(Qt.Key_Escape)
        settle()
        compare(view.stage, "home")
        press("importButton")
        settle()
        compare(view.stage, "source")
        main.selectSection("passwords")
        settle()
        compare(view.stage, "home", "leaving the section resets the flow")
        main.selectSection("importExport")
        settle()
        compare(view.stage, "home")
        press("importExportBack")
        settle()
        compare(main.section, "settings", "back on the landing page returns to Settings, where it was opened")
    }

    function test_the_import_result_screen_undo_goes_through_the_journal_and_clears_the_summary() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        main.setImportReport({
            "activity": "act-main", "added": 1, "replaced": 0, "copied": 0, "updated": 0, "skipped_user": 0, "skipped_copies": 0, "skipped_recycle": 0,
            "groups": 1, "weak": 0, "reused": 0, "group_names": ["Work"], "created_group_names": ["Work"],
            "imported": [{ "id": "id1", "title": "Mail", "group": "Work", "outcome": "new" }], "skipped": []
        })
        settle()
        compare(view.stage, "summary")
        compare(named("importCountsText").text, "1 new")
        compare(named("importGroupsText").text, "New group: Work")
        press("importUndoButton")
        settle()
        compare(fake.last("undoPreview"), ["undoPreview", "act-main"])
        main.setUndoPreview("act-main", { "entries": 1, "edited": 0, "restored": 0, "groups": ["Work"], "undone": false })
        settle()
        verify(view.undoConfirmOpen)
        verify(!named("mainActivity").confirming, "the hidden journal does not open its own dialog")
        press("importUndoConfirm")
        compare(fake.last("undoImport"), ["undoImport", "act-main"])
        main.setImportUndone("act-main")
        settle()
        verify(view.reportUndone)
        verify(named("importUndoneText").visible)
        verify(!named("importUndoButton").visible)
        press("importDoneButton")
        settle()
        compare(view.stage, "home")
    }

    function test_opening_an_imported_entry_leaves_the_result_screen() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        main.setImportReport({ "activity": "act-row", "added": 1, "imported": [{ "id": "/Work/GitHub", "title": "GitHub", "group": "Work", "outcome": "new" }], "skipped": [] })
        settle()
        press("importResultRow:/Work/GitHub")
        settle()
        compare(main.section, "passwords")
        main.selectSection("importExport")
        settle()
        compare(view.stage, "home", "coming back starts a fresh import, not the old result")
    }

    function test_journal_failures_stay_in_the_journal_and_its_import_button_opens_the_apps() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("passwords")
        main.selectSection("activity")
        main.openSection("activity")
        settle()
        const journal = named("mainActivity")
        const view = named("mainImportExport")
        verify(!named("journalEmptyImport").visible, "no empty claim before the journal loads")
        verify(main.activityFailed("", "The daemon is not running"))
        settle()
        compare(view.stage, "home", "a journal failure does not touch the import flow")
        compare(view.issueTitle, "")
        verify(named("activityErrorTitle").visible)
        main.setActivity([], "Desk")
        settle()
        press("journalEmptyImport")
        settle()
        compare(main.section, "importExport")
        compare(view.stage, "source")
    }

    function test_the_native_file_dialog_result_reaches_the_import_flow() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        press("importButton")
        settle()
        press("importSourceKeepass")
        settle()
        press("chooseImportFile")
        settle()
        const request = view.fileDialogRequest
        verify(request > 0)
        compare(fake.last("chooseFile")[1], "open")
        main.setFileChosen(request, "/tmp/picked.kdbx", "")
        settle()
        compare(view.filePath, "/tmp/picked.kdbx")
        main.setFileChosen(request, "/tmp/second.kdbx", "")
        compare(view.filePath, "/tmp/picked.kdbx", "the same answer is applied once")
    }
    function test_pick_stage_keeps_the_header_at_the_top() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("importExport")
        settle()
        const view = named("mainImportExport")
        press("importButton")
        settle()
        press("importSourceBitwarden")
        settle()
        compare(view.stage, "pick")
        const back = named("importExportBack")
        const top = back.mapToItem(view, 0, 0).y
        verify(top <= 8, "header stays at the top in the pick stage: " + top)
        const choose = named("chooseImportFile")
        tryVerify(() => choose.mapToItem(view, 0, 0).y > top + back.height, 2000, "the pick content follows the header: " + choose.mapToItem(view, 0, 0).y)
        const chooseTop = choose.mapToItem(view, 0, 0).y
        verify(chooseTop < top + back.height + 120, "the pick content starts right under the header, not in the middle of the page: " + chooseTop)
    }

    function test_locking_closes_every_question_and_forgets_what_was_searched() {
        main.setEntries([
            { "title": "GitHub", "path": "github", "kind": "login", "group": "Work" },
            { "title": "GitLab", "path": "gitlab", "kind": "login", "group": "Work" }
        ], ["Work"])
        settle()
        main.searchText = "git"
        main.currentGroup = "Work"
        main.selectedPaths = ["github", "gitlab"]
        const dialogs = ["deleteConfirmDialog", "groupDeleteDialog", "removeDeviceDialog", "renameDeviceDialog", "groupNameDialog"].map(name => findChild(main, name))
        const opened = () => dialogs.filter(dialog => dialog.opened).map(dialog => dialog.objectName)
        main.deleteSelected()
        main.deleteGroupFromMenu("Work")
        main.startRemoveDevice({ "fingerprint": "phone", "name": "Phone" })
        main.startRenameDevice({ "fingerprint": "phone", "name": "Phone" })
        main.createGroupFromMenu()
        main.purgePath = "github"
        main.emptyTrashOpen = true
        tryVerify(() => opened().length === dialogs.length, 3000, "every question is open: " + opened())
        const menu = findChild(main, "groupMenu")
        menu.open()
        tryVerify(() => menu.opened, 3000)
        main.clearSecrets()
        tryVerify(() => !menu.visible, 3000, "an open menu closes too")
        tryVerify(() => opened().length === 0, 3000, "no question stays over the locked window: " + opened())
        compare(main.purgePath, "")
        verify(!main.emptyTrashOpen)
        compare(main.deleteConfirmPaths, [])
        compare(main.searchText, "")
        compare(named("mainSearch").text, "")
        compare(main.currentGroup, "")
        compare(fake.count("deleteEntries"), 0)
    }

    function test_a_new_entry_never_throws_away_an_unsaved_one() {
        main.selectEntry("/Work/GitHub")
        main.startEdit()
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "x" }, "rev", [])
        settle()
        const editor = named("mainEditor")
        editor.title = "GitHub changed"
        main.startNew("")
        settle()
        const discard = findChild(main, "discardDialog")
        tryVerify(() => discard.opened, 3000, "unsaved edits are asked about first")
        verify(main.editing)
        compare(editor.title, "GitHub changed")
        press("discardKeepEditing")
        tryVerify(() => !discard.opened, 3000)
        verify(main.editing && !main.creatingEntry)
        main.startNew("")
        tryVerify(() => discard.opened, 3000)
        press("discardAccept")
        tryVerify(() => main.creatingEntry, 3000, "the new entry opens once the edits are given up")
        verify(!main.editing)
        compare(fake.last("editEntry"), ["editEntry", ""])
        main.setEditorValues("", {}, "", [])
        verify(editor.visible && editor.creating)
        compare(editor.title, "")
        editor.title = "Half written"
        named("entryRow:Mail").pickRow(0)
        tryVerify(() => discard.opened, 3000, "choosing another entry asks too")
        compare(main.selectedPath, "/Work/GitHub", "nothing is chosen before the answer")
        press("discardAccept")
        tryVerify(() => !discard.opened, 3000)
        compare(main.selectedPath, "/Personal/Mail")
        verify(!main.editing && !main.creatingEntry)
        compare(fake.last("loadDetails"), ["loadDetails", "/Personal/Mail"])
        main.startEdit()
        main.setEditorValues("/Personal/Mail", { "username": "person" }, "rev", [])
        editor.title = "Mail changed"
        main.startNew("")
        tryVerify(() => discard.opened, 3000)
        main.clearSecrets()
        tryVerify(() => !discard.opened, 3000, "the lock closes the question")
        verify(!main.creatingEntry, "and does not go on with what was asked for")
    }

    function test_the_keyboard_opens_no_editor_while_the_vault_is_locked() {
        fake.info = Object.assign({}, fake.info, { "unlocked": false })
        main.clearSecrets()
        main.reloadStatus()
        settle()
        const asked = fake.count("editEntry")
        keyClick(Qt.Key_N, Qt.ControlModifier)
        settle()
        verify(!main.creatingEntry)
        compare(fake.count("editEntry"), asked)
    }

    function test_an_open_entry_follows_what_happens_to_it_elsewhere() {
        main.selectEntry("/Work/GitHub")
        main.setDetails("/Work/GitHub", [{ "name": "password", "label": "Password", "value": "old", "secret": true }], [], "", 0)
        const asked = fake.count("loadDetails")
        main.setEntries(entries().map(entry => Object.assign({ "modified": 1 }, entry)), ["Work", "Personal"])
        compare(fake.count("loadDetails"), asked + 1, "a changed entry is read again")
        main.setDetails("/Work/GitHub", [{ "name": "password", "label": "Password", "value": "new", "secret": true }], [], "", 0)
        main.setEntries(entries().map(entry => Object.assign({ "modified": 1 }, entry, { "recent": 5 })), ["Work", "Personal"])
        compare(fake.count("loadDetails"), asked + 1, "being used is no reason to read it again")
        main.setEntries(entries().filter(entry => entry.title !== "GitHub"), ["Work", "Personal"])
        compare(main.selectedPath, "", "an entry that is gone leaves the details")
        compare(main.detailsFields, [])
    }

    function test_a_quiet_list_refresh_leaves_the_open_details_alone() {
        const card = [{ "title": "Visa", "path": "visa", "kind": "card", "modified": 1, "recent": 1 }]
        main.setEntries(card, [])
        main.selectEntry("visa")
        main.setDetails("visa", [{ "name": "card.number", "label": "Card number", "value": "4111111111111111", "shown": "4111 1111 1111 1111", "masked": "•••• 1111", "secret": true }], [], "", 0)
        settle()
        const details = named("mainDetails")
        details.showCardPage(1)
        details.passkeySecret = "half typed"
        verify(!details.cardView)
        main.setEntries([Object.assign({}, card[0], { "recent": 2 })], [])
        settle()
        verify(!details.cardView, "the page the person turned to stays")
        compare(details.passkeySecret, "half typed")
    }

    function test_the_lost_device_question_leads_to_the_password_change() {
        main.startRemoveDevice({ "fingerprint": "phone", "name": "Phone" })
        tryVerify(() => findChild(main, "removeDeviceDialog").opened, 3000)
        press("changePasswordLink")
        tryVerify(() => main.changePasswordDialog !== null && main.changePasswordDialog.opened, 3000, "the password change opens")
        compare(main.section, "settings")
    }

    function test_an_edit_that_met_another_change_keeps_both_and_can_be_saved() {
        main.selectEntry("/Work/GitHub")
        main.startEdit()
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "old", "notes": "" }, "first", [])
        settle()
        const editor = named("mainEditor")
        named("entryPasswordField").text = "mine"
        main.handleScreen("editorConflict", { "editor": "main", "path": "/Work/GitHub" })
        compare(fake.last("editEntry"), ["editEntry", "/Work/GitHub"])
        main.setEditorValues("/Work/GitHub", { "username": "octocat", "password": "old", "notes": "theirs" }, "second", [])
        settle()
        compare(named("entryPasswordField").text, "mine")
        compare(named("entryNotesField").text, "theirs")
        editor.submit()
        const request = JSON.parse(fake.last("saveEntryFrom")[2])
        compare(request.snapshot, "second")
        compare(request.values, { "password": "mine" })
    }

    function test_the_first_entry_is_written_in_the_middle_not_beside_a_hole() {
        main.setEntries([], [])
        main.startNew("")
        main.setEditorValues("", {}, "", [])
        settle()
        const pane = named("detailsPane")
        const page = named("passwordsView")
        compare(pane.mapToItem(page, 0, 0).x, 0, "no empty column stands where the list would be")
        compare(pane.width, page.width)
        const editor = named("mainEditor")
        fuzzyCompare(editor.mapToItem(pane, editor.width / 2, 0).x, pane.width / 2, 1)
    }

    function test_a_vault_on_one_computer_claims_no_sync() {
        fake.info = Object.assign({}, fake.info, { "devices": 1 })
        main.reloadStatus()
        compare(main.statusLine(), "")
        fake.info = Object.assign({}, fake.info, { "devices": 2 })
        main.reloadStatus()
        verify(main.statusLine().length > 0)
    }

    function test_long_values_can_be_read_in_full() {
        const title = "An extremely long entry title that keeps going and going in every list"
        const secret = "x7".repeat(40)
        main.setEntries([{ "title": title, "path": "long", "kind": "login", "username": "a.very.long.username.that.does.not.fit@an-extremely-long-domain-name.example.com" }], [])
        main.selectEntry("long")
        main.setDetails("long", [
            { "name": "username", "label": "Username", "value": "a.very.long.username.that.does.not.fit@an-extremely-long-domain-name.example.com" },
            { "name": "password", "label": "Password", "value": secret, "secret": true }
        ], [], "", 0)
        settle()
        press("detailsShowButton:password")
        settle()
        compare(named("detailsValue:password").text, secret)
        for (const name of ["detailsTitle", "detailsValue:username", "detailsValue:password"]) {
            verify(!named(name).truncated, name + " is shown in full")
        }
    }

    function test_several_chosen_entries_say_how_many_instead_of_loading() {
        main.selectAllVisible()
        settle()
        verify(!effectivelyVisible(named("detailsLoading")) && !effectivelyVisible(named("mainDetails")))
        verify(effectivelyVisible(named("detailsEmpty")))
        compare(named("detailsEmpty").text, "3 selected")
        main.clearSelection()
        verify(!effectivelyVisible(named("detailsEmpty")))
    }

    function test_focus_frames_belong_to_the_keyboard() {
        main.keyboardUsed(false)
        main.selectedPaths = ["/Work/GitHub", "/Work/GitLab"]
        settle()
        click(named("selectionClear"))
        settle()
        verify(named("mainEntryList").activeFocus)
        verify(!named("entryListFocus").visible, "a mouse leaves no frame")
        main.keyboardUsed(true)
        verify(named("entryListFocus").visible)
    }

    function test_a_missing_background_service_is_said_instead_of_an_empty_window() {
        fake.info = { "known": false, "unreachable": true, "vault": false, "unlocked": false }
        main.clearSecrets()
        main.reloadStatus()
        settle()
        tryVerify(() => effectivelyVisible(named("serviceDown")), 3000)
        press("serviceDownRetry")
        verify(fake.last("requestStatus") !== null)
        fake.info = { "known": false, "unreachable": true, "vaultTrouble": "There is no space left on the disk. Free some space and try again.", "vault": false, "unlocked": false }
        main.reloadStatus()
        settle()
        compare(named("serviceDown").text, "There is no space left on the disk. Free some space and try again.", "a disk fault is not blamed on the service")
        fake.info = { "known": true, "unreachable": false, "vault": true, "unlocked": false }
        main.reloadStatus()
        settle()
        verify(!effectivelyVisible(named("serviceDown")) && effectivelyVisible(named("mainUnlock")))
    }

    function many(count) {
        return Array.from({ length: count }, (_, index) => ({ "title": "Site " + String(index).padStart(3, "0"), "path": "site" + index, "kind": "login", "group": index % 2 ? "Work" : "" }))
    }

    function test_a_refresh_of_the_list_keeps_the_place() {
        const list = named("mainEntryList")
        main.setEntries(many(200), ["Work"])
        settle()
        list.contentY = 3000
        settle()
        main.setEntries(many(200).map(entry => Object.assign(entry, { "recent": 1 })), ["Work"])
        settle()
        compare(Math.round(list.contentY), 3000, "nothing moves under the pointer")
        main.setWebsiteIcon("example.com", "icon", 1)
        settle()
        compare(Math.round(list.contentY), 3000)
    }

    function test_a_saved_entry_is_found_and_shown_in_the_list() {
        const list = named("mainEntryList")
        main.setEntries(many(200), ["Work"])
        main.currentGroup = "Work"
        main.startNew("Work")
        main.setEditorValues("", {}, "", [])
        settle()
        main.editorSaved("new")
        main.setEntries(many(200).concat([{ "title": "Site 150 new", "path": "new", "kind": "login", "group": "" }]).sort((left, right) => left.title < right.title ? -1 : 1), ["Work"])
        settle()
        compare(main.selectedPath, "new", "a filter that hides the new entry gives way")
        compare(main.currentGroup, "")
        const row = named("entryRow:Site 150 new")
        verify(row !== null && row.selected, "the row is there")
        const top = row.mapToItem(list, 0, 0).y
        verify(top >= 0 && top + row.height <= list.height, "and in sight: " + top)
        main.mutationFinished("Saved to Tessera · Site 150 new")
        settle()
        verify(row.mapToItem(null, 0, row.height).y <= named("messageBanners").mapToItem(null, 0, 0).y, "the message about the saving does not cover it")
        main.showMessage("", false)
    }

    function test_the_generate_button_fills_the_password_in_the_chosen_style() {
        fake.setGenerator("words", 20)
        main.startNew("")
        main.setEditorValues("", {}, "", [])
        settle()
        press("generatePasswordButton")
        compare(fake.last("generatePassword"), ["generatePassword", "words", 4])
        verify(main.takeGenerated("four words made here"))
        compare(named("entryPasswordField").text, "four words made here")
        verify(!main.takeGenerated("for the quick window"), "an answer nobody here asked for goes on to the quick window")
        compare(named("entryPasswordField").text, "four words made here")
    }

    function test_the_generator_settings_always_show_a_length_that_counts() {
        main.selectSection("settings")
        settle()
        verify(named("generatorLength:20") === null, "a strong password has no length to choose")
        press("generatorStyle:words")
        settle()
        compare(fake.last("setGenerator"), ["setGenerator", "words", 4])
        verify(named("generatorLength:4").chosen)
        press("generatorStyle:letters")
        settle()
        verify(named("generatorLength:20").chosen)
        press("generatorLength:32")
        settle()
        verify(named("generatorLength:32").chosen)
    }

    function test_export_is_ready_to_type_the_password() {
        main.selectSection("importExport")
        settle()
        press("exportTesseraButton")
        tryVerify(() => named("exportPassword").activeFocus, 3000)
    }

    function test_a_device_that_did_not_answer_is_not_called_online() {
        fake.info = Object.assign({}, fake.info, { "offline": ["Laptop"], "now": 2000000000000 })
        main.reloadStatus()
        main.selectSection("devices")
        main.handleScreen("devices", [{ "fingerprint": "laptop", "name": "Laptop", "kind": "desktop", "this": false, "added": 1, "seen": 2000000000000 - 60000, "addresses": [] }])
        settle()
        tryVerify(() => named("deviceStatus:Laptop") !== null, 3000)
        verify(named("deviceStatus:Laptop").text.indexOf("Online") < 0, named("deviceStatus:Laptop").text)
    }

    function test_nothing_moves_under_the_pointer_while_a_password_is_typed() {
        const steady = (button, fields, message) => {
            settle()
            const place = named(button).mapToItem(null, 0, 0).y
            for (const [field, text] of fields) {
                named(field).field.text = text
                settle()
                compare(named(button).mapToItem(null, 0, 0).y, place, message + " after " + field + " " + text)
            }
        }
        main.status = { "vault": false }
        main.welcomeMode = "create"
        steady("createSubmit", [["createPassword", "abc"], ["createPassword", "correct horse"], ["createRepeat", "correct"], ["createRepeat", "correct horse"], ["createPassword", ""]], "the button that creates the vault")
        main.welcomeMode = "choices"
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.selectSection("settings")
        settle()
        press("changePasswordButton")
        settle()
        steady("changePasswordAccept", [["changeCurrent", "old"], ["changeNew", "abc"], ["changeNew", "correct horse"], ["changeRepeat", "cor"], ["changeRepeat", "correct horse"]], "the button that changes the password")
        main.changePasswordOpen = false
    }

    function test_undo_stands_only_beside_its_own_message() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        main.mutationFinished("1 entry moved to the trash")
        fake.undoAvailable = true
        settle()
        verify(named("undoButton").visible, "the deletion can be taken back")
        main.showMessage("Browser paired: Firefox", false)
        settle()
        verify(!named("undoButton") || !named("undoButton").visible, "another message has nothing to undo")
        fake.undoAvailable = false
        main.showMessage("", false)
    }

    function test_a_small_screen_leaves_room_for_the_panel_and_the_title_bar() {
        const panel = 48
        const title = 32
        for (const height of [720, 768, 600]) {
            const window = Math.min(720, main.roomOf(height, true, 720))
            verify(window + title <= height - panel, "a window of " + window + " and its title fit beside the panel of a screen of " + height)
        }
        compare(main.roomOf(728, false, 720), 680, "a desktop that says how much room is free is taken at its word")
        compare(main.roomOf(0, true, 720), 720)
    }

    function test_ages_go_on_while_nothing_else_changes() {
        const past = Date.now()
        fake.info = Object.assign({}, fake.info, { "now": undefined, "vault": true, "unlocked": true, "offline": [] })
        main.reloadStatus()
        main.clock = past
        compare(main.timeAgo(past), "just now")
        main.selectSection("devices")
        settle()
        const page = named("devicesView")
        const device = { "name": "Laptop", "seen": past }
        compare(page.lastContact(device), "Online now")
        main.clock = past + 20 * 60 * 1000
        compare(main.timeAgo(past), "20\u00a0min\u00a0ago")
        compare(page.lastContact(device), "Synced 20\u00a0min\u00a0ago", "a device is not online for ever")
    }

    function test_the_language_list_never_covers_its_row() {
        main.selectSection("settings")
        settle()
        const picker = named("languagePicker")
        const menu = findChild(main, "languageMenu")
        for (const opening of ["first", "second"]) {
            press("languagePicker")
            tryVerify(() => menu.opened, 3000)
            settle()
            const top = menu.contentItem.mapToItem(null, 0, 0).y - menu.topPadding
            const row = picker.mapToItem(null, 0, 0).y
            verify(top >= row + picker.height - 1 || top + menu.height <= row + 1, opening + " opening: list from " + top + " to " + (top + menu.height) + ", row from " + row + " to " + (row + picker.height))
            menu.close()
            tryVerify(() => !menu.visible, 3000)
        }
    }

    function test_locking_twenty_times_leaves_the_window_in_its_place() {
        let place = 65
        for (let round = 0; round < 20; ++round) {
            place = main.centred(place, 720, 341)
            place = main.centred(place, 341, 720)
        }
        compare(place, 65, "an odd difference is rounded the same way there and back")
    }

    function test_escape_leads_back_from_every_tool_wherever_the_keyboard_is() {
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": true })
        main.reloadStatus()
        for (const tool of ["health", "activity", "importExport"]) {
            main.selectSection(tool)
            settle()
            keyClick(Qt.Key_Escape)
            settle()
            compare(main.section, "settings", "Escape leaves " + tool)
        }
        main.openBrowsers()
        settle()
        keyClick(Qt.Key_Escape)
        settle()
        verify(!findChild(main, "settingsView").browsersOpen, "Escape leaves the browsers")
    }

    function test_a_folder_inside_a_folder_is_one_group_and_its_entries_can_be_edited() {
        const inside = Object.assign({}, entries()[0], { "title": "Server", "path": "server", "group": "Work / Servers" })
        main.setEntries([inside], ["Work", "Work / Servers"])
        settle()
        compare(main.grouped.chips.map(chip => chip.label), ["All  1", "Work  1", "Work / Servers  1"])
        main.selectEntry("server")
        main.startEdit()
        main.setEditorValues("server", { "username": "root", "password": "", "urls": "", "notes": "", "totp": "" }, "snap", [])
        settle()
        verify(named("groupChoice:Work / Servers").selected, "the group of the entry is the chosen one")
        named("entryUsernameField").text = "admin"
        settle()
        press("saveEntryButton")
        compare(JSON.parse(fake.last("saveEntry")[1]).group, "Work / Servers")
    }
}
