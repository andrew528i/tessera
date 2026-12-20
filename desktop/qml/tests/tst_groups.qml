import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayGroups"

    function groupChip(strip, name) {
        for (let index = 0; index < strip.count; ++index) {
            const chip = strip.itemAtIndex(index)
            if (chip && chip.name === name) {
                return chip
            }
        }
        return null
    }

    function test_many_groups_scroll_and_a_new_group_is_typed_in_place() {
        const names = []
        for (let index = 0; index < 14; ++index) {
            names.push("Group " + String(index).padStart(2, "0"))
        }
        root.setEntries(entries, names)
        open("")
        const strip = child("groupList")
        const fadeStart = child("groupFadeStart")
        const fadeEnd = child("groupFadeEnd")
        verify(strip.contentWidth > strip.width, strip.contentWidth + " > " + strip.width)
        verify(strip.interactive)
        verify(!fadeStart.visible)
        verify(fadeEnd.visible)
        root.selectGroup("Group 13")
        tryVerify(() => strip.contentX > 0, 5000, "the strip scrolls to the selected group")
        tryVerify(() => fadeStart.visible, 5000, "the start fades once scrolled")
        const last = groupChip(strip, "Group 13")
        verify(last !== null, "Group 13")
        verify(last.x + last.width <= strip.contentX + strip.width, (last.x + last.width) + " <= " + (strip.contentX + strip.width))
        root.selectGroup("")

        click(child("addEntryButton"))
        const picker = child("entryGroupField")
        picker.startNew()
        const field = child("newGroupField")
        tryVerify(() => field.visible, 5000, "the new group field shows")
        field.text = "Servers/Home"
        field.forceActiveFocus()
        keyClick(Qt.Key_Return)
        verify(picker.creating, "a name with / stays in the field instead of failing on save")
        verify(!child("addNewGroupButton").enabled)
        field.text = " Servers "
        keyClick(Qt.Key_Return)
        compare(picker.editText, "Servers")
        verify(!picker.creating)
        const chips = picker.chips
        compare(chips[chips.length - 1], { "name": "Servers", "label": "Servers · new" })
        keyClick(Qt.Key_Right)
        tryVerify(() => picker.creating, 5000, "Right past the last group starts a new one")
        field.text = "ignored"
        keyClick(Qt.Key_Escape)
        compare(picker.editText, "Servers")
        picker.forceActiveFocus()
        keyClick(Qt.Key_H)
        tryVerify(() => picker.creating, 5000, "typing on the picker starts a new group")
        compare(field.text, "h", "typing on the picker starts a new group with that letter")
        for (const key of [Qt.Key_O, Qt.Key_M, Qt.Key_E]) {
            keyClick(key)
        }
        keyClick(Qt.Key_Tab)
        tryCompare(picker, "editText", "home", 5000, "Tab keeps what was typed")
        picker.forceActiveFocus()
        keyClick(Qt.Key_Left)
        compare(picker.editText, names[names.length - 1])
        root.discardEditor()
    }

    function test_new_group_creation_and_live_validation() {
        root.showGroupManager()
        settle()
        click(child("newGroupButton"))
        const field = child("newGroupName")
        const save = child("saveNewGroupButton")
        field.text = "Personal"
        verify(!save.enabled)
        field.text = "Empty/Nested"
        verify(!save.enabled)
        field.text = "Family"
        verify(save.enabled)
        click(save)
        compare(createdGroups, ["Family"])
    }

    function test_group_manager_rename_delete_and_back() {
        root.showGroupManager()
        settle()
        compare(root.view, "groups")
        const manager = child("groupManager")
        compare(manager.groupCount, 2)

        const groupList = child("groupManagerList")
        let delegate = groupList.itemAtIndex(0)
        click(findChild(delegate, "groupRenameButton"))
        const rename = findChild(delegate, "groupRenameField")
        rename.text = "Archive"
        click(findChild(delegate, "saveGroupRenameButton"))
        compare(renamedGroups, [["Personal", "Archive"]])

        root.setEntries(entries, ["Personal", "Work"])
        settle()
        delegate = groupList.itemAtIndex(0)
        click(findChild(delegate, "groupDeleteButton"))
        compare(child("groupDeleteTitle").text, "Delete the group “Personal”?")
        click(child("groupDeleteConfirm"))
        compare(deletedGroups, [["Personal", "{\"kind\":\"group\"}"]])
        click(child("groupManagerBack"))
        compare(root.view, "list")
    }

    function test_group_deletion_moves_entries_where_chosen() {
        root.showGroupManager()
        settle()
        const groupList = child("groupManagerList")
        let delegate = groupList.itemAtIndex(0)
        click(findChild(delegate, "groupDeleteButton"))
        compare(child("groupDeleteTitle").text, "Delete the group “Personal”?")
        click(child("groupDeleteTarget:Work"))
        click(child("groupDeleteConfirm"))
        compare(deletedGroups, [["Personal", "{\"kind\":\"group\",\"name\":\"Work\"}"]])
        root.setEntries(entries, ["Personal", "Work"])
        settle()
        delegate = groupList.itemAtIndex(0)
        click(findChild(delegate, "groupDeleteButton"))
        click(child("groupDeleteTrash"))
        click(child("groupDeleteConfirm"))
        compare(deletedGroups[1], ["Personal", "{\"kind\":\"trash\"}"])
        root.setEntries(entries, ["Personal", "Work"])
        settle()
        delegate = groupList.itemAtIndex(0)
        click(findChild(delegate, "groupDeleteButton"))
        click(child("groupDeleteCancel"))
        compare(deletedGroups.length, 2)
    }

    function test_groups_are_managed_from_the_keyboard() {
        root.showGroupManager()
        settle()
        const manager = child("groupManager")
        keyClick(Qt.Key_N, Qt.ControlModifier)
        tryVerify(() => child("newGroupName").activeFocus, 5000, "the new group name has the focus")
        keyClick(Qt.Key_Escape)
        verify(!manager.creatingNew)
        compare(root.view, "groups")
        keyClick(Qt.Key_Return)
        compare(manager.editingPath, "Personal")
        settle()
        const fields = descendants(root.contentItem).filter(current => current.objectName === "groupRenameField" && current.visible)
        compare(fields.length, 1)
        tryVerify(() => fields[0].activeFocus, 5000, "the rename field has the focus")
        root.mutationFinished("Group renamed")
        compare(root.view, "groups", "the manager stays open for the next change")
        compare(root.status, "Group renamed")
    }

    function test_deleting_twice_confirms_in_groups_and_enter_confirms_kept_passwords() {
        root.showGroupManager()
        settle()
        keyClick(Qt.Key_Delete)
        click(child("groupDeleteConfirm"))
        compare(deletedGroups, [["Personal", "{\"kind\":\"group\"}"]])
        root.view = "list"
        root.showGenerated()
        root.setGeneratedPasswords([{ "id": "kept-1", "password": "kept-secret", "place": "Bank — Mozilla Firefox", "created": Date.now() }])
        const generated = child("generatedPasswords")
        generated.currentIndex = 1
        keyClick(Qt.Key_Delete)
        keyClick(Qt.Key_Escape)
        compare(generated.deleteId, "")
        compare(root.view, "generated")
        keyClick(Qt.Key_Delete)
        keyClick(Qt.Key_Return)
        compare(generatedForgets, ["kept-1"])
    }
}
