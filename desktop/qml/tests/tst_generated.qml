import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayGenerated"

    function test_strong_passwords_are_typed_kept_and_saved_as_logins() {
        const view = child("generatedPasswords")
        root.setTargetContext("Create account — Shop — Mozilla Firefox", "firefox", "firefox")
        root.openOverlay("")
        keyClick(Qt.Key_P, Qt.ControlModifier)
        compare(root.view, "generated")
        verify(view.visible)
        compare(generatedRequests, ["fresh", "list"])
        root.setFreshPassword("abcdef-ghijkl-mnopq1")
        const created = Date.now()
        root.setGeneratedPasswords([
            { "id": "kept-1", "password": "kept-secret-1", "place": "Bank", "created": created - 3 * 3600000, "username": "me@bank" },
            { "id": "kept-2", "password": "kept-secret-2", "place": "", "created": created - 30000 }
        ])
        settle()
        compare(child("freshPasswordText").text, "abcdef-ghijkl-mnopq1")
        compare(child("keptList").count, 2)
        const kept = child("keptList").itemAtIndex(0)
        const labels = descendants(kept).map(current => current.text).filter(text => text)
        verify(labels.some(label => label.includes("Bank") && label.includes("me@bank")), JSON.stringify(labels))

        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_R, Qt.ControlModifier)
        keyClick(Qt.Key_Down)
        keyClick(Qt.Key_2, Qt.ControlModifier | Qt.AltModifier)
        compare(generatedUses, [
            ["", "abcdef-ghijkl-mnopq1", "Create account — Shop — Mozilla Firefox", "type"],
            ["kept-1", "kept-secret-1", "Bank", "copy"]
        ])
        compare(generatedRequests, ["fresh", "list", "fresh"])

        keyClick(Qt.Key_Down)
        keyClick(Qt.Key_Delete)
        compare(generatedForgets, [])
        keyClick(Qt.Key_Delete)
        compare(generatedForgets, ["kept-2"])

        keyClick(Qt.Key_Up)
        keyClick(Qt.Key_Up)
        keyClick(Qt.Key_S, Qt.ControlModifier)
        compare(root.view, "editor")
        const form = child("entryForm")
        compare(form.title, "Create account")
        compare(child("entryPasswordField").text, "abcdef-ghijkl-mnopq1")
        root.discardEditor()

        root.openOverlay("")
        keyClick(Qt.Key_P, Qt.ControlModifier)
        keyClick(Qt.Key_Escape)
        compare(root.view, "list")
        root.clearSecrets()
        compare(view.fresh, "")
        compare(view.keptCount, 0)
    }
}
