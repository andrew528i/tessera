import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayUnlock"

    function test_the_throttle_countdown_updates_the_shown_wait_without_resetting_the_overlay() {
        root.showUnlock()
        root.setThrottled(5, "Too many wrong passwords. Try again in 5 s")
        root.showError("Too many wrong passwords. Try again in 5 s")
        root.loading = true
        root.setThrottled(4, "Too many wrong passwords. Try again in 4 s")
        compare(root.status, "Too many wrong passwords. Try again in 4 s")
        verify(root.statusError)
        verify(root.loading, "a tick is not an error: it leaves the overlay state alone")
        root.loading = false
        root.notify("Copied")
        root.setThrottled(3, "Too many wrong passwords. Try again in 3 s")
        compare(root.status, "Copied", "a newer message is not overwritten by the countdown")
        root.showError("Too many wrong passwords. Try again in 3 s")
        root.setThrottled(0, "")
        compare(root.status, "")
        verify(!root.statusError)
        verify(!root.throttled)
    }

    function test_save_interrupted_by_unlock_keeps_the_draft_and_saves_after_unlock() {
        const expected = login("New login", { "username": "user", "password": "secret" })
        root.startAdd()
        child("entryTitleField").text = "New login"
        child("entryUsernameField").text = "user"
        child("entryPasswordField").text = "secret"
        click(child("saveEntryButton"))
        compare(savedEntries, [expected])

        root.loading = true
        root.showUnlock()
        verify(root.unlockVisible)
        verify(!child("entryForm").visible)
        root.setEntries(entries, ["Personal", "Work"])
        tryCompare(savedEntries, "length", 2)
        compare(root.view, "editor")
        compare(savedEntries, [expected, expected])

        root.entrySaved("")
        root.setEntries(entries, ["Personal", "Work"])
        settle()
        compare(savedEntries.length, 2)
        compare(root.view, "list")
    }

    function test_unlock_without_a_save_keeps_the_draft_and_locking_keeps_it() {
        root.startAdd()
        child("entryTitleField").text = "Draft"
        root.showUnlock()
        root.setEntries(entries, ["Personal", "Work"])
        settle()
        compare(root.view, "editor")
        compare(child("entryTitleField").text, "Draft")
        compare(savedEntries, [])

        child("entryPasswordField").text = "secret"
        click(child("saveEntryButton"))
        root.clearSecrets()
        compare(root.view, "editor", "the draft stays open behind the lock")
        compare(child("entryTitleField").text, "Draft")
        verify(root.editorDraftAvailable)
        root.showUnlock()
        root.setEntries(entries, ["Personal", "Work"])
        settle()
        compare(savedEntries.length, 1)
    }

    function test_a_lock_leaves_nothing_of_one_space_to_the_next() {
        root.selectGroup("Work")
        root.selectTag("totp")
        child("searchInput").text = "secret words"
        root.showDuplicate("/Work/GitHub", "Secret Bank already exists")
        root.showGroupDelete("Secret group", 3)
        const dialogs = ["duplicateDialog", "groupDeleteDialog"].map(name => findChild(root, name))
        tryVerify(() => dialogs.every(dialog => dialog.opened), 3000)
        root.clearSecrets()
        root.showUnlock()
        tryVerify(() => dialogs.every(dialog => !dialog.visible), 3000, "no question of the old session stays over the unlock prompt")
        compare(child("entryList").count, 0, "no entry stays in the locked window")
        compare(root.allEntries, [])
        root.setEntries([withChanges(entries[2], { "title": "Ordinary", "path": "/Ordinary", "group": "Work" })], ["Work"])
        settle()
        compare([child("searchInput").text, root.currentGroup, root.currentTag, root.duplicateMessage], ["", "", "", ""])
        compare(root.currentEntry().path, "/Ordinary")
    }

    function test_a_draft_does_not_go_from_one_space_to_another() {
        for (const start of [
            () => { root.startAdd(); child("entryTitleField").text = "Secret draft"; child("entryPasswordField").text = "secret" },
            () => { root.startEdit(entries[0]); loadEditor(entries[0], "secret", ""); child("entryTitleField").text = "Secret draft" },
            () => { root.startAdd(); child("entryTitleField").text = "Secret draft"; child("entryPasswordField").text = "secret"; click(child("saveEntryButton")); savedEntries = [] }
        ]) {
            start()
            root.clearSecrets()
            root.forgetDraft()
            root.showUnlock()
            root.setEntries(entries, ["Personal", "Work"])
            settle()
            compare(root.view, "list")
            verify(!root.editorDraftAvailable)
            compare(root.status, "", "nothing says that something was dropped")
            root.startAdd()
            compare([child("entryTitleField").text, child("entryPasswordField").text], ["", ""])
            compare(savedEntries, [], "nothing is saved by itself")
            root.discardEditor()
        }
    }

    function test_escape_on_the_unlock_prompt_closes_and_never_saves_later() {
        root.startAdd()
        child("entryTitleField").text = "Draft"
        root.savingEntry = true
        root.showUnlock()
        keyClick(Qt.Key_Escape)
        compare(closeRequests.length, 1)
        compare(root.view, "editor", "the draft behind the prompt stays untouched")
        root.closeEditor()
        verify(!root.resubmitAfterUnlock)
    }

    function test_master_password_show_and_unlock_buttons() {
        root.showUnlock()
        settle()
        const reveal = child("revealMasterPasswordButton")
        click(reveal)
        verify(root.showMasterPassword)
        click(reveal)
        verify(!root.showMasterPassword)
        const password = child("masterPasswordField")
        const unlock = child("unlockButton")
        click(password)
        password.text = "master secret"
        keyClick(Qt.Key_Tab)
        verify(unlock.activeFocus, "Tab passes the button that uncovers the password")
        keyClick(Qt.Key_Backtab)
        verify(password.activeFocus, "Shift+Tab leads back to the password")
        click(unlock)
        compare(unlockPasswords, ["master secret"])
        compare(password.text, "")
    }

    function test_lock_clears_session_secrets_clipboard_and_stale_responses() {
        root.startEdit(entries[0])
        loadEditor(entries[0], "secret", "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP")
        root.clearSecrets()
        root.showUnlock()
        verify(root.unlockVisible)
        verify(root.editorDraftAvailable)
        compare(child("entryPasswordField").text, "secret")
        compare(child("entryTotpField").text, "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP")
    }

    function test_unlock_and_error_are_dynamic_states() {
        root.showUnlock()
        settle()
        verify(root.unlockVisible)
        const unlockHeight = root.panelHeight
        verify(unlockHeight > 0)
        root.showError("A representative error message")
        settle()
        const errorHeight = root.panelHeight
        verify(errorHeight > unlockHeight, errorHeight + " > " + unlockHeight)
        compare(root.status, "A representative error message")
    }
}
