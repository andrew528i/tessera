import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayImportExport"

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
        compare(view.stage, "credentials")
        compare(view.groupName, "KeePassXC")
        view.password = "secret"
        click(child("importPreviewButton"))
        compare(importPreviewRequests, [["/tmp/export.xml", "secret", ""]])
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
            "warnings": [{ "kind": "lost-tags", "title": "Mail" }]
        })
        compare(view.stage, "preview")
        verify(child("importPreviewCounts").text.includes("3 entries"))
        verify(child("importPreviewCounts").text.includes("1 passkeys"))
        click(child("importNextButton"))
        compare(view.stage, "placement")
        click(child("importConfirmButton"))
        compare(importRequests, [["/tmp/export.xml", "secret", "", "group", "KeePassXC"]])
        root.importFinished({ "activity": "a1", "added": 3, "duplicates": 1, "renamed": 0, "skipped": [] })
        compare(view.stage, "summary")
        verify(child("importSummaryText").text.includes("3 entries added"))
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
        compare(importRequests, [["/tmp/backup.tessera", "master", "", "none", "KeePassXC"]])
        root.importFinished({ "activity": "a2", "added": 1, "duplicates": 0, "renamed": 0, "skipped": [] })
        click(child("importDoneButton"))
        compare(view.stage, "home")

        root.showImportExport()
        click(child("importButton"))
        click(child("importSourceKeepass"))
        view.pickFile("/tmp/base.kdbx")
        view.pickKeyFile("/tmp/base.key")
        view.password = ""
        click(child("importPreviewButton"))
        compare(importPreviewRequests[1], ["/tmp/base.kdbx", "", "/tmp/base.key"])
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

    function test_opening_a_tessera_file_goes_to_its_password_step() {
        root.openImport("/tmp/opened.tessera")
        compare(root.view, "importExport")
        const view = child("importExport")
        compare(view.stage, "credentials")
        compare(view.source, "tessera")
        compare(view.filePath, "/tmp/opened.tessera")
        compare(view.fileName, "opened.tessera")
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
}
