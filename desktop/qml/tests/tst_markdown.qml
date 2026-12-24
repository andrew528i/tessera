import QtQuick
import QtTest

OverlayTestCase {
    name: "OverlayMarkdown"

    property var noteHits: []

    function render(text, link, code) {
        const links = []
        const blocks = text.split("\n").filter(line => line.trim().length > 0).map(line => {
            const found = /^(.*)\[(.+)\]\((.+)\)(.*)$/.exec(line)
            if (found) {
                links.push({ "target": found[3], "shown": found[3], "open": /^https?:\/\//.test(found[3]) })
                return { "kind": "paragraph", "html": found[1] + "<a href=\"" + (links.length - 1) + "\">" + found[2] + "</a>" + found[4], "text": line }
            }
            return line.startsWith("# ") ? { "kind": "heading", "level": 1, "html": line.slice(2), "text": line.slice(2) } : { "kind": "paragraph", "html": line, "text": line }
        })
        return { "blocks": blocks, "links": links, "plain": text.replace(/[#*]/g, "").trim(), "tooLarge": false }
    }

    function looks(text) {
        return /^(# |- )|\*\*/m.test(text)
    }

    function prepare() {
        root.renderMarkdown = render
        root.looksMarkdown = looks
    }

    function toggleOption() {
        settle()
        child("entryFormFlick").reveal(child("optionMarkdown"))
        click(child("optionMarkdown"))
    }

    function noteEntry() {
        return { "title": "Trip", "url": "", "username": "", "group": "", "path": "/Trip", "kind": "note", "hasPassword": false, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "note" }
    }

    function editNote(notes, options) {
        prepare()
        root.setEntries(entries.concat([noteEntry()]), ["Personal", "Work"])
        root.startEdit(noteEntry())
        root.setEditorValues("/Trip", { "notes": notes, "totp": "" }, "snapshot /Trip", [], options)
        settle()
        return child("entryForm")
    }

    function test_a_box_ticked_in_the_quick_window_is_saved_and_the_note_stays_open() {
        prepare()
        root.renderMarkdown = (text, link, code) => ({ "blocks": [{ "kind": "list", "items": [{ "html": "Tickets", "text": "Tickets", "checked": false, "level": 0, "marker": "", "line": 1 }] }], "links": [], "plain": text, "tooLarge": false })
        root.setEntries(entries.concat([noteEntry()]), ["Personal", "Work"])
        open("Trip")
        root.showDetails()
        root.setDetails("/Trip", [withChanges(field("notes", "Notes", "# Rome\n- [ ] Tickets", false, true), { "markdown": true, "revision": "rev-7" })], [], "", 0)
        settle()
        const marks = []
        root.taskMarkRequested.connect((...values) => marks.push(values))
        const note = child("detailsMarkdownNote")
        tryVerify(() => findChild(note, "markdownUnchecked") !== null, 3000)
        mouseClick(findChild(findChild(note, "markdownUnchecked"), "markdownTaskBox"))
        compare(marks, [["/Trip", "rev-7", 1, true, "Tickets"]])
        const before = detailRequests.length
        root.mutationFinished("Marked “Tickets” as done")
        compare(root.view, "details", "the quick window stays on the note")
        compare(detailRequests.length, before + 1, "and shows it again with the saved box")
        compare(detailRequests[detailRequests.length - 1], ["/Trip", false, false], "the whole note, not only the code")
        root.setDetails("/Trip", [withChanges(field("notes", "Notes", "# Rome\n- [ ] Tickets", false, true), { "markdown": true, "revision": "rev-8" })], [], "", 0)
        settle()
        const row = findChild(note, "markdownUnchecked")
        verify(row.activeFocusOnTab, "a box is reached with Tab")
        row.forceActiveFocus()
        keyClick(Qt.Key_Space)
        compare(marks[marks.length - 1], ["/Trip", "rev-8", 1, true, "Tickets"], "Space ticks the focused box")
        keyClick(Qt.Key_Space)
        compare(marks.length, 2, "a second press while it saves sends nothing")
        root.mutationFinished("Saved")
        root.mutationFinished("Saved")
        compare(root.view, "list", "other changes still return to the list")
    }

    function test_a_note_takes_websites_only_when_asked() {
        prepare()
        root.startAdd()
        click(item("entryKindButton:note"))
        child("entryTitleField").text = "Recovery"
        child("entryNotesField").text = "Codes in the safe"
        const add = child("entryNoteAddWebsite")
        verify(add.visible, "a quiet Add website row")
        verify(child("entryWebsitesCard") === null || !child("entryWebsitesCard").visible, "no space taken until used")
        click(add)
        tryVerify(() => child("entryWebsitesCard") !== null && child("entryWebsitesCard").visible)
        verify(!add.visible)
        child("entryUrlField").text = "github.com"
        child("entryAddWebsite").clicked()
        tryVerify(() => child("entryUrlField1") !== null, 2000, "several websites, like a login")
        child("entryUrlField1").text = "https://github.com/settings"
        click(child("saveEntryButton"))
        compare(savedEntries[savedEntries.length - 1].values.urls, "github.com\nhttps://github.com/settings")
    }

    function test_enter_continues_a_markdown_list_and_ends_it_on_an_empty_item() {
        prepare()
        root.startAdd()
        click(item("entryKindButton:note"))
        const notes = child("entryNotesField")
        const type = text => {
            notes.text = text
            notes.cursorPosition = text.length
            notes.forceActiveFocus()
            keyClick(Qt.Key_Return)
            return notes.text
        }
        compare(type("- milk"), "- milk\n- ")
        compare(type("- milk\n- "), "- milk\n", "Enter on an empty item ends the list")
        compare(type("1. first"), "1. first\n2. ")
        compare(type("- [x] passport"), "- [x] passport\n- [ ] ", "a checklist goes on with an empty box")
        compare(type("  * nested"), "  * nested\n  * ")
        compare(type("plain line"), "plain line\n", "other text gets a plain new line")
    }

    function test_a_new_note_in_markdown_is_detected_and_the_choice_is_saved_only_when_made() {
        prepare()
        root.startAdd()
        click(item("entryKindButton:note"))
        const form = child("entryForm")
        child("entryTitleField").text = "Trip"
        const option = child("optionMarkdown")
        verify(!form.markdownOn)
        verify(!child("optionMarkdownDetected").visible)
        child("entryNotesField").text = "# Rome\n- Colosseum"
        verify(form.markdownOn, "Markdown is turned on as soon as the text looks like it")
        verify(child("optionMarkdownDetected").visible, "the switch says it was detected")
        compare(option.Accessible.checked, true)
        click(child("saveEntryButton"))
        verify(!("markdown" in savedEntries[0]), "a detected note leaves the choice to the core")

        root.discardEditor()
        root.startAdd()
        click(item("entryKindButton:note"))
        child("entryTitleField").text = "Plain"
        child("entryNotesField").text = "# not a heading for me"
        toggleOption()
        verify(!form.markdownOn)
        verify(!child("optionMarkdownDetected").visible, "a choice made by the user is not called detected")
        click(child("saveEntryButton"))
        compare(savedEntries[1].markdown, "off", "plain text chosen directly is saved")
    }

    function test_an_existing_note_keeps_the_users_choice_and_the_legacy_state() {
        let form = editNote("# Rome", { "markdown": "off", "formatted": false })
        verify(!form.markdownOn, "the stored choice is shown")
        child("entryNotesField").text = "# Rome\n- more Markdown"
        verify(!form.markdownOn, "later Markdown never beats the user's choice")
        verify(!child("optionMarkdownDetected").visible)
        click(child("saveEntryButton"))
        verify(!("markdown" in savedEntries[0]), "nothing changes the stored choice")
        root.discardEditor()

        form = editNote("# Legacy", { "markdown": "", "formatted": false })
        verify(!form.markdownOn, "an older note stays plain until it is edited")
        child("entryTitleField").text = "Trip renamed"
        click(child("saveEntryButton"))
        verify(!("markdown" in savedEntries[1]), "renaming sends no formatting choice")
        verify(!("notes" in savedEntries[1].values), "and no note text, so the core does not detect Markdown again and the older note stays as it was")
        root.discardEditor()

        form = editNote("# Legacy", { "markdown": "", "formatted": false })
        toggleOption()
        verify(form.markdownOn)
        verify(form.changed(), "switching the option is an edit")
        click(child("saveEntryButton"))
        compare(savedEntries[2].markdown, "on")
        root.discardEditor()

        form = editNote("# Shown", { "markdown": "auto", "formatted": true })
        verify(form.markdownOn)
        verify(child("optionMarkdownDetected").visible, "the core's detection is shown as detected")
        toggleOption()
        toggleOption()
        verify(form.markdownOn)
        verify(!form.changed(), "switching back to the detected state is no edit")
    }

    function test_the_preview_shows_formatted_or_plain_text_and_links_ask_first() {
        const form = editNote("", { "markdown": "", "formatted": false })
        const button = child("markdownPreviewButton")
        child("entryFormFlick").reveal(button)
        click(button)
        verify(child("markdownPreviewEmpty").visible)
        child("entryNotesField").text = "# Plan\nBook [the tour](https://tours.example.com)"
        tryVerify(() => child("markdownPreviewFormatted").visible, 3000, "the preview formats Markdown")
        verify(!child("markdownPreviewPlain").visible)
        const preview = child("markdownPreviewFormatted")
        const paragraph = findChild(preview, "markdownParagraph")
        paragraph.linkActivated("0")
        const dialog = findChild(root, "previewLinkDialog")
        tryVerify(() => dialog.opened, 3000, "a link in the preview asks first")
        findChild(dialog, "markdownLinkOpen").clicked()
        compare(openedUrls, ["https://tours.example.com"])
        toggleOption()
        verify(child("markdownPreviewPlain").visible, "plain text is previewed as it is")
        compare(child("markdownPreviewPlain").text, "# Plan\nBook [the tour](https://tours.example.com)")
        verify(form.changed())
    }

    function test_a_formatted_note_in_the_quick_window_copies_and_hands_links_over() {
        prepare()
        root.setEntries(entries.concat([noteEntry()]), ["Personal", "Work"])
        open("Trip")
        root.showDetails()
        const source = "# Rome\n[Mail me](mailto:me@example.com)"
        root.setDetails("/Trip", [withChanges(field("notes", "Notes", source, false, true), { "markdown": true })], [], "", 0)
        settle()
        verify(child("detailsMarkdownNote").visible)
        compare(findItem("detailsValue:notes"), null, "the raw row is not shown twice")
        click(item("detailsMarkdownCopyIcon"))
        compare(copiedValues[copiedValues.length - 1], ["Rome\n[Mail me](mailto:me@example.com)", "Notes copied"])
        child("entryDetails").copyPrimary()
        compare(copiedValues[copiedValues.length - 1], ["Rome\n[Mail me](mailto:me@example.com)", "Notes copied"], "the copy key copies the text like the copy icon")
        findChild(child("detailsMarkdownNote"), "markdownParagraph").linkActivated("0")
        const dialog = findChild(root, "detailsLinkDialog")
        tryVerify(() => dialog.opened, 3000)
        compare(dialog.title, "Link")
        findChild(dialog, "markdownLinkCopy").clicked()
        compare(copiedValues[copiedValues.length - 1], ["mailto:me@example.com", "Link copied"])
        compare(openedUrls, [])
    }

    function test_the_real_renderer_output_is_drawn_and_its_links_ask_first() {
        const request = new XMLHttpRequest()
        request.open("GET", Qt.resolvedUrl("fixtures/markdown-rendered.json"), false)
        request.send()
        const fixture = JSON.parse(request.responseText)
        root.renderMarkdown = (text, link, code) => fixture.document
        root.setEntries(entries.concat([noteEntry()]), ["Personal", "Work"])
        open("Trip")
        root.showDetails()
        root.setDetails("/Trip", [withChanges(field("notes", "Notes", fixture.source, false, true), { "markdown": true })], [], "", 0)
        settle()
        const note = child("detailsMarkdownNote")
        verify(note.visible)
        tryVerify(() => findChild(note, "markdownTable") !== null, 3000, "every block is drawn")
        const heading = findChild(note, "markdownHeading")
        compare(heading.Accessible.name, "Rome, May")
        const paragraph = findChild(note, "markdownParagraph")
        verify(paragraph.text.indexOf("&lt;script&gt;") >= 0 || paragraph.getText(0, paragraph.length).indexOf("<script>") >= 0, "a script tag is shown as text")
        compare(paragraph.Accessible.name, "Book the Colosseum tour <script>alert(1)</script>")
        verify(findChild(note, "markdownChecked") !== null && findChild(note, "markdownUnchecked") !== null)
        verify(findChild(note, "markdownCode") !== null)
        const links = descendants(note).filter(item => item.objectName === "markdownParagraph" && item.Accessible.name.indexOf("Rome tours") >= 0)
        compare(links.length, 1)
        links[0].linkActivated("0")
        const dialog = findChild(root, "detailsLinkDialog")
        tryVerify(() => dialog.opened, 3000)
        compare(findChild(dialog, "markdownLinkTarget").text, "https://tours.example.com/rome")
        findChild(dialog, "markdownLinkOpen").clicked()
        compare(openedUrls, ["https://tours.example.com/rome"])
        links[0].linkActivated("1")
        tryVerify(() => dialog.opened, 3000)
        compare(dialog.title, "Link", "a mail link can only be copied")
        findChild(dialog, "markdownLinkCancel").clicked()
    }

    function test_every_block_of_the_real_renderer_gets_its_own_look() {
        const request = new XMLHttpRequest()
        request.open("GET", Qt.resolvedUrl("fixtures/markdown-rendered.json"), false)
        request.send()
        const fixture = JSON.parse(request.responseText)
        root.renderMarkdown = (text, link, code) => fixture.document
        root.setEntries(entries.concat([noteEntry()]), ["Personal", "Work"])
        open("Trip")
        root.showDetails()
        root.setDetails("/Trip", [withChanges(field("notes", "Notes", fixture.source, false, true), { "markdown": true })], [], "", 0)
        settle()
        const note = child("detailsMarkdownNote")
        tryVerify(() => findChild(note, "markdownTable") !== null, 3000)
        verify(findChild(note, "markdownQuote").height > 0, "a quote is drawn as a block")
        verify(findChild(note, "markdownRule") !== null)
        compare(descendants(note).filter(item => item.text === "\u25e6").length, 1, "a nested item gets its own bullet")
        const done = findChild(findChild(note, "markdownChecked"), "markdownItemText")
        const todo = findChild(findChild(note, "markdownUnchecked"), "markdownItemText")
        verify(!Qt.colorEqual(done.color, todo.color), "a done task is muted")
        const code = findChild(note, "markdownCodeScroll")
        verify(code.interactive && code.contentWidth > code.width, "a long code line scrolls sideways instead of wrapping")
        const heading = findChild(note, "markdownHeading")
        verify(heading.font.pixelSize > findChild(note, "markdownParagraph").font.pixelSize, "a heading is larger than the text")
    }

    function test_the_note_editor_is_highlighted_only_while_markdown_is_on() {
        const calls = []
        root.highlightMarkdown = (document, colors) => calls.push([document, colors])
        editNote("# Rome\n- [ ] Tickets", { "markdown": "auto", "formatted": true })
        const area = child("entryNotesField")
        verify(calls.length > 0, "a Markdown note is highlighted while it is edited")
        compare(calls[calls.length - 1][0], area.textDocument, "the note field's own document is highlighted, its text is untouched")
        const colors = JSON.parse(calls[calls.length - 1][1])
        for (const name of ["marker", "link", "muted", "rule", "code"]) {
            verify(/^#[0-9a-f]{6}$/.test(colors[name]), name + " comes from the palette")
        }
        compare(area.text, "# Rome\n- [ ] Tickets")
        toggleOption()
        compare(calls[calls.length - 1][1], "", "plain text turns the highlighting off")
        toggleOption()
        verify(calls[calls.length - 1][1].length > 0, "and back on")
        root.discardEditor()
        root.startAdd()
        click(item("entryKindButton:login"))
        child("entryNotesField").text = "# not formatted in a login"
        compare(calls[calls.length - 1][1], "", "notes of other entries are never highlighted")
    }

    function test_the_quick_list_does_not_say_nothing_matches_while_notes_are_searched() {
        let busy = true
        root.searchBusy = () => busy
        root.searchEntries = (candidates, query) => []
        open("colosseum")
        verify(!child("quickEmptyVerdict").visible, "no verdict while the notes are searched")
        verify(child("quickEmptyState").visible, "the list area keeps its place meanwhile")
        busy = false
        root.searchFinished()
        settle()
        verify(child("quickEmptyVerdict").visible, "the verdict comes with the answer")
    }

    function test_note_text_matches_refresh_the_quick_list() {
        root.searchEntries = (candidates, query) => candidates.map((candidate, index) => index)
            .filter(index => candidates[index].title.toLowerCase().includes(query.toLowerCase()) || noteHits.indexOf(candidates[index].path) >= 0)
        open("colosseum")
        compare(entryPaths(), [])
        noteHits = ["/Personal/Mail"]
        root.searchFinished()
        settle()
        compare(entryPaths(), ["/Personal/Mail"], "a match in a note shows without typing again")
        noteHits = []
    }
}
