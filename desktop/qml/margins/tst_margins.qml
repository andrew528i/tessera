import QtQuick
import QtQuick.Controls.Basic
import QtTest
import Qt.labs.folderlistmodel
import "../tests"
import "Margins.js" as Margins
import "../Theme.js" as ThemeJs

OverlayTestCase {
    id: tc
    name: "Margins"

    readonly property int windowMargin: 40
    readonly property int pageMargin: 16
    readonly property int cardGap: 12
    property var main: null
    property var fake: null
    property var problems: []
    property var seen: ({})
    property int states: 0
    property string themeName: "light"
    property real createHeight: 0
    readonly property string gh: "/Work/GitHub"
    readonly property string link: "tessera://pair?v=1&k=" + "Ab3dEf6hIj9kLm2nOp5qRs8t".repeat(9)
    readonly property string host: "Galaxy S24 Ultra von Alexandra-Marie im Arbeitszimmer"
    readonly property string lot: "Die sehr lange Beschreibung eines Eintrags für das Verwaltungsportal der Stadtwerke"

    FolderListModel { id: sources; folder: Qt.resolvedUrl(".."); nameFilters: ["*.qml"]; showDirs: false }

    function report(state, text) {
        problems.push(state + ": " + text)
    }
    function near(first, second) {
        return Math.abs(first - second) <= Margins.TOLERANCE
    }
    function sides(found) {
        return ["left", "top", "right", "bottom"].map(side => side + " " + Math.round(found[side].value) + " (" + Margins.label(found[side].item) + ")").join(", ")
    }
    function scrolls(flick) {
        return flick.interactive && flick.contentHeight > flick.height + 0.5
    }

    function checkFitted(state, name, item, frame, origin, paper, margin, skip) {
        const found = Margins.distances(item, frame, origin, paper, skip)
        if (found.left === undefined) {
            report(state, name + " shows nothing")
        } else if (["left", "top", "right", "bottom"].some(side => !near(found[side].value, margin))) {
            report(state, name + " is not " + margin + " px on all sides: " + sides(found))
        }
    }
    function checkPage(state, name, item, frame, origin, paper, margin, skip) {
        const found = Margins.distances(item, frame, origin, paper, skip)
        if (found.left === undefined) {
            return
        }
        let moved = false
        Margins.flickables(item, flick => { moved = moved || (flick.contentY > 0 && flick.width > frame.width * 0.7) }, skip)
        if (!near(found.left.value, margin) || (moved ? found.top.value < margin - Margins.TOLERANCE : !near(found.top.value, margin)) || found.right.value < margin - Margins.TOLERANCE || found.bottom.value < margin - Margins.TOLERANCE) {
            report(state, name + " does not keep " + margin + " px: " + sides(found))
        }
        Margins.flickables(item, flick => {
            const below = frame.y + frame.height - flick.mapToItem(origin, 0, flick.height).y
            if (scrolls(flick) && flick.width > frame.width * 0.7 && Math.abs(below - margin) > Margins.TOLERANCE) {
                report(state, name + " scrolls but ends " + Math.round(below) + " px above the edge: " + Margins.label(flick))
            } else if (scrolls(flick) && flick.width > frame.width * 0.7 && flick.contentY + flick.height >= flick.contentHeight - 1 && !near(found.bottom.value, margin)) {
                report(state, name + " leaves " + Math.round(found.bottom.value) + " px under its last line: " + Margins.label(found.bottom.item))
            }
        }, skip)
    }
    function checkCards(state, page) {
        Margins.cards(page, (first, second, gap) => {
            if (!near(gap, cardGap)) {
                report(state, "two cards stand " + Math.round(gap) + " px apart instead of " + cardGap + ": " + Margins.label(first) + ", " + Margins.label(second))
            }
        }, skipped)
    }
    function checkSidebar(state) {
        const bar = f("sidebar")
        const found = Margins.distances(bar, { "x": 0, "y": 0, "width": bar.width, "height": bar.height }, bar, bar.color)
        if (Math.abs(found.left.value - bar.margin) > Margins.TOLERANCE && found.left.value < bar.margin || found.right.value < bar.margin - Margins.TOLERANCE || found.top.value < bar.margin - Margins.TOLERANCE || found.bottom.value < bar.margin - Margins.TOLERANCE) {
            report(state, "the sidebar does not keep " + bar.margin + " px: " + sides(found))
        }
        const icons = ["passwords", "devices", "trash", "settings"].map(name => Margins.icon(f("section:" + name)).mapToItem(bar, 0, 0).x)
        if (icons.some(x => !near(x, icons[0]))) {
            report(state, "the icons of the sidebar do not stand in one line: " + icons)
        }
    }
    function openPopups(owner) {
        const overlay = owner.Overlay.overlay
        for (let index = 0; overlay && index < overlay.children.length; ++index) {
            if (overlay.children[index].visible) {
                return Margins.popups(owner).concat(main && main.changePasswordDialog && main.changePasswordDialog.opened ? [main.changePasswordDialog] : [])
            }
        }
        return []
    }
    function checkQuick(state, panel) {
        const found = Margins.distances(child("mainColumn"), { "x": 0, "y": 0, "width": panel.width, "height": panel.height }, panel, panel.color, skipped)
        const reach = child("entryList").visible ? 8 : pageMargin
        const keepsItsHeight = child("quickEmptyState").visible || child("activityLoading").visible || (root.view === "list" && root.loading)
        if (!near(found.left.value, reach) || !near(found.top.value, pageMargin) || found.right.value < reach - Margins.TOLERANCE
            || found.bottom.value < pageMargin - Margins.TOLERANCE || (found.bottom.value > pageMargin + 8 && !keepsItsHeight)) {
            report(state, "the quick window does not keep " + pageMargin + " px: " + sides(found))
        }
    }
    function checkPopups(state, owner, surface) {
        for (const popup of openPopups(owner)) {
            const name = Margins.typeName(popup)
            seen[name] = true
            const box = popup.background
            const at = box.mapToItem(surface, 0, 0)
            const found = Margins.distances(popup.contentItem, { "x": at.x, "y": at.y, "width": box.width, "height": box.height }, surface, box.color)
            if (found.left === undefined) {
                report(state, name + " shows nothing")
                continue
            }
            const values = ["left", "top", "right", "bottom"].map(side => found[side].value)
            let cut = false
            Margins.flickables(popup.contentItem, flick => { cut = cut || scrolls(flick) })
            if (popup.modal && !values.every(value => near(value, popup.padding))) {
                report(state, name + " is not " + popup.padding + " px on all sides: " + sides(found))
            } else if (!popup.modal && !cut && (!near(found.top.value, found.bottom.value) || values.some(value => value < 3))) {
                report(state, name + " is uneven: " + sides(found))
            }
            if (at.x < 0 || at.y < 0 || at.x + box.width > surface.width + 0.5 || at.y + box.height > surface.height + 0.5) {
                report(state, name + " runs out of the window")
            }
        }
    }
    function checkSetup(state) {
        const surface = main.contentItem
        const card = f("welcomeCard")
        const bar = f("welcomeLanguage")
        const pane = bar.parent
        const above = card.mapToItem(surface, 0, 0).y - (main.welcomeMode === "choices" || !f("welcome").split ? 0 : bar.mapToItem(surface, 0, bar.height).y)
        const below = main.height - card.mapToItem(surface, 0, card.height).y
        const typing = main.welcomeMode === "create" || main.welcomeMode === "restore" || main.welcomeMode === "join"
        if (main.roomHeight < f("welcome").wantedHeight) {
            return
        }
        if (!near(above, below) && !(typing && messages(card) > 0 && below >= 24)) {
            report(state, "the setup step has " + Math.round(above) + " px above and " + Math.round(below) + " px below")
        }
        const left = card.mapToItem(surface, 0, 0).x - pane.mapToItem(surface, 0, 0).x
        if (!near(left, pane.width - left - card.width)) {
            report(state, "the setup step is not in the middle of its pane")
        }
        Margins.flickables(f("welcome"), flick => {
            if (scrolls(flick)) {
                report(state, "the setup step scrolls: " + Margins.label(flick))
            }
        })
    }
    function messages(card) {
        return ["createPassword", "createRepeat", "createHiddenPassword", "createHiddenRepeat", "restoreFileIssue", "restorePassword", "restoreError", "joinLink", "connectionHelp"].filter(name => {
            const item = findChild(card, name)
            return item && item.visible && (item.issue === undefined || item.issue.length > 0 || item.error.length > 0)
        }).length
    }
    function skipped(item) {
        return ["sidebar", "messageBanners", "entryListFocus"].indexOf(item.objectName) >= 0 || ["TesseraScrollBar", "QQuickOverlay"].indexOf(Margins.typeName(item)) >= 0
    }
    function settled(window) {
        let before = ""
        let calm = 0
        for (let round = 0; round < 1000; ++round) {
            wait(1)
            waitForPolish(window)
            const overlay = window.contentItem.Overlay.overlay
            const now = Margins.places(window.contentItem) + (overlay ? Margins.places(overlay) : "")
            const ready = window !== main || f("windowContent").opacity === 1
            calm = ready && now === before ? calm + 1 : 0
            before = now
            if (calm === 3) {
                return
            }
        }
        throw new Error("the window does not come to rest")
    }
    function once(window, check) {
        settled(window)
        check()
        states += 1
    }
    function shot(state) {
        once(main, () => checkMain(state))
    }
    function quickShot(state) {
        once(root, () => checkOverlay(state))
    }
    function checkCard(state, owner) {
        const card = findChild(owner, "detailsCard")
        const pages = findChild(owner, "detailsCardPages")
        if (!card || !card.visible || pages.currentIndex !== 0) {
            return
        }
        const left = card.mapToItem(pages, 0, 0).x
        const right = pages.width - left - card.width
        if (!near(left, right)) {
            report(state, "the payment card does not stand in the middle: " + Math.round(left) + " px on its left, " + Math.round(right) + " on its right")
        }
    }
    function checkMain(state) {
        checkCard(state, main)
        const surface = main.contentItem
        const everything = { "x": 0, "y": 0, "width": main.width, "height": main.height }
        Margins.types(surface, seen)
        checkPopups(state, surface, surface)
        Margins.walk(surface, surface, main.color, null, (item, visible, box) => {
            if (box && (box.right > main.width + 1 || box.left < -1)) {
                report(state, "runs out of the window: " + Margins.label(item))
            }
        })
        if (f("welcome").visible) {
            checkSetup(state)
        } else if (main.locked) {
            checkFitted(state, "the locked window", f("mainUnlock"), everything, surface, main.color, windowMargin)
        } else {
            const start = f("sidebar").visible ? f("sidebar").width : 0
            checkPage(state, "the page " + main.section, surface, { "x": start, "y": 0, "width": main.width - start, "height": main.height }, surface, main.color, pageMargin, skipped)
            checkCards(state, surface)
            if (start > 0) {
                checkSidebar(state)
            }
        }
    }
    function checkOverlay(state) {
        checkCard(state, root)
        const panel = child("panel")
        Margins.types(panel, seen)
        seen["Overlay"] = true
        checkPopups(state, root.contentItem, root.contentItem)
        if (openPopups(root.contentItem).length === 0) {
            checkQuick(state, panel)
        }
    }
    function part(name, body) {
        try {
            body()
        } catch (error) {
            report(name, "could not be shown: " + error)
        }
    }
    function f(name) {
        return findChild(main, name)
    }
    function goto(mode) {
        f("welcome").goto(mode)
        settled(main)
    }
    function fill(name, text) {
        f(name).text = text
    }
    function join(change) {
        main.handleScreen("join", Object.assign({ "stage": "waiting", "link": link, "expires": 1, "host": null, "note": null, "detail": null, "complete": false, "reached": null }, change))
    }
    function press(name) {
        const shown = descendants(main.contentItem).filter(item => item.objectName === name && item.visible)
        const button = shown.length > 0 ? shown[0] : f(name)
        if (!button) {
            throw new Error("no " + name)
        }
        button.clicked()
        settled(main)
    }
    function make(info) {
        fake = Qt.createComponent(Qt.resolvedUrl("../tests/FakeBackend.qml")).createObject(null)
        fake.prefs.theme = themeName
        fake.info = Object.assign({}, fake.info, { "devices": 3 }, info)
        main = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml")).createObject(null, { "api": fake })
        main.reloadSettings()
        main.reloadStatus()
        fake.commit()
        tryVerify(() => main.visible, 3000)
        settled(main)
    }
    function rows() {
        const base = { "url": "", "username": "", "kind": "login", "hasPassword": true, "hasTotp": false, "totpPeriod": 30, "recent": 0, "tags": "" }
        const list = [["GitHub", "octocat", "Work", "totp,passkey"], ["GitLab", "developer", "Work", ""], [lot, "alexandra-marie.von-hohenstein@verwaltung.stadtwerke.example.com", "Verwaltung und Finanzen", "totp,passkey,files"], ["Mail", "person@example.com", "Personal", ""], ["Visa", "•••• 1111", "Personal", "card"], ["Notebook", "", "Travel", "note"]]
        for (let i = 0; i < 14; ++i) list.push(["Service " + i, "user" + i, i % 2 ? "Work" : "", ""])
        return list.map(r => Object.assign({}, base, { "title": r[0], "username": r[1], "group": r[2], "path": "/" + r[2] + "/" + r[0], "tags": r[3], "hasTotp": r[3].indexOf("totp") >= 0, "kind": r[3] === "card" ? "card" : r[3] === "note" ? "note" : "login", "url": r[3] === "" ? "https://example.com" : "" }))
    }
    function fld(name, label, value, secret, multi) { return { "name": name, "label": label, "value": value, "shown": value, "masked": secret ? "••••••••••" : value, "secret": !!secret, "multiline": !!multi } }
    function details() { return [fld("username", "Username", "octocat"), fld("password", "Password", "hunter2-hunter2", true), fld("website:1", "Website", "https://github.com"), fld("website:2", "Website", "https://very-long-subdomain.verwaltung.stadtwerke-hohenstein.example.com/login/portal"), fld("notes", "Notes", "line one\n" + lot + " " + lot, false, true), fld("custom.Bank phone", "Bank phone", "+49 555 123456")] }
    function showEntry(path, fields, att, totp) { main.selectSection("passwords"); main.selectEntry(path); main.setDetails(path, fields, att || [], totp || "", totp ? Date.now() / 1000 + 20 : 0) }
    function many() {
        const list = initialEntries()
        for (let i = 0; i < 9; ++i) list.push({ "title": i === 0 ? lot : "Service " + i, "url": "https://portal.example.com", "username": i === 0 ? "alexandra-marie.von-hohenstein@verwaltung.stadtwerke.example.com" : "user" + i, "group": i % 2 ? "Work" : "Personal", "path": "/x/" + i, "kind": "login", "hasPassword": true, "hasTotp": i === 0, "totpPeriod": 30, "recent": 0, "tags": i === 0 ? "totp,passkey,files,wifi" : "" })
        return list
    }
    function back() { root.view = "list"; open("") }
    function list0() { const l = child("entryList"); for (let i = 0; i < l.count; ++i) if (l.itemAtIndex(i).path === "/Work/GitHub") l.currentIndex = i }

    function setupStates() {
        goto("choices")
        shot("01choices")
        goto("create")
        shot("02create")
        createHeight = f("welcomeCard").height
        f("createSubmit").clicked()
        shot("03create-empty")
        fill("createPassword", "abcdefgh1")
        fill("createRepeat", "abc")
        shot("04create-weak-mismatch")
        fill("createPassword", "correct horse battery")
        fill("createRepeat", "correct horse battery")
        shot("05create-strong")
        if (f("welcomeCard").height !== createHeight) {
            report("05create-strong", "the setup step grew from " + createHeight + " to " + f("welcomeCard").height + " px while a password was typed")
        }
        f("createHiddenToggle").clicked()
        shot("06create-hidden")
        f("createSubmit").clicked()
        shot("07create-hidden-empty")
        fill("createHiddenPassword", "correct horse battery")
        fill("createHiddenRepeat", "x")
        f("createSubmit").clicked()
        main.wizardError = "The vault could not be created because the disk is full. Free some space and try again. (No space left on device, os error 28)"
        shot("08create-hidden-errors")
        main.wizardError = ""
        main.welcomeImport = true
        goto("create")
        shot("09create-import")
        main.welcomeImport = false
        goto("restore")
        shot("10restore")
        f("restoreSubmit").clicked()
        shot("11restore-empty")
        f("welcome").restorePath = "/home/x/Documents/Backups/Tessera backup of the family computer in the living room 2026-12-20 18-30.tessera"
        f("restoreSubmit").clicked()
        shot("12restore-long")
        fill("restorePassword", "abc")
        main.wizardError = "The password does not open this backup. Check it and try again."
        shot("13restore-error")
        main.wizardError = ""
        goto("join")
        shot("20join-start")
        join({})
        shot("21join-code")
        main.camera = Object.assign({}, main.camera, { "present": true })
        shot("22join-camera-present")
        for (const permission of ["asks", "blocked", null]) {
            goto("choices")
            main.handleScreen("listen", { "enabled": true, "managed": false, "address": "", "port": 7700, "permission": permission })
            goto("join")
            join({})
            shot("22join-network-" + permission)
            if (permission === "asks") {
                findChild(f("joinNetworkMode"), "networkStepContinue").clicked()
                join({})
                shot("22join-network-told")
            }
        }
        f("joinHelp").clicked()
        shot("23join-help")
        for (const n of ["declined", "lost"]) {
                join({ "note": n })
                shot("24join-note-" + n)
            }
        join({ "note": "failed", "detail": "The other device uses a newer Tessera. Update Tessera on this computer and scan the code again." })
        shot("24join-note-failed")
        join({ "stage": "no-network", "link": null })
        shot("25join-no-network")
        join({ "stage": "expired", "link": null })
        shot("26join-expired")
        main.handleScreen("join", { "failed": "Tessera could not open port 7700 on this computer. Another program is using it. Close that program and try again." })
        shot("27join-failed")
        f("welcomeLanguage").clicked()
        wait(100)
        shot("27language-short")
        f("welcomeLanguageMenu").close()
        wait(100)
        join({})
        f("joinUseLink").clicked()
        shot("28join-link")
        f("joinLinkSubmit").clicked()
        shot("29join-link-empty")
        f("joinLink").text = link
        f("welcomeJoin").linkError = "This link has expired or was already used. Open Devices on the other device and copy a new link."
        shot("30join-link-error")
        f("welcomeJoin").goBack()
        wait(20)
        f("joinUseCamera").clicked()
        shot("31camera-starting")
        for (const t of ["missing", "refused", "busy"]) { main.camera = { "present": true, "sources": [{ "id": "a", "name": "FaceTime HD Camera (Built-in)" }, { "id": "b", "name": "Logitech Brio 4K Stream Edition Ultra HD Webcam" }], "current": "b", "live": false, "trouble": t }; shot("32camera-" + t) }
        f("joinCamera").problem = f("welcomeJoin").visible ? qsTranslate("JoinPage", "This is the code of another new device. Scan the code of a device that already has your vault.") : ""
        shot("33camera-problem")
        f("welcomeJoin").goBack()
        wait(20)
        join({ "stage": "confirm", "host": host })
        shot("40confirm")
        join({ "stage": "copying", "host": host })
        shot("41copying")
        join({ "stage": "joined", "host": host })
        shot("42joined")
        goto("choices")
        f("welcomeLanguage").clicked()
        wait(100)
        shot("50language")
        f("welcomeLanguageMenu").close()
        fake.info = Object.assign({}, fake.info, { "vault": true, "unlocked": false, "joinedThrough": host })
        fake.commit()
        wait(300)
        shot("60locked-joined")
        main.lastError = "Wrong password"
        shot("61locked-joined-error")
    }

    function mainStates() {
        part("list", () => {
            shot("01list")
            showEntry(gh, details(), [{ "name": "recovery-codes-" + lot + ".pdf", "size": 123456 }], "123456")
            shot("02details")
            main.setDetailsError(gh, "The entry could not be read. Try again.")
            shot("03details-error")
            showEntry("/Personal/Visa", [fld("card.holder", "Card holder", "ALEXANDRA-MARIE VON HOHENSTEIN"), Object.assign(fld("card.number", "Card number", "4111111111111111", true), { "shown": "4111 1111 1111 1111", "masked": "•••• •••• •••• 1111" }), fld("card.expiry", "Expiry", "0429"), fld("card.cvv", "CVV", "123", true)])
            shot("04card")
            showEntry("/Travel/Notebook", [fld("notes", "Notes", "# Titel\n- [x] eins\n- [ ] zwei\n" + lot, false, true)])
            shot("05note")
            showEntry(gh, details())
            showEntry("/Travel/Notebook", [Object.assign(fld("notes", "Notes", "# Titel\n- [x] eins\n- [ ] zwei\n" + lot, false, true), { "markdown": true })])
            wait(200)
            shot("05note-markdown")
            showEntry(gh, details(), [], "123456")
            press("historyTab")
            shot("06history-loading")
            main.handleScreen("history", { "path": gh, "versions": [] })
            shot("07history-empty")
            main.handleScreen("history", { "path": gh, "now": [{ "name": "password", "label": "Password", "kind": "changed" }], "versions": [{ "version": { "m": 2000, "c": 1, "d": "00" }, "at": 2000000000000 - 600000, "differs": [], "changes": [{ "name": "username", "label": "Username", "kind": "changed" }], "fields": [Object.assign(fld("username", "Username", "octocat"), { "differs": false })] }, { "version": { "m": 1000, "c": 1, "d": "00" }, "at": 2000000000000 - 3600000, "differs": ["Username", "Password"], "changes": [{ "name": "password", "label": "Password", "kind": "changed" }, { "name": "urls", "label": "Website", "kind": "added" }, { "name": "notes", "label": "Notes", "kind": "removed" }], "fields": [Object.assign(fld("username", "Username", "old-cat"), { "differs": true }), Object.assign(fld("password", "Password", "hunter2", true), { "differs": true })] }] })
            shot("08history")
            f("historyView").openVersion = "1"
            shot("09history-open")
            f("detailsLinkDialog").show({ "target": "https://github.com/" + "long-path/".repeat(12), "shown": "github", "open": true })
            shot("09link")
            f("detailsLinkDialog").close()
            wait(150)
            const restore = Margins.dialogs(main.contentItem, "RestoreVersionDialog")[0]
            restore.entryTitle = lot
            restore.when = "1 Jan 2026"
            restore.open()
            shot("09restore")
            restore.close()
            wait(150)
        })
        part("select", () => {
            main.selectedPath = ""
            main.selectedPaths = [gh, "/Work/GitLab", "/Personal/Mail"]
            shot("10selection")
            main.clearSelection()
            main.focusSearchRequested()
            const s = f("searchInput")
            s.text = "zzz"
            shot("11noresult")
            s.text = ""
            main.showMessage("GitHub moved to Verwaltung und Finanzen", false)
            fake.undoAvailable = true
            shot("12banner")
            fake.undoAvailable = false
            main.showMessage(lot + " " + lot + ".", true)
            shot("13banner-error")
            main.messageText = ""
            press("groupMenuButton")
            shot("14groupmenu")
            f("groupMenu").close()
            wait(150)
            main.createGroupFromMenu()
            shot("15groupname")
            press("groupDialogCancel")
            main.deleteGroupFromMenu("Work")
            shot("16groupdelete")
            f("groupDeleteDialog").reject()
            wait(150)
        })
        part("choose", () => {
            main.currentGroup = "Travel"
            wait(50)
            main.chooseEntriesFor("Travel")
            shot("17choose")
            main.chooseEntriesOpen = false
            wait(150)
            main.currentGroup = ""
        })
        part("nextsteps", () => {
            fake.prefs.setupDone = false
            fake.prefs.shortcutState = "none"
            fake.commit()
            main.handleScreen("devices", [{ "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true }])
            fake.screenReady("browsers", "[]")
            fake.screenReady("extension", "{\"state\":\"unknown\"}")
            shot("18nextsteps")
            fake.prefs.setupDone = true
            fake.prefs.shortcutState = "bound"
            fake.commit()
        })
        part("editors", () => {
            main.startNew("")
            main.setEditorValues("", { "username": "", "password": "", "urls": "", "notes": "", "totp": "" }, "", [])
            shot("20new")
            for (const k of ["note", "card", "wifi"]) {
                press("entryKindButton:" + k)
                shot("21new-" + k)
            }
            main.cancelEditor()
            wait(60)
            showEntry(gh, details())
            main.startEdit()
            main.setEditorValues(gh, { "username": "octocat", "password": "secret", "urls": "https://github.com\nhttps://gist.github.com", "notes": lot, "totp": "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP" }, "snap", [])
            shot("22edit")
            main.duplicateMessage = "An entry with this title already exists in the group Work."
            main.duplicatePath = gh
            main.duplicateOpen = true
            shot("23duplicate")
            main.duplicateOpen = false
            main.cancelEditor()
            wait(100)
        })
        part("empty", () => {
            main.selectedPath = ""
            main.setEntries([], [])
            shot("25emptyvault")
            main.setEntries(rows(), ["Personal", "Work", "Verwaltung und Finanzen", "Travel", "Familie"])
            main.currentGroup = "Familie"
            shot("26emptygroup")
            main.currentGroup = ""
        })
        part("devices", () => {
            main.selectSection("devices")
            shot("30devices-loading")
            const list = [{ "fingerprint": "self", "name": "Desk", "kind": "desktop", "this": true, "added": 1, "seen": 2000000000000, "addresses": [] }]
            main.handleScreen("listen", { "enabled": true, "managed": false, "address": "10.0.0.2:7700", "port": 7700 })
            main.handleScreen("devices", list)
            shot("31devices-one")
            list.push({ "fingerprint": "p", "name": "Galaxy S24 Ultra von Alexandra-Marie im Arbeitszimmer", "kind": "mobile", "this": false, "added": 1, "seen": 1999990000000, "addresses": ["10.0.0.3"] }, { "fingerprint": "l", "name": "Laptop", "kind": "desktop", "this": false, "added": 1, "seen": 1900000000000, "addresses": [] })
            main.handleScreen("devices", list)
            main.handleScreen("listen", { "enabled": true, "managed": false, "address": "", "port": 7700, "firewall": { "system": "nixos", "command": "networking.firewall.allowedTCPPorts = [ 7700 ]; services.tessera.listen.enable = true;", "port": 7700 } })
            shot("32devices")
            main.startRenameDevice(list[1])
            shot("33rename")
            main.renameDeviceOpen = false
            wait(150)
            main.startRemoveDevice(list[1])
            shot("34remove")
            main.removeDeviceOpen = false
            wait(150)
            main.openAddDevice()
            shot("35add-loading")
            main.camera = Object.assign({}, main.camera, { "present": true })
            main.handleScreen("invite", { "link": "tessera://PAIR?x=1", "expires": 2000000600000 })
            shot("36add-code")
            press("addDeviceUseLink")
            shot("37add-link")
            press("guestLinkSubmit")
            shot("38add-link-error")
            press("addDeviceBack")
            press("addDeviceScan")
            shot("39add-camera")
            main.camera = { "present": true, "sources": [{ "id": "a", "name": "FaceTime" }, { "id": "b", "name": lot }], "current": "b", "live": false, "trouble": "busy" }
            shot("40add-camera-busy")
            for (const s of ["asking", "connecting", "unreachable", "copying", "joined", "lost", "expired"]) {
                main.handleScreen("guest", { "fingerprint": "new", "name": list[1].name, "kind": "mobile", "known": false, "state": s, "reached": null })
                shot("41guest-" + s)
            }
            main.handleScreen("guest", { "fingerprint": "new", "name": "", "kind": "mobile", "known": false, "state": "connecting", "obstacle": "no-answer", "vpn": true, "reached": null })
            shot("42guest-silent")
            main.closeAddDevice()
            wait(150)
        })
        part("health", () => {
            main.selectSection("health")
            shot("45health-loading")
            main.handleScreen("health", { "reused": [], "weak": [] })
            shot("46health-empty")
            main.handleScreen("health", { "reused": [[{ "id": gh, "title": "GitHub" }, { "id": "/Work/GitLab", "title": "GitLab" }, { "id": "/x", "title": lot }]], "weak": [{ "id": "/Personal/Mail", "title": "Mail", "score": 1 }, { "id": "/x", "title": lot, "score": 2 }] })
            shot("47health")
        })
        part("trash", () => {
            main.selectSection("trash")
            shot("50trash-loading")
            main.handleScreen("trash", [])
            shot("51trash-empty")
            main.handleScreen("trash", [{ "path": "/old/One", "title": "One", "trashed": 2000000000000 - 2 * 86400000 }, { "path": "/old/Two", "title": lot, "trashed": 2000000000000 - 86400000 }])
            shot("52trash")
            press("emptyTrashButton")
            shot("53trash-ask")
            main.emptyTrashOpen = false
            Margins.dialogs(main.contentItem, "EmptyTrashDialog")[0].close()
            wait(150)
            press("purgeTrash:One")
            shot("54purge")
            Margins.dialogs(main.contentItem, "PurgeDialog")[0].close()
            wait(150)
        })
        part("journal", () => {
            main.selectSection("activity")
            shot("55journal-loading")
            main.setActivity([])
            shot("56journal-empty")
            main.setActivity([{ "id": "act1", "action": "import", "time": 1797456561000, "device": "Phone", "format": "keepass-xml", "outcome": "312 added, 4 duplicates, 2 renamed, 3 skipped", "placement": "group:KeePassXC", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }, { "id": "act2", "action": "export", "time": 1797456600000, "device": "Laptop", "format": "tessera backup", "outcome": "3 entries exported", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }])
            shot("57journal")
            press("undoActivity:act1")
            main.setUndoPreview("act1", { "entries": 312, "edited": 5, "groups": ["KeePassXC"], "undone": false })
            shot("58journal-undo")
            press("undoCancel")
        })
        part("import", () => {
            main.selectSection("importExport")
            const v = f("mainImportExport")
            shot("60import")
            press("importButton")
            shot("61import-source")
            press("importSourceKeepass")
            shot("62import-pick")
            v.pickFile("/tmp/Passwords of the family computer.kdbx")
            v.openFailed("x", "wrong-password")
            shot("63import-password")
            v.password = "a"
            press("importPreviewButton")
            v.openFailed("Wrong password", "wrong-password")
            shot("64import-wrong")
            main.setImportPreview({ "format": "keepass-xml", "source": "keepassxc", "total": 4, "logins": 4, "notes": 1, "cards": 1, "ssh": 0, "passkeys": 1, "skipped": [{ "title": "Old", "reason": "recycle-bin" }], "warnings": [{ "kind": "lost-tags", "title": "Mail" }], "rows": [{ "key": "c1", "title": "Shop", "status": { "kind": "conflict", "existing_id": "e1" }, "in_recycle_bin": false }, { "key": "n1", "title": lot, "status": { "kind": "new" }, "in_recycle_bin": false }, { "key": "p1", "title": "Spotify", "status": { "kind": "copy", "existing_id": "e3" }, "in_recycle_bin": false }] })
            shot("65import-preview")
            press("importNextButton")
            shot("66import-placement")
            press("importConfirmButton")
            main.setImportReport({ "activity": "a", "added": 19, "groups": 4, "weak": 3, "reused": 1, "replaced": 2, "copied": 1, "updated": 1, "duplicates": 4, "renamed": 2, "imported": [{ "id": "id1", "title": lot, "group": "Work", "outcome": "new" }, { "id": "id2", "title": "Mail", "group": "", "outcome": "new" }], "skipped": [] })
            shot("67import-summary")
            v.reset()
            v.startExport()
            shot("68export")
            v.reset()
        })
        part("settings", () => {
            main.selectSection("settings")
            shot("70settings")
            const sc = f("settingsScroll")
            const fl = sc.contentItem && sc.contentItem.contentHeight !== undefined ? sc.contentItem : sc
            for (let i = 1; i < 4; ++i) {
                const y = Math.min(fl.contentHeight - fl.height, i * (fl.height - 60))
                if (y <= 0) break
                fl.contentY = y
                shot("71settings-" + i)
            }
            fl.contentY = 0
            press("languagePicker")
            shot("72language")
            f("languageMenu").close()
            wait(150)
            press("changePasswordButton")
            shot("73changepassword")
            f("changeCurrent").field.text = "a"
            f("changeNew").field.text = "short"
            f("changeRepeat").field.text = "x"
            shot("74changepassword-issues")
            press("changePasswordCancel")
            wait(150)
            f("settingsView").hiddenOpen = true
            shot("75hidden")
            f("settingsView").hiddenOpen = false
            f("settingsView").browsersOpen = true
            shot("76browsers-loading")
            f("settingsView").browsersOpen = false
            for (const permission of ["asks", "blocked"]) {
                main.handleScreen("listen", { "enabled": true, "managed": false, "address": "", "port": 7700, "permission": permission })
                shot("76network-" + permission)
            }
            main.handleScreen("listen", { "enabled": false, "managed": false, "address": "", "port": 7700 })
            f("settingsView").browsersOpen = true
            fake.screenReady("browsers", "[]")
            fake.screenReady("extension", JSON.stringify({ "state": "unknown", "browsers": [], "found": [] }))
            shot("77browsers-empty")
            fake.screenReady("browsers", JSON.stringify([{ "id": "b1", "name": "Firefox", "added": 1e12 }, { "id": "b2", "name": lot, "added": 1e12 }]))
            shot("78browsers")
            fake.screenReady("extension", JSON.stringify({ "state": "installed", "browsers": ["Edge"], "found": [
                { "name": "Firefox", "state": "missing", "installs": true },
                { "name": "LibreWolf", "state": "missing", "installs": true },
                { "name": "Edge", "state": "installed", "installs": false },
                { "name": "Vivaldi", "state": "unknown", "installs": false },
                { "name": "Chromium", "state": "missing", "installs": false }
            ] }))
            shot("78browsers-on-this-computer")
            press("installExtension:LibreWolf")
            shot("78browsers-asked")
            f("settingsView").browsersOpen = false
        })
        part("narrow sidebar", () => {
            fake.setSidebarNarrow(true)
            for (const name of ["passwords", "devices", "trash", "settings", "health", "activity", "importExport"]) {
                main.selectSection(name)
                shot("79narrow-" + name)
            }
            fake.info = Object.assign({}, fake.info, { "offline": ["Galaxy S24 Ultra"] })
            fake.commit()
            shot("79narrow-away")
            fake.info = Object.assign({}, fake.info, { "offline": [], "syncError": "no answer" })
            fake.commit()
            shot("79narrow-failed")
            fake.info = Object.assign({}, fake.info, { "syncError": "" })
            fake.setSidebarNarrow(false)
        })
        part("dialogs", () => {
            main.selectSection("passwords")
            fake.screenReady("browserRequests", JSON.stringify([{ "code": "482913", "name": "Firefox" }]))
            shot("80pairing")
            press("browserPairingRefuse")
            wait(150)
            main.openRecovery()
            shot("81recover")
            main.recoverError = "This password does not open the vault."
            shot("82recover-error")
            main.recoverOpen = false
            wait(150)
            main.newerFormatOpen = true
            shot("83newer")
            main.newerFormatOpen = false
            wait(150)
            main.deleteConfirmPaths = [gh, "/Work/GitLab"]
            main.deleteConfirmOpen = true
            shot("84delete")
            main.deleteConfirmOpen = false
            wait(150)
            main.totpOffer = { "path": gh, "title": lot, "uri": "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP", "site": "github.com", "replace": true, "oldAccount": "old", "newAccount": "new" }
            f("totpOfferDialog").open()
            shot("85totp")
            main.totpOffer = null
            f("totpOfferDialog").close()
            wait(150)
            f("scanCodeDialog").open()
            shot("86scan")
            f("scanCodeDialog").close()
            wait(150)
            f("shareNetworkDialog").network = lot
            f("shareNetworkDialog").code = fake.qrMatrix("wifi")
            f("shareNetworkDialog").open()
            shot("87wifi-code")
            f("shareNetworkDialog").close()
            wait(150)
            f("mainNewEntryButton").forceActiveFocus(Qt.TabFocusReason)
            wait(800)
            shot("88hint")
        })
        part("status", () => {
            fake.info = Object.assign({}, fake.info, { "syncError": "Galaxy S24 Ultra did not answer" })
            fake.commit()
            shot("90syncerror")
            fake.info = Object.assign({}, fake.info, { "syncError": "", "recovery": true })
            fake.commit()
            shot("91recovery")
            fake.info = Object.assign({}, fake.info, { "recovery": false, "newerFormat": true, "hidden": true, "hiddenStatus": { "waitingForDevices": true, "weakerDeniability": false, "entries": 1, "opaqueRows": 64 } })
            fake.commit()
            shot("92hidden")
            fake.info = Object.assign({}, fake.info, { "newerFormat": false, "hidden": false, "unlocked": false })
            fake.commit()
            shot("95locked")
            main.lastError = "Wrong password"
            shot("96locked-error")
            main.lastError = ""
            main.throttleSeconds = 30
            main.throttleMessage = "Too many wrong passwords. Try again in 30 s"
            shot("97locked-throttled")
            main.throttleSeconds = 0
        })
    }

    function quickStates() {
        part("list", () => {
        quickShot("01list")
        root.setEntries(many(), ["Personal", "Work", "Verwaltung und Finanzen", "Familie", "Reisen", "Server"])
        open("")
        quickShot("02many")
        open("port")
        quickShot("03search-long")
        open("zzz")
        quickShot("04noresult")
        root.setEntries([], [])
        open("")
        quickShot("05empty")
        root.loading = true
        quickShot("06loading")
        root.loading = false
        root.setEntries(entries, ["Personal", "Work", "Archive"])
        open("")
        root.selectGroup("Archive")
        quickShot("07empty-group")
        root.selectGroup("")
        root.showStatus(qsTranslate("Overlay", "Entry saved"))
        root.undoAvailable = true
        quickShot("08status-undo")
        root.undoAvailable = false
        root.offerCopy("The window that was open does not take typed text. Tessera did not type anything.", true, false)
        quickShot("09copy-offer")
        open("")
        root.setSmsCodes([{ "code": "482913", "source": "Sparkasse Hohenstein Online-Banking", "received": Date.now(), "time": Date.now(), "expires": Date.now() + 60000 }])
        quickShot("10sms")
        root.setSmsCodes([])
        root.toggleHelp()
        quickShot("11help")
        root.toggleHelp()
        findChild(root, "quickMoreMenu").popup(child("moreButton"), child("moreButton").width - findChild(root, "quickMoreMenu").width, child("moreButton").height)
        quickShot("12menu")
        findChild(root, "quickMoreMenu").close()
        wait(200)
        })
        part("locked", () => {
        root.showUnlock()
        quickShot("20locked")
        child("masterPasswordField").text = "correct horse"
        root.showMasterPassword = true
        quickShot("21locked-typed")
        root.showError("Wrong password")
        quickShot("22locked-error")
        root.setThrottled(30, "Too many wrong passwords. Try again in 30 s")
        root.showError(root.throttleMessage)
        quickShot("23locked-throttled")
        root.setThrottled(0, "")
        root.showUnlock()
        root.toggleHelp()
        quickShot("24locked-help")
        root.toggleHelp()
        root.loading = true
        quickShot("25unlocking")
        root.loading = false
        root.vaultExists = false
        root.showUnlock()
        quickShot("26novault")
        root.showError("The background service of Tessera does not answer. Start Tessera again.")
        quickShot("27novault-error")
        root.vaultExists = true
        root.setEntries(entries, ["Personal", "Work"])
        back()
        })
        part("details", () => {
        list0()
        root.showDetails()
        quickShot("30details-loading")
        root.setDetails("/Work/GitHub", githubFields().concat([field("notes", "Notes", "line one\n" + lot + " " + lot, false, true)]), [], "123456", now() + 20)
        quickShot("31details")
        root.setDetailsError("/Work/GitHub", "The entry could not be read. Try again.")
        quickShot("32details-error")
        root.setDetails("/Work/GitHub", githubFields(), [], "123456", now() + 20)
        root.showHistory()
        quickShot("33history-loading")
        root.setHistory({ "path": "/Work/GitHub", "versions": [] })
        quickShot("34history-empty")
        back()
        const kinds = kindEntries()
        root.setEntries(entries.concat([kinds[0], Object.assign({}, kinds[1], { "ending": "•••• 1111" })]), ["Personal", "Work"])
        open("visa")
        root.showDetails()
        root.setDetails("/Visa", [field("card.holder", "Card holder", "ALEXANDRA-MARIE VON HOHENSTEIN"), Object.assign(field("card.number", "Card number", "4111111111111111", true), { "shown": "4111 1111 1111 1111", "masked": "•••• •••• •••• 1111" }), Object.assign(field("card.expiry", "Expiry", "0429"), { "shown": "04/29", "masked": "•••••" }), Object.assign(field("card.cvv", "CVV", "123", true), { "shown": "123", "masked": "•••" })], [], "", 0)
        quickShot("35card")
        click(item("detailsFieldsView"))
        quickShot("36card-fields")
        })
        part("editor", () => {
        back()
        root.setEntries(entries, ["Personal", "Work"])
        root.startAdd()
        quickShot("40add")
        for (const k of ["note", "card", "ssh", "wifi", "app"]) {
                const pill = descendants(root.contentItem).find(i => i.objectName && i.objectName.toLowerCase().endsWith(":" + k) && i.visible && i.objectName.indexOf("Tag") < 0)
                if (pill) { click(pill); quickShot("41add-" + k) } else console.log("NOKIND", k)
            }
        root.discardEditor()
        back()
        root.startEdit(entries[0])
        loadEditor(entries[0], "secret", "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP")
        quickShot("42edit")
        root.showError("Another device changed this entry. Look at the new values and save again.")
        quickShot("43edit-error")
        })
        root.discardEditor()
        back()
        part("groups", () => {
        root.showGroupManager()
        quickShot("50groups")
        click(child("newGroupButton"))
        quickShot("51groups-new")
        click(findChild(child("groupManagerList").itemAtIndex(0), "groupDeleteButton"))
        quickShot("52group-delete")
        click(child("groupDeleteCancel"))
        wait(200)
        })
        part("generated", () => {
        back()
        root.showGenerated()
        root.setFreshPassword("abcdef-ghijkl-mnopq1")
        root.setGeneratedPasswords([])
        quickShot("53generated-empty")
        root.setGeneratedPasswords([{ "id": "1", "password": "kept-secret-1-with-a-very-long-value-inside", "place": lot, "created": Date.now() - 3 * 3600000, "username": "me@bank.example.com" }, { "id": "2", "password": "kept-secret-2", "place": "", "created": Date.now() - 30000 }])
        quickShot("54generated")
        click(child("generatorSettingsButton"))
        click(item("generatorStyle:pin"))
        quickShot("55generated-settings")
        click(child("generatorSettingsButton"))
        })
        part("import", () => {
        back()
        root.showImportExport()
        quickShot("56import")
        click(child("importButton"))
        quickShot("57import-source")
        })
        part("journal", () => {
        back()
        root.showActivity()
        quickShot("58journal-loading")
        root.setActivity([])
        quickShot("59journal-empty")
        root.setActivity([{ "id": "act1", "action": "import", "time": 1797456561000, "device": "Phone", "format": "keepass-xml", "outcome": "312 added, 4 duplicates, 2 renamed, 3 skipped", "placement": "group:KeePassXC", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }, { "id": "act2", "action": "export", "time": 1797456600000, "device": "Laptop", "format": "tessera backup", "outcome": "3 entries exported", "placement": "", "merged": 0, "entries": [], "groups": [], "edited": null, "undone": null }])
        quickShot("60journal")
        back()
        root.showDuplicate("/Work/GitHub", "An entry with this title already exists in the group Work.")
        quickShot("61duplicate")
        root.duplicateOpen = false
        })
    }

    function surfaces() {
        const roots = ["Popup", "Dialog", "Menu", "ToolTip", "Window", "ApplicationWindow"]
        const bases = {}
        for (let index = 0; index < sources.count; ++index) {
            const name = String(sources.get(index, "fileName")).replace(".qml", "")
            const request = new XMLHttpRequest()
            request.open("GET", Qt.resolvedUrl("../" + name + ".qml"), false)
            request.send()
            const base = /^([A-Z]\w*) \{/m.exec(request.responseText)
            bases[name] = base ? base[1] : ""
        }
        const surface = name => roots.indexOf(name) >= 0 || (bases[name] !== undefined && surface(bases[name]))
        return Object.keys(bases).filter(name => surface(name) || /(Page|Pane|View|Dialog)$/.test(name))
    }

    function test_every_screen_keeps_its_margins_data() {
        return [{ "tag": "100 %", "scale": 1 }, { "tag": "130 %", "scale": 1.3 }, { "tag": "dark", "scale": 1, "dark": true }]
    }
    function test_every_screen_keeps_its_margins(data) {
        const bases = ["TesseraDialog", "AppDialog"]
        ThemeJs.state().reducedMotion = true
        if (ThemeJs.state().fontScale !== undefined) ThemeJs.state().fontScale = data.scale
        themeName = data.dark ? "dark" : "light"
        ThemeJs.state().mode = themeName
        problems = []
        states = 0
        seen = ({ "MainWindow": true })
        part("quick window", quickStates)
        root.hide()
        part("setup", () => { make({ "vault": false, "unlocked": false }); setupStates() })
        if (main) main.destroy()
        part("main window", () => {
            make({})
            main.setEntries(rows(), ["Personal", "Work", "Verwaltung und Finanzen", "Travel", "Familie"])
            mainStates()
        })
        if (main) main.destroy()
        main = null
        ThemeJs.state().reducedMotion = false
        ThemeJs.state().mode = "system"
        if (ThemeJs.state().fontScale !== undefined) ThemeJs.state().fontScale = 1
        tryVerify(() => sources.count > 50, 3000, "the list of files is read")
        for (const name of surfaces()) {
            if (!seen[name] && bases.indexOf(name) < 0) {
                report("missing", name + " is in no state of this test")
            }
        }
        for (const problem of problems) {
            console.log("MARGIN", problem)
        }
        compare(problems.length, 0, states + " states, " + problems.length + " problems")
    }
}
