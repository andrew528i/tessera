import QtQuick
import QtQuick.Dialogs
import QtTest
import "../Files.js" as Files

OverlayTestCase {
    name: "OverlayImportExport"

    function test_files_are_named_the_same_way_on_every_system() {
        for (const [url, path, name, folder] of [
            ["file:///home/alex/My%20vault.tessera", "/home/alex/My vault.tessera", "My vault.tessera", "/home/alex"],
            ["file:///C:/Users/Alex/a%20b.csv", "C:/Users/Alex/a b.csv", "a b.csv", "C:/Users/Alex"],
            ["file://nas/share/a.csv", "//nas/share/a.csv", "a.csv", "//nas/share"],
            ["C:\\Users\\Alex\\a.csv", "C:\\Users\\Alex\\a.csv", "a.csv", "C:\\Users\\Alex"],
            ["/tmp/a\\b.csv", "/tmp/a\\b.csv", "a\\b.csv", "/tmp"]
        ]) {
            compare(Files.localPath(url), path)
            compare(Files.name(path), name)
            compare(Files.folder(path), folder)
        }
    }

    function test_import_flows_from_source_to_preview_placement_and_summary() {
        root.showImportExport()
        settle()
        compare(root.view, "importExport")
        const view = child("importExport")
        compare(view.stage, "home")
        click(child("importButton"))
        compare(view.stage, "source")
        click(child("importSourceKeepass"))
        compare(view.source, "keepass")
        compare(view.stage, "pick")
        view.pickFile("/tmp/export.xml")
        compare(view.fileName, "export.xml")
        compare(view.stage, "pick")
        compare(view.groupName, "KeePassXC")
        compare(importPreviewRequests, [["/tmp/export.xml", "", ""]])
        root.setImportPreview({
            "format": "keepass-xml",
            "source": "keepassxc",
            "needsPassword": false,
            "logins": 2,
            "notes": 1,
            "cards": 0,
            "ssh": 0,
            "passkeys": 1,
            "total": 3,
            "skipped": [{ "title": "Old", "reason": "recycle-bin" }],
            "warnings": [{ "kind": "lost-tags", "title": "Mail" }],
            "rows": [
                { "key": "a", "title": "Mail", "in_recycle_bin": false, "status": { "kind": "copy" } },
                { "key": "b", "title": "Old", "in_recycle_bin": true, "status": { "kind": "new" } }
            ]
        })
        compare(view.stage, "preview")
        compare(child("importPreviewCounts").text, "1 login · 1 note · 1 passkey")
        compare(child("importPreviewAlready").text, "Already in Tessera · 1")
        compare(child("importPreviewRecycle").text, "From the recycle bin · 1")
        click(child("importNextButton"))
        compare(view.stage, "placement")
        compare(view.placement, "folders")
        click(child("importConfirmButton"))
        compare(importRequests, [["/tmp/export.xml", "", "", "folders", "KeePassXC"]])
        root.importFinished({ "activity": "a1", "added": 3, "groups": 2, "weak": 0, "reused": 0, "replaced": 0, "copied": 0, "updated": 0, "duplicates": 1, "renamed": 0, "skipped": [] })
        compare(view.stage, "summary")
        compare(child("importSummaryText").text, "3 entries imported")
        compare(child("importGroupsText").text, "2 groups")
        verify(!child("openHealth").visible)
        compare(view.password, "")
        click(child("importDoneButton"))
        compare(view.stage, "home")
        compare(root.view, "importExport")
        keyClick(Qt.Key_Escape)
        compare(root.view, "list")
    }

    function test_tessera_backup_stands_in_the_same_flow_and_key_file_is_optional() {
        root.showImportExport()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceTessera"))
        compare(view.source, "tessera")
        compare(view.placement, "folders")
        view.pickFile("/tmp/backup.tessera")
        view.password = "master"
        click(child("importPreviewButton"))
        compare(importPreviewRequests, [["/tmp/backup.tessera", "master", ""]])
        root.setImportPreview({ "format": "tessera-backup", "source": "tessera", "needsPassword": true, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] })
        click(child("importNextButton"))
        click(child("importPlaceNone"))
        click(child("importConfirmButton"))
        compare(importRequests, [["/tmp/backup.tessera", "master", "", "none", ""]])
        root.importFinished({ "activity": "a2", "added": 1, "duplicates": 0, "renamed": 0, "skipped": [] })
        click(child("importDoneButton"))
        compare(view.stage, "home")

        root.showImportExport()
        click(child("importButton"))
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/base.kdbx")
        compare(importPreviewRequests[1], ["/tmp/base.kdbx", "", ""])
        view.openFailed("this file needs the password", "wrong-password")
        view.pickKeyFile("/tmp/base.key")
        view.password = ""
        click(child("importPreviewButton"))
        compare(importPreviewRequests[2], ["/tmp/base.kdbx", "", "/tmp/base.key"])
    }

    function test_skipped_and_warning_items_appear_once_in_one_format() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        view.setPreview({
            "format": "bitwarden-json",
            "source": "bitwarden",
            "needsPassword": false,
            "logins": 2,
            "notes": 1,
            "cards": 0,
            "ssh": 0,
            "passkeys": 0,
            "total": 3,
            "skipped": [{ "title": "Old bank note", "reason": "too-large" }],
            "warnings": [{ "kind": "too-large", "title": "Old bank note" }]
        })
        settle()
        const notices = view.importNotices()
        compare(notices.length, 1)
        compare(notices[0].title, "Old bank note")
        compare(notices[0].reason, "too large")
        compare(child("importPreviewNotice").text, "“Old bank note”: too large")

        view.setPreview({
            "format": "bitwarden-json", "source": "bitwarden", "needsPassword": false,
            "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1,
            "skipped": [{ "title": "My ssh key", "reason": "ssh" }],
            "warnings": [{ "kind": "expired", "title": "Expired" }],
            "rows": []
        })
        settle()
        const withSsh = view.importNotices()
        verify(withSsh.some(item => item.title === "My ssh key" && item.reason === "SSH keys are not supported in this version"))
        verify(withSsh.some(item => item.title === "Expired" && item.reason === "expired"))
    }

    function test_wrong_password_and_key_file_paths_are_calm() {
        root.showImportExport()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceKeepass"))
        compare(view.placement, "folders")
        view.pickFile("/tmp/Passwords.kdbx")
        compare(view.stage, "pick")
        compare(importPreviewRequests[0], ["/tmp/Passwords.kdbx", "", ""])
        view.openFailed("this file needs a password or a key file", "wrong-password", importPreviewRequestIds[0])
        compare(view.stage, "credentials")
        verify(child("importFileName").visible)
        verify(child("importFileNameIcon").source.toString().indexOf("source-keepassxc.svg") >= 0)
        verify(child("chooseImportKeyFile").visible, "the key file is offered before a password fails")
        verify(!child("importError").visible, "nothing failed before the user typed a password")
        tryVerify(() => child("importPassword").activeFocus, 1000, "the password field takes the keyboard when the step opens")
        verify(!child("importIssueTitle").visible)
        verify(!child("importKeyFileName").visible)
        click(child("importPreviewButton"))
        compare(importPreviewRequests[1], ["/tmp/Passwords.kdbx", "", ""])
        view.openFailed("this file needs a password or a key file", "wrong-password", importPreviewRequestIds[1])
        compare(view.stage, "credentials")
        compare(child("importError").text, "Enter the password this file was made with.")
        verify(child("importError").visible)
        view.password = "secret"
        click(child("importPreviewButton"))
        compare(importPreviewRequests[2], ["/tmp/Passwords.kdbx", "secret", ""])
        view.openFailed("Wrong password", "wrong-password")
        compare(view.stage, "credentials")
        compare(child("importError").text, "Wrong password, or this file also needs a key file")
        verify(child("importError").visible)
        compare(child("importPassword").selectedText.length, child("importPassword").text.length, "typing again replaces the refused password")
        verify(child("chooseImportKeyFile").visible, "Choose key file sits right under the line")
        verify(!child("importIssueTitle").visible)
        view.pickKeyFile("/tmp/Passwords.key")
        compare(child("importKeyFileName").text, "Key file: Passwords.key")
        verify(!child("chooseImportKeyFile").visible)
        verify(child("removeImportKeyFile").visible)
        click(child("removeImportKeyFile"))
        compare(view.keyFilePath, "")
        verify(!child("importKeyFileName").visible)
        verify(child("chooseImportKeyFile").visible)
        view.pickKeyFile("/tmp/Passwords.key")
        view.openFailed("Wrong password", "wrong-password")
        compare(child("importIssueTitle").text, "Wrong password")
        compare(child("importError").text, "Enter the password this file was made with.")
    }

    function test_an_import_answer_reaches_only_the_flow_that_started_it() {
        root.showImportExport()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceBitwarden"))
        view.pickFile("/tmp/bitwarden.json")
        root.setImportPreview({ "format": "bitwarden-json", "source": "bitwarden", "needsPassword": false, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [], "rows": [] }, importPreviewRequestIds[0])
        click(child("importNextButton"))
        click(child("importConfirmButton"))
        compare(importRequests.length, 1)
        const mine = importRequestIds[0]
        verify(mine > 0)
        const other = mine + 100
        root.importFinished({ "activity": "elsewhere", "added": 7, "skipped": [] }, other)
        compare(view.stage, "placement", "an import finished in the main window leaves this flow alone")
        compare(view.report, ({}))
        root.importFailed("Wrong password", "wrong-password", other)
        compare(view.stage, "placement", "a failure of another window's import leaves this flow alone")
        verify(!child("importError").visible)
        root.importFinished({ "activity": "mine", "added": 1, "imported": [{ "id": "id1", "title": "Mail", "group": "", "outcome": "new" }], "skipped": [] }, mine)
        compare(view.stage, "summary")
        compare(view.report.activity, "mine")
        root.importFinished({ "activity": "late", "added": 2, "skipped": [] }, mine)
        compare(view.report.activity, "mine", "an answer is used once")
    }

    function test_unsupported_damaged_and_empty_files_are_calm() {
        root.showImportExport()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceBitwarden"))
        view.pickFile("/tmp/bitwarden-restricted.json")
        view.openFailed("restricted message", "restricted")
        compare(view.stage, "pick")
        compare(child("importPickIssueTitle").text, "This file opens only in Bitwarden")
        compare(child("importPickError").text, "Export again and choose “Password protected” JSON")
        verify(child("importPickHow").visible)
        click(child("importPickHow"))
        compare(child("importPickHowStep1").text, "1. Open Bitwarden → Settings → Export vault")
        compare(child("importPickHowStep3").text, "3. Enter a file password and export")
        verify(child("importChooseAnother").visible)
        verify(!child("chooseImportFile").visible)
        click(child("importPickHow"))
        verify(child("importPickHowStep1") === null)

        view.openFailed("not readable", "unsupported")
        compare(child("importPickIssueTitle").text, "This file is not supported")
        compare(child("importPickError").text, "Choose a file exported from one of the apps above")
        view.openFailed("not readable", "damaged")
        compare(child("importPickIssueTitle").text, "This file is damaged")
        compare(child("importPickError").text, "It could not be read. Export it again from the app that made it.")
        view.openFailed("not readable", "unreadable")
        compare(child("importPickIssueTitle").text, "This file cannot be read")
        compare(child("importPickError").text, "Check that you can open it, or choose another file.")
        view.setPreview({ "total": 0 })
        compare(view.stage, "pick")
        compare(child("importPickIssueTitle").text, "Nothing to import")
        compare(child("importPickError").text, "This file has no entries. Export it again from the app that made it.")
    }

    function test_export_asks_for_the_password_then_saves_a_backup() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("exportTesseraButton"))
        compare(view.stage, "exportCredentials")
        view.password = "master"
        view.chooseExportFile("/tmp/backup.tessera")
        compare(exportRequests, [["master", "/tmp/backup.tessera"]])
        root.exportFinished("Exported to /tmp/backup.tessera")
        compare(view.stage, "home")
        compare(view.password, "")
        compare(root.status, "Exported to /tmp/backup.tessera")
    }

    function test_export_appends_tessera_when_the_name_has_none() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("exportTesseraButton"))
        view.password = "master"
        view.chooseExportFile("/tmp/backup.bin")
        compare(exportRequests, [["master", "/tmp/backup.bin.tessera"]])
    }

    function test_a_failed_export_stays_in_the_export_flow_and_can_be_retried() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("exportTesseraButton"))
        view.password = "master"
        view.chooseExportFile("/tmp/locked/backup.tessera")
        view.exportFailed("The folder is read-only or you cannot write to it", "generic")
        compare(view.stage, "exportCredentials")
        compare(child("importExportTitle").text, "Export")
        compare(child("exportIssueTitle").text, "Could not export the file")
        compare(child("exportError").text, "The folder is read-only or you cannot write to it")
        compare(view.password, "master")
        compare(view.exportPath, "")
        view.chooseExportFile("/tmp/good.tessera")
        compare(exportRequests[1], ["master", "/tmp/good.tessera"])
        view.exportFailed("wrong password", "wrong-password")
        compare(view.stage, "exportCredentials")
        compare(child("exportIssueTitle").text, "Wrong password")
        compare(child("exportError").text, "Enter your master password and try again.")
    }

    function test_a_preview_response_after_back_does_not_pull_the_user_back() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/slow.kdbx")
        compare(view.stage, "pick")
        const stale = view.previewCurrent
        click(child("importExportBack"))
        compare(view.stage, "source")
        root.setImportPreview({ "format": "keepass-xml", "source": "keepassxc", "needsPassword": false, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] }, stale)
        settle()
        compare(view.stage, "source", "an answer to the abandoned preview is ignored")
        view.pickFile("/tmp/slow.kdbx")
        const staleError = view.previewCurrent
        click(child("importExportBack"))
        view.openFailed("Wrong password", "wrong-password", staleError)
        settle()
        compare(view.stage, "source", "an error for the abandoned preview is ignored")
        view.pickFile("/tmp/next.xml")
        root.setImportPreview({ "format": "keepass-xml", "source": "keepassxc", "needsPassword": false, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 1, "skipped": [], "warnings": [] })
        settle()
        compare(view.stage, "preview", "a fresh preview still opens")
    }

    function test_a_late_preview_for_the_first_file_is_not_shown_for_the_next_one() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/first.kdbx")
        const first = view.previewCurrent
        click(child("importExportBack"))
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/second.kdbx")
        const second = view.previewCurrent
        verify(first !== second, "every preview request has its own token")
        root.setImportPreview({ "format": "keepass-xml", "source": "keepassxc", "needsPassword": false, "logins": 7, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 7, "skipped": [], "warnings": [] }, first)
        settle()
        compare(view.stage, "pick", "the answer for the first file does not open the preview")
        root.setImportPreview({ "format": "keepass-xml", "source": "keepassxc", "needsPassword": false, "logins": 2, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 2, "skipped": [], "warnings": [] }, second)
        settle()
        compare(view.stage, "preview")
        compare(view.filePath, "/tmp/second.kdbx")
        compare(view.preview.total, 2)
    }

    function test_a_preview_row_reveal_is_disabled_during_the_throttle() {
        root.showImportExport()
        const view = child("importExport")
        view.setPreview({
            "total": 1, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "skipped": [],
            "rows": [{ "key": "c1", "title": "Shop", "status": { "kind": "new" }, "in_recycle_bin": false }]
        })
        settle()
        click(child("importPreviewRow:c1"))
        answerImportRow({
            "key": "c1", "title": "Shop", "status": { "kind": "new" },
            "fields": [{ "name": "password", "value": "fresh-secret", "protected": true, "shown": "fresh-secret", "masked": "••••••" }],
            "history": []
        })
        settle()
        click(child("importPreviewShow"))
        child("importPreviewCheckPassword").text = "secret"
        click(child("importPreviewCheckConfirm"))
        view.throttleSeconds = 5
        view.throttleMessage = "Too many wrong passwords. Try again in 5 s"
        root.setPasswordChecked(false, "Too many wrong passwords. Try again in 5 s")
        settle()
        verify(!child("importPreviewCheckConfirm").enabled, "Show is disabled during the wait")
        compare(child("importPreviewCheckError").text, "Too many wrong passwords. Try again in 5 s")
        view.throttleSeconds = 0
        view.throttleMessage = ""
        settle()
        compare(child("importPreviewCheckError").text, "", "the wait message clears when the wait ends")
        verify(child("importPreviewCheckConfirm").enabled)
    }

    function test_a_preview_with_only_skipped_items_offers_only_ways_out() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        view.setPreview({
            "format": "bitwarden-json", "source": "bitwarden", "needsPassword": false,
            "logins": 0, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 0,
            "skipped": [{ "title": "My ssh key", "reason": "ssh" }], "warnings": [], "rows": []
        })
        settle()
        compare(view.stage, "preview")
        compare(child("importPreviewCounts").text, "The file holds nothing new")
        compare(child("importPreviewNotice").text, "“My ssh key”: SSH keys are not supported in this version")
        verify(!child("importNextButton").visible, "no dead Continue when nothing can be imported")
        verify(child("importPreviewNothingBack").visible, "Back is offered when nothing can be imported")
        verify(child("importPreviewNothingChoose").visible, "another file can be picked")
        click(child("importPreviewNothingBack"))
        compare(view.stage, "pick")
    }

    function test_a_too_large_file_is_named_before_anything_is_read() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/huge.kdbx")
        view.openFailed("This file is too large", "too-large")
        compare(view.stage, "pick")
        compare(child("importPickIssueTitle").text, "This file is too large")
        compare(child("importPickError").text, "Files can be up to 24 MB.")
    }

    function test_export_asks_before_replacing_an_existing_file() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        view.fileExists = path => path === "/tmp/existing.tessera"
        click(child("exportTesseraButton"))
        view.password = "master"
        view.chooseExportFile("/tmp/existing.tessera")
        compare(exportRequests.length, 0, "nothing is written before the user agrees")
        verify(view.replaceOpen)
        compare(child("exportSaveDialog").options & FileDialog.DontConfirmOverwrite, FileDialog.DontConfirmOverwrite, "the file dialog does not ask a second time")
        const dialog = child("exportReplaceDialog")
        compare(dialog.title, "Replace existing.tessera?")
        compare(dialog.message, "existing.tessera already exists in /tmp. The backup will overwrite it.")
        compare(dialog.acceptVariant, "danger")
        view.confirmReplaceExport()
        compare(exportRequests, [["master", "/tmp/existing.tessera"]])
        verify(!view.replaceOpen)
        view.finishExport("Exported to /tmp/existing.tessera")
        settle()
        view.startExport()
        view.password = "master"
        view.chooseExportFile("/tmp/existing.tessera")
        verify(view.replaceOpen)
        view.cancelReplaceExport()
        verify(!view.replaceOpen)
        compare(exportRequests.length, 1, "cancelling keeps the old file")
    }

    function test_a_failed_export_after_leaving_shows_a_banner() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("exportTesseraButton"))
        view.password = "master"
        view.chooseExportFile("/tmp/gone.tessera")
        compare(exportRequests.length, 1)
        click(child("importExportBack"))
        compare(view.stage, "home")
        root.status = ""
        view.exportFailed("the export folder is read-only", "generic")
        settle()
        compare(view.stage, "home", "the abandoned export failure does not pull the user back")
        verify(root.status.indexOf("read-only") >= 0, "the failure is shown as a banner: " + root.status)
    }

    function test_an_abandoned_export_answer_is_not_applied_to_the_next_export() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("exportTesseraButton"))
        view.password = "master"
        view.chooseExportFile("/tmp/first.tessera")
        const first = view.exportCurrent
        click(child("importExportBack"))
        click(child("exportTesseraButton"))
        view.password = "master"
        view.chooseExportFile("/tmp/second.tessera")
        const second = view.exportCurrent
        verify(first !== second, "every export has its own token")
        root.status = ""
        view.finishExport("Exported to /tmp/first.tessera", first)
        settle()
        compare(view.stage, "exportCredentials", "the late answer for the first file does not close the second export")
        compare(view.exportPath, "/tmp/second.tessera")
        verify(view.exportPending)
        compare(root.status, "Exported to /tmp/first.tessera", "the first export is still reported")
        view.exportFailed("Wrong password", "wrong-password", first)
        settle()
        verify(view.exportPending, "an answer that was already used is ignored")
        compare(child("exportError").visible, false)
        view.finishExport("Exported to /tmp/second.tessera", second)
        settle()
        compare(view.stage, "home")
        compare(root.status, "Exported to /tmp/second.tessera")
    }

    function test_a_busy_answer_lets_the_user_try_again() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("exportTesseraButton"))
        view.password = "master"
        view.chooseExportFile("/tmp/busy.tessera")
        view.exportFailed("Tessera is busy. Try again in a moment.", "busy", view.exportCurrent)
        settle()
        compare(view.stage, "exportCredentials")
        compare(view.exportPath, "")
        compare(child("exportError").text, "Tessera is busy. Try again in a moment.")
        verify(child("exportChooseButton").enabled, "the export can be started again")
        view.reset()
        click(child("importButton"))
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/busy.kdbx")
        verify(view.previewPending)
        view.openFailed("Tessera is busy. Try again in a moment.", "busy", view.previewCurrent)
        settle()
        verify(!view.previewPending, "the pick screen does not wait for an answer that never comes")
        compare(view.stage, "pick")
        compare(child("importPickError").text, "Tessera is busy. Try again in a moment.")
    }

    function test_export_throttle_counts_down_and_disables_the_button() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("exportTesseraButton"))
        view.password = "master"
        view.chooseExportFile("/tmp/throttled.tessera")
        view.throttleSeconds = 5
        view.throttleMessage = "Too many wrong passwords. Try again in 5 s"
        view.exportFailed("Too many wrong passwords. Try again in 5 s", "throttled")
        settle()
        compare(view.stage, "exportCredentials")
        compare(child("exportError").text, "Too many wrong passwords. Try again in 5 s")
        verify(!child("exportChooseButton").enabled, "the export button is disabled during the wait")
        view.throttleSeconds = 3
        view.throttleMessage = "Too many wrong passwords. Try again in 3 s"
        compare(child("exportError").text, "Too many wrong passwords. Try again in 3 s")
        view.throttleSeconds = 0
        view.throttleMessage = ""
        settle()
        compare(child("exportError").visible, false, "the wait message clears when the wait ends")
        verify(child("exportChooseButton").enabled)
    }

    function test_export_dialog_keeps_the_file_name_the_user_typed() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        view.startExport()
        view.password = "master"
        click(child("exportChooseButton"))
        const request = view.fileDialogRequest
        verify(request > 0, "a file dialog request is sent")
        compare(child("importExport").fileDialogPurpose, "export")
        root.setFileChosen(request, "/tmp/my-backup.tessera", "")
        compare(exportRequests, [["master", "/tmp/my-backup.tessera"]], "the name the user chose is exported")
    }

    function test_a_file_the_native_dialog_already_confirmed_is_not_asked_about_again() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        view.fileExists = path => path === "/tmp/existing.tessera" || path === "/tmp/plain.tessera"
        view.startExport()
        view.password = "master"
        click(child("exportChooseButton"))
        root.setFileChosen(view.fileDialogRequest, "/tmp/existing.tessera", "")
        verify(!view.replaceOpen, "the native dialog already asked about replacing this file")
        compare(exportRequests, [["master", "/tmp/existing.tessera"]])
        view.finishExport("Exported to /tmp/existing.tessera")
        view.startExport()
        view.password = "master"
        click(child("exportChooseButton"))
        root.setFileChosen(view.fileDialogRequest, "/tmp/plain", "")
        verify(view.replaceOpen, "the name gained .tessera, so that file was never confirmed")
        compare(view.pendingExportPath, "/tmp/plain.tessera")
    }

    function test_a_second_click_does_not_open_a_second_file_dialog() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceKeepass"))
        click(child("chooseImportFile"))
        const request = view.fileDialogRequest
        click(child("chooseImportFile"))
        compare(view.fileDialogRequest, request, "the open dialog keeps its request")
        root.setFileChosen(request, "/tmp/first.kdbx", "")
        compare(view.filePath, "/tmp/first.kdbx", "the answer from the dialog the user saw is used")
    }

    function test_a_failed_native_dialog_falls_back_to_the_qt_dialog_in_the_same_folder() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceKeepass"))
        click(child("chooseImportFile"))
        root.setFileChosen(view.fileDialogRequest, "", "org.freedesktop.portal.Error.Failed")
        compare(view.fileDialogRequest, 0)
        const fallback = child("importFileDialog")
        verify(fallback.visible, "the fallback dialog opens")
        compare(String(fallback.currentFolder).replace(/\/+$/, ""), String(view.sourceFolder()).replace(/\/+$/, ""))
        fallback.close()
        view.startExport()
        view.password = "master"
        click(child("exportChooseButton"))
        root.setFileChosen(view.fileDialogRequest, "", "")
        compare(exportRequests.length, 0, "a cancelled dialog exports nothing")
        verify(!child("exportSaveDialog").visible, "a cancel is not a failure")
    }

    function test_import_and_key_files_are_chosen_through_the_native_dialog() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("importButton"))
        click(child("importSourceKeepass"))
        click(child("chooseImportFile"))
        const request = view.fileDialogRequest
        verify(request > 0)
        compare(view.fileDialogPurpose, "import")
        root.setFileChosen(request, "/tmp/My Passwords.kdbx", "")
        compare(view.filePath, "/tmp/My Passwords.kdbx")
        compare(view.fileName, "My Passwords.kdbx")
        view.openFailed("this file needs the password", "wrong-password")
        click(child("chooseImportKeyFile"))
        const keyRequest = view.fileDialogRequest
        compare(view.fileDialogPurpose, "key")
        root.setFileChosen(keyRequest, "/tmp/passwords.key", "")
        compare(view.keyFilePath, "/tmp/passwords.key")
        root.setFileChosen(request, "/tmp/late.kdbx", "")
        compare(view.filePath, "/tmp/My Passwords.kdbx", "a late answer for an old request is ignored")
    }

    function test_opening_a_tessera_file_goes_to_its_password_step() {
        root.openImport("/tmp/opened.tessera")
        compare(root.view, "importExport")
        const view = child("importExport")
        compare(view.stage, "credentials")
        compare(view.source, "tessera")
        compare(view.filePath, "/tmp/opened.tessera")
        compare(view.fileName, "opened.tessera")
    }

    function test_import_header_has_the_back_arrow_on_the_left_and_import_title() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        compare(child("importExportTitle").text, "Import and export")
        click(child("importButton"))
        compare(view.stage, "source")
        compare(child("importExportTitle").text, "Import")
        const back = child("importExportBack")
        const title = child("importExportTitle")
        verify(back.mapToItem(root.contentItem, 0, 0).x < title.mapToItem(root.contentItem, 0, 0).x)
    }

    function test_browser_sources_and_found_profiles_are_offered() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("importButton"))
        compare(view.stage, "source")
        click(child("importOtherBrowsers"))
        click(child("importSourceChrome"))
        compare(view.source, "chrome")
        compare(view.stage, "pick")
        view.pickFile("/tmp/Chrome Passwords.csv")
        compare(importPreviewRequests[0], ["/tmp/Chrome Passwords.csv", "", ""])
        root.setImportPreview({ "format": "chrome-csv", "source": "chrome", "needsPassword": false, "logins": 6, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 6, "skipped": [], "warnings": [] })
        compare(view.stage, "preview")
        view.reset()
        click(child("importButton"))
        click(child("importSourceFirefoxDevice"))
        compare(view.source, "firefox-device")
        compare(view.fileName, "")
        compare(importPreviewRequests[1], ["/home/person/.mozilla/firefox/abc.default-release", "", ""])
        root.setImportPreview({ "format": "firefox-csv", "source": "firefox", "needsPassword": false, "logins": 5, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "total": 5, "skipped": [], "warnings": [] })
        compare(view.stage, "preview")
        view.reset()
        click(child("importButton"))
        click(child("importSourceChromeDevice"))
        compare(view.source, "chrome-device")
        compare(view.stage, "pick")
        view.pickFile("/tmp/from-chrome.csv")
        compare(importPreviewRequests[2], ["/tmp/from-chrome.csv", "", ""])
        view.reset()
        keyClick(Qt.Key_Escape)
        compare(root.view, "list")
    }

    function test_opening_while_locked_opens_import_after_unlock() {
        root.showUnlock()
        root.openImport("/tmp/later.tessera")
        compare(root.view, "list")
        compare(root.pendingImportPath, "/tmp/later.tessera")
        root.setEntries(entries, ["Personal", "Work"])
        tryVerify(() => root.view === "importExport", 5000, "the import opens after unlock")
        compare(child("importExport").filePath, "/tmp/later.tessera")
    }

    function test_review_sections_open_a_row_preview_with_a_quick_check() {
        root.showImportExport()
        const view = child("importExport")
        view.filePath = "/tmp/shop.csv"
        view.password = "secret"
        root.setImportPreview({
            "total": 3, "logins": 3, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "skipped": [],
            "rows": [
                { "key": "c1", "title": "Shop", "status": { "kind": "conflict", "existing_id": "e1" }, "in_recycle_bin": false },
                { "key": "n1", "title": "New one", "status": { "kind": "new" }, "in_recycle_bin": false },
                { "key": "p1", "title": "Old", "status": { "kind": "copy", "existing_id": "e2" }, "in_recycle_bin": false }
            ]
        })
        settle()
        compare(child("importPreviewConflicts").text, "Conflicts · 1")
        compare(child("importPreviewNew").text, "New entries · 1")
        compare(child("importPreviewAlready").text, "Already in Tessera · 1")
        click(child("importPreviewRow:c1"))
        compare(importRowRequests, [["/tmp/shop.csv", "secret", "", "c1"]])
        answerImportRow({
            "key": "c1", "title": "Shop", "status": { "kind": "conflict", "existing_id": "e1" },
            "fields": [
                { "name": "password", "value": "fresh-secret", "protected": true, "shown": "fresh-secret", "masked": "••••••" }
            ],
            "existing": { "id": "e1", "title": "Shop", "fields": [
                { "name": "password", "value": "old-secret", "protected": true, "shown": "old-secret", "masked": "••••••" }
            ] },
            "history": [{ "at": 1700000000000, "fields": [{ "name": "password", "value": "older-secret", "protected": true, "shown": "older-secret", "masked": "••••••" }] }]
        })
        settle()
        verify(child("importPreviewTitle") !== null && child("importPreviewTitle").visible, "the row preview opens")
        compare(child("importPreviewTitle").text, "Shop")
        compare(child("importPreviewStatus").text, "Conflicts with “Shop”")
        compare(child("importPreviewFile:password").text, "••••••")
        compare(child("importPreviewExisting:password").text, "••••••")
        compare(child("importPreviewHistory").text, "History · 1")
        compare(child("importPreviewVersionField:password").text, "••••••")
        click(child("importPreviewShow"))
        settle()
        verify(child("importPreviewCheckPassword") !== null, "the quick check asks for the master password")
        child("importPreviewCheckPassword").text = "secret"
        click(child("importPreviewCheckConfirm"))
        compare(verifyRequests, ["secret"])
        root.setPasswordChecked(false, "Wrong password")
        settle()
        verify(child("importPreviewCheckError").visible, "a wrong password is shown")
        compare(child("importPreviewFile:password").text, "••••••")
        child("importPreviewCheckPassword").text = "secret"
        click(child("importPreviewCheckConfirm"))
        root.setPasswordChecked(true, "")
        settle()
        compare(child("importPreviewFile:password").text, "fresh-secret")
        compare(child("importPreviewExisting:password").text, "old-secret")
        compare(child("importPreviewVersionField:password").text, "older-secret")
        click(child("importPreviewClose"))
        settle()
        verify(child("importPreviewTitle") === null || !child("importPreviewTitle").visible, "the row preview closes")
    }

    function test_back_and_cancel_exist_at_every_step_and_escape_goes_back() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        verify(!child("importExportCancel").visible, "no cancel on the landing")
        click(child("importButton"))
        compare(view.stage, "source")
        verify(child("importExportBack").visible)
        verify(child("importExportCancel").visible)
        keyClick(Qt.Key_Escape)
        compare(view.stage, "home")
        click(child("importButton"))
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/a.kdbx")
        compare(view.stage, "pick")
        click(child("importExportCancel"))
        compare(view.stage, "home")
        compare(view.source, "")
        verify(!view.previewPending, "cancel abandons the pending preview")
        click(child("exportTesseraButton"))
        compare(view.stage, "exportCredentials")
        verify(child("importExportCancel").visible)
        view.password = "master"
        click(child("exportChooseButton"))
        compare(view.fileDialogPurpose, "export")
        click(child("importExportCancel"))
        compare(view.stage, "home")
        compare(view.fileDialogPurpose, "", "cancel forgets the pending file dialog")
        compare(view.password, "")

        view.chooseSource()
        click(child("importSourceTessera"))
        view.pickFile("/tmp/backup.tessera")
        compare(view.stage, "credentials")
        view.password = "master"
        view.requestPreview()
        root.setImportPreview({ "total": 1, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "skipped": [], "warnings": [], "rows": [] })
        compare(view.stage, "preview")
        click(child("importNextButton"))
        compare(view.stage, "placement")
        for (const [stage, previous] of [["placement", "preview"], ["preview", "credentials"], ["credentials", "pick"]]) {
            compare(view.stage, stage)
            verify(child("importExportBack").visible && child("importExportBack").enabled, stage)
            verify(child("importExportCancel").visible && child("importExportCancel").enabled, stage)
            keyClick(Qt.Key_Escape)
            compare(view.stage, previous, "Escape steps back from " + stage)
        }
    }

    function test_escape_does_not_step_back_while_the_import_runs() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        view.chooseSource()
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/a.xml")
        root.setImportPreview({ "total": 1, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "skipped": [], "warnings": [], "rows": [] })
        click(child("importNextButton"))
        click(child("importConfirmButton"))
        root.loading = true
        keyClick(Qt.Key_Escape)
        compare(view.stage, "placement", "the running import keeps its step")
        verify(!child("importExportCancel").enabled)
        root.loading = false
    }

    function test_one_group_needs_a_name() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        view.chooseSource()
        click(child("importSourceTessera"))
        view.pickFile("/tmp/backup.tessera")
        view.password = "master"
        view.requestPreview()
        root.setImportPreview({ "total": 1, "logins": 1, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "skipped": [], "warnings": [], "rows": [] })
        click(child("importNextButton"))
        click(child("importPlaceGroup"))
        compare(view.groupName, "")
        verify(!child("importConfirmButton").enabled)
        verify(child("importGroupNameHint").visible)
        view.requestImport()
        compare(importRequests.length, 0)
        view.groupName = "  Old laptop "
        verify(child("importConfirmButton").enabled)
        click(child("importConfirmButton"))
        compare(importRequests, [["/tmp/backup.tessera", "master", "", "group", "Old laptop"]])
    }

    function test_a_large_preview_scrolls_and_keeps_continue_reachable() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        view.pickFile("/tmp/big.csv")
        const rows = []
        for (let index = 0; index < 269; ++index) {
            rows.push({ "key": "k" + index, "title": "Entry " + index, "in_recycle_bin": false, "status": { "kind": "new" } })
        }
        root.setImportPreview({ "total": 269, "logins": 269, "notes": 0, "cards": 0, "ssh": 0, "passkeys": 0, "skipped": [], "warnings": [], "rows": rows })
        settle()
        const scroll = child("importPreviewScroll")
        verify(scroll.contentHeight > scroll.height, "the long list scrolls")
        verify(child("importNextButton").visible)
        const button = child("importNextButton")
        const bottom = button.mapToItem(root.contentItem, 0, 0).y + button.height
        verify(bottom <= root.height, "Continue stays inside the window: " + bottom + " of " + root.height)
        const header = child("importPreviewNew")
        header.forceActiveFocus()
        keyClick(Qt.Key_Space)
        compare(view.newExpanded, false, "a section header toggles from the keyboard")
        keyClick(Qt.Key_Space)
        compare(view.newExpanded, true)
    }

    function test_result_screen_summarizes_entries_groups_and_undo() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        root.importFinished({
            "activity": "act9", "added": 2, "replaced": 1, "updated": 0, "copied": 2, "skipped_user": 1, "skipped_copies": 1, "skipped_recycle": 0,
            "groups": 2, "weak": 1, "reused": 0,
            "group_names": ["Work", "Home"], "created_group_names": ["Home"],
            "imported": [
                { "id": "id1", "title": "Mail", "group": "Work", "outcome": "new" },
                { "id": "id2", "title": "Bank", "group": "Home", "outcome": "new" },
                { "id": "id3", "title": "Card (Bitwarden)", "group": "Work", "outcome": "renamed" },
                { "id": "id5", "title": "Mail (Bitwarden)", "group": "Work", "outcome": "copied" },
                { "id": "id4", "title": "Shop", "group": "", "outcome": "updated" }
            ],
            "skipped": [{ "title": "Old note", "reason": "too-large" }]
        })
        settle()
        compare(view.stage, "summary")
        compare(child("importSummaryText").text, "5 entries imported")
        compare(child("importCountsText").text, "2 new · 1 updated · 2 copied · 3 skipped")
        compare(child("importSkippedText").text, "1 skipped by you · 1 duplicate skipped")
        compare(child("importGroupsText").text, "In the group Work · New group: Home")
        compare(child("importResultNotice").text, "“Old note” was not imported: too large")
        compare(child("importResultList").count, 5)
        compare(child("importResultOutcome:id3").text, "Copied")
        compare(child("importResultOutcome:id5").text, "Copied", "a kept copy and a copy of a known entry read the same")
        compare(child("importResultGroup:id1").text, "Work")
        verify(!child("importResultGroup:id4").visible, "no group line for an entry without a group")
        compare(child("importResultRow:id1").Accessible.name, "Mail, Work, New")
        verify(child("importDoneButton").activeFocus, "the keyboard starts on Done, not on the first of many rows")
        click(child("importResultRow:id1"))
        compare(openInMainRequests, ["id1"])
        verify(!child("importExportCancel").visible, "the result screen has Done, not Cancel")
        verify(child("importUndoButton").visible)
        click(child("importUndoButton"))
        compare(undoPreviewRequests, ["act9"], "the undo asks what it will change first")
        verify(!view.undoConfirmOpen)
        verify(child("importUndoProgress").visible)
        verify(!child("importUndoButton").visible)
        root.setUndoPreview("other", { "entries": 9, "edited": 0, "restored": 0, "groups": [], "undone": false })
        verify(!view.undoConfirmOpen, "a preview for another import is ignored")
        root.setUndoPreview("act9", { "entries": 4, "edited": 1, "restored": 1, "groups": ["Home"], "undone": false })
        verify(view.undoConfirmOpen)
        compare(child("importUndoText").text, "4 entries will move to the trash. They can be restored for 30 days. 1 of them was edited after the import. 1 entry will go back to its previous version. The group Home that the import created will be removed, restoring its entries brings it back.")
        click(child("importUndoConfirm"))
        compare(undoImportRequests, ["act9"])
        verify(view.undoPending)
        verify(!child("importDoneButton").enabled)
        compare(child("importUndoProgress").text, "Undoing the import…")
        root.setImportUndone("act9")
        settle()
        verify(view.reportUndone)
        verify(!view.undoPending)
        compare(child("importSummaryText").text, "Import undone")
        compare(child("importUndoneText").text, "4 entries moved to the trash. They can be restored for 30 days. 1 entry went back to its previous version. The group Home was removed.")
        verify(!child("importCountsText").visible)
        verify(!child("importResultList").visible, "the undone entries are no longer offered")
        verify(!child("importGroupsText").visible)
        verify(!child("openHealth").visible)
        verify(!child("importUndoButton").visible)
        click(child("importDoneButton"))
        compare(view.stage, "home")
    }

    function test_undoing_an_import_that_only_updated_says_nothing_went_to_the_trash() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        root.importFinished({ "activity": "act7", "added": 0, "replaced": 0, "updated": 1, "copied": 0, "imported": [{ "id": "id1", "title": "Mail", "group": "", "outcome": "updated" }], "skipped": [] })
        settle()
        click(child("importUndoButton"))
        root.setUndoPreview("act7", { "entries": 0, "edited": 0, "restored": 1, "groups": [], "undone": false })
        compare(child("importUndoText").text, "1 entry will go back to its previous version.")
        click(child("importUndoConfirm"))
        root.setImportUndone("act7")
        settle()
        compare(child("importUndoneText").text, "1 entry went back to its previous version.")
        verify(!child("importUndoneText").text.includes("trash"))
    }

    function test_a_failed_or_refused_undo_is_shown_on_the_result_screen() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        root.importFinished({ "activity": "act8", "added": 1, "imported": [{ "id": "id1", "title": "Mail", "group": "", "outcome": "new" }], "skipped": [] })
        settle()
        click(child("importUndoButton"))
        verify(root.activityFailed("act8", "Tessera is busy. Try again in a moment."))
        compare(child("importResultError").text, "Tessera is busy. Try again in a moment.")
        verify(child("importUndoButton").visible, "the user can try again")
        compare(view.stage, "summary", "an undo failure never sends the user to the file picker")
        click(child("importUndoButton"))
        root.setUndoPreview("act8", { "entries": 0, "edited": 0, "restored": 0, "groups": [], "undone": true })
        compare(child("importUndoText").text, "This import is already undone")
        verify(!child("importUndoConfirm").enabled)
        click(child("importUndoCancel"))
        click(child("importUndoButton"))
        root.setUndoPreview("act8", { "entries": 1, "edited": 0, "restored": 0, "groups": [], "undone": false })
        click(child("importUndoConfirm"))
        verify(root.activityFailed("act8", "Could not undo the import"))
        verify(!view.undoPending)
        verify(child("importDoneButton").enabled)
        click(child("importDoneButton"))
        verify(!root.activityFailed("act8", "Late failure"), "a failure after Done is left to the window banner")
        compare(view.stage, "home")
        compare(view.issueTitle, "")
    }

    function test_export_screen_explains_what_it_exports_once() {
        root.showImportExport()
        settle()
        const view = child("importExport")
        click(child("exportTesseraButton"))
        compare(view.stage, "exportCredentials")
        const titles = descendants(root.contentItem).filter(item => item.text === "Export")
        compare(titles.length, 1, "the heading is not repeated")
        verify(child("exportPasswordHint").visible)
        compare(child("exportPasswordLabel").text, "Master password")
        verify(child("exportPasswordLabel").visible, "the password field is named above it")
        settle()
        const place = child("exportChooseButton").mapToItem(view, 0, 0).y
        view.password = "master"
        settle()
        compare(child("exportPasswordHint").text, "")
        compare(child("exportChooseButton").mapToItem(view, 0, 0).y, place, "the button stays where the person aims while the password is typed")
        compare(child("exportChooseButton").variant, "primary")
    }

    function test_a_late_answer_for_another_row_is_not_shown() {
        const view = child("importExport")
        view.openRow({ "key": "first", "title": "First" })
        view.openRow({ "key": "second", "title": "Second" })
        view.setRowDetails({ "key": "first", "details": { "title": "First" } })
        compare(view.rowDetails, {})
        view.setRowDetails({ "key": "second", "details": { "title": "Second" } })
        compare(view.rowDetails.title, "Second")
    }

    function test_a_full_disk_is_not_blamed_on_the_file_or_its_password() {
        root.showImportExport()
        const view = child("importExport")
        view.source = "keepass"
        view.filePath = "/tmp/vault.kdbx"
        view.stage = "placement"
        view.requestImport()
        view.openFailed("There is no space left on the disk.", "storage", view.importCurrent)
        compare(view.stage, "placement", "the person can try again from the same step")
        settle()
        verify(child("importPlaceError").visible)
        compare(child("importPlaceError").text, "There is no space left on the disk.")
        view.reset()
    }

    function test_every_step_before_the_import_says_what_from_where_and_what_happens_to_twins() {
        root.showImportExport()
        const view = child("importExport")
        view.source = "bitwarden"
        view.fileName = "file.json"
        view.filePath = "/tmp/file.json"
        const row = (key, kind) => ({ "key": key, "kind": "login", "title": key, "status": { "kind": kind } })
        view.setPreview({ "total": 5, "logins": 4, "cards": 1, "skipped": [{ "title": "Big", "reason": "too-large" }], "rows": [row("a", "new"), row("b", "copy"), row("c", "conflict"), row("d", "copy"), Object.assign(row("e", "new"), { "in_recycle_bin": true })] })
        const fates = "Differ from an entry you have, both are kept: 1\nAlready in Tessera, not imported again: 2\nIn the recycle bin of the file, not imported: 1\nCannot be imported: 1"
        for (const [stage, prefix] of [["preview", "importPreview"], ["placement", "importPlace"]]) {
            view.stage = stage
            settle()
            verify(child(prefix + "Origin").visible, stage)
            compare(child(prefix + "Origin").text, "Bitwarden · file.json")
            compare(child(prefix + "Counts").text, "4 logins · 1 card")
            compare(child(prefix + "Fates").text, fates)
        }
        view.setPreview({ "total": 1, "logins": 1, "warnings": [{ "kind": "lost-attachments", "title": "a" }, { "kind": "lost-icons", "title": "a" }], "rows": [row("a", "new")] })
        const kept = "Have attached files that are not imported, keep the old file: 1"
        compare(child("importPreviewFates").text, kept)
        view.stage = "placement"
        settle()
        const button = child("importConfirmButton")
        const last = child("importPlaceNone")
        verify(button.mapToItem(view, 0, 0).y - last.mapToItem(view, 0, last.height).y >= 12, "the button stands apart from the choices")
        view.reset()
    }
}
