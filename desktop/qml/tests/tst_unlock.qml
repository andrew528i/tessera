import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayUnlock"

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

    function test_unlock_without_a_save_keeps_the_draft_and_locking_clears_it() {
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
        root.showUnlock()
        root.setEntries(entries, ["Personal", "Work"])
        settle()
        compare(root.view, "list")
        compare(savedEntries.length, 1)
        verify(!root.editorDraftAvailable)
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
        password.text = "master secret"
        click(child("unlockButton"))
        compare(unlockPasswords, ["master secret"])
        compare(password.text, "")
    }

    function test_lock_clears_session_secrets_clipboard_and_stale_responses() {
        root.startEdit(entries[0])
        loadEditor(entries[0], "secret", "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP")
        root.clearSecrets()
        root.showUnlock()
        verify(root.unlockVisible)
        verify(!root.editorDraftAvailable)
        compare(child("entryPasswordField").text, "")
        compare(child("entryTotpField").text, "")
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
