import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "Keys.js" as Shown
import "Groups.js" as Groups

Item {
    id: settingsRoot
    required property var main
    readonly property bool manualShortcut: main.settings.shortcutBackend === "manual" && main.settings.shortcut.length > 0
    readonly property bool trayAvailable: main.api && main.api.trayAvailable()
    readonly property string shortcutCommand: "tessera-desktop --quick"
    readonly property string iconText: Qt.platform.os === "osx" ? qsTr("Show icon in the menu bar") : qsTr("Show icon in the tray")
    readonly property string shortcutState: main.settings.shortcutState || ""
    readonly property string shortcutText: {
        const shortcut = Shown.combination(main.settings.shortcut || "")
        if (main.recordingShortcut) {
            return main.recordedShortcut.length > 0 ? Shown.combination(main.recordedShortcut) : qsTr("Press the keys, Enter to keep, Esc to cancel")
        }
        if (shortcut.length === 0) {
            return qsTr("No shortcut")
        }
        switch (shortcutState) {
        case "pending":
            return qsTr("Waiting for your answer in the desktop dialog…")
        case "bound":
            return Shown.combination(main.settings.shortcutActive || "") || shortcut
        case "manual":
            return qsTr("Bind %1 in your desktop settings").arg(shortcut)
        case "off":
            switch (main.settings.shortcutReason) {
            case "unasked":
                return qsTr("%1 is not turned on yet").arg(shortcut)
            case "declined":
                return qsTr("%1 is off: the permission was declined").arg(shortcut)
            case "conflict":
                return qsTr("%1 is off: another program uses it").arg(shortcut)
            case "unanswered":
                return qsTr("%1 is off: the permission request was not answered").arg(shortcut)
            case "nokeys":
                return qsTr("%1 is off: the desktop keeps this shortcut without keys").arg(shortcut)
            case "stopped":
                return qsTr("%1 is off: the desktop stopped it").arg(shortcut)
            default:
                return qsTr("%1 is off: the desktop could not set it up").arg(shortcut)
            }
        default:
            return shortcut
        }
    }

    property var permissions: []

    function readPermissions() {
        const found = main.api && main.api.permissionsJson ? main.api.permissionsJson() : "[]"
        if (found !== JSON.stringify(permissions)) {
            permissions = JSON.parse(found)
        }
    }

    Timer { interval: 1500; repeat: true; running: settingsRoot.visible && settingsRoot.permissions.length > 0; onTriggered: settingsRoot.readPermissions() }

    readonly property var flick: settingsScroll.contentItem
    readonly property bool stepsHidden: main.settings.setupDone === true || (main.settings.closedSteps || []).length > 0
    property bool hiddenOpen: false
    property bool browsersOpen: false

    function stepBack() {
        if (hiddenOpen) {
            if (!hiddenPage.busy) {
                hiddenPage.closeRequested()
            }
        } else if (browsersOpen) {
            browsersPage.closeRequested()
        }
    }
    function focusTool(name) {
        const row = { "health": healthTool, "activity": activityTool, "importExport": importExportTool }[name]
        if (row) {
            row.forceActiveFocus()
        }
    }

    function resetScroll() {
        if (flick && flick.contentY !== undefined) {
            flick.contentY = 0
        }
    }

    function revealFocus() {
        if (!visible || !flick || !main.activeFocusItem) {
            return
        }
        const item = main.activeFocusItem
        if (!settingsColumn.contains(settingsColumn.mapFromItem(item, 0, 0))) {
            return
        }
        const pos = item.mapToItem(settingsColumn, 0, 0)
        const margin = theme.spaceM
        if (pos.y < flick.contentY + margin) {
            flick.contentY = Math.max(0, pos.y - margin)
        } else if (pos.y + item.height > flick.contentY + flick.height - margin) {
            flick.contentY = Math.min(Math.max(0, flick.contentHeight - flick.height), pos.y + item.height - flick.height + margin)
        }
    }

    onVisibleChanged: {
        hiddenOpen = false
        browsersOpen = false
        if (visible) {
            readPermissions()
            resetScroll()
        }
    }

    Connections {
        target: settingsRoot.main
        ignoreUnknownSignals: true
        function onActiveFocusItemChanged() { settingsRoot.revealFocus() }
    }

    Keys.onPressed: function(event) {
        if (!settingsRoot.visible || settingsRoot.hiddenOpen || settingsRoot.browsersOpen || !settingsRoot.flick) {
            return
        }
        const step = settingsRoot.flick.height * 0.8
        const limit = Math.max(0, settingsRoot.flick.contentHeight - settingsRoot.flick.height)
        if (event.key === Qt.Key_PageDown) {
            settingsRoot.flick.contentY = Math.min(limit, settingsRoot.flick.contentY + step)
            event.accepted = true
        } else if (event.key === Qt.Key_PageUp) {
            settingsRoot.flick.contentY = Math.max(0, settingsRoot.flick.contentY - step)
            event.accepted = true
        }
    }

    TesseraPalette { id: theme }

    ScrollView {
        id: settingsScroll
        objectName: "settingsScroll"
        anchors.fill: parent
        anchors.rightMargin: -theme.pageMargin
        visible: !settingsRoot.hiddenOpen && !settingsRoot.browsersOpen
        clip: true
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ScrollBar.vertical: TesseraScrollBar {
            parent: settingsScroll
            x: settingsScroll.mirrored ? 0 : settingsScroll.width - width
            y: settingsScroll.topPadding
            height: settingsScroll.availableHeight
        }
        ColumnLayout {
            id: settingsColumn
            objectName: "settingsColumn"
            width: Math.min(settingsScroll.availableWidth - theme.pageMargin, theme.pageWidth)
            x: Math.max(0, (settingsScroll.availableWidth - theme.pageMargin - width) / 2)
            spacing: theme.cardGap

            Label {
                objectName: "settingsTitle"
                text: qsTr("Settings")
                color: theme.windowText
                font.pixelSize: theme.fontTitle
                font.weight: Font.DemiBold
                verticalAlignment: Text.AlignVCenter
                Layout.preferredHeight: theme.controlHeight
                activeFocusOnTab: true
                Keys.onPressed: function(event) {
                    if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                        if (!event.isAutoRepeat) {
                            titleHold.restart()
                        }
                        event.accepted = true
                    }
                }
                Keys.onReleased: function(event) {
                    if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                        if (!event.isAutoRepeat) {
                            titleHold.stop()
                        }
                        event.accepted = true
                    }
                }
                onActiveFocusChanged: if (!activeFocus) titleHold.stop()
                Timer {
                    id: titleHold
                    interval: 600
                    onTriggered: settingsRoot.hiddenOpen = true
                }
                Rectangle {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.bottom
                    height: 2
                    visible: parent.activeFocus && theme.keyboard
                    color: theme.highlight
                }
                MouseArea {
                    anchors.fill: parent
                    pressAndHoldInterval: 600
                    onPressAndHold: settingsRoot.hiddenOpen = true
                }
            }

            SettingsCard {
                SettingsActionRow {
                    id: healthTool
                    objectName: "tool:health"
                    iconName: "shield"
                    text: main.sectionTitle("health")
                    subtitle: qsTr("Finds weak passwords and those used more than once")
                    shortcut: main.sectionKeys("health")
                    onClicked: main.selectSection("health")
                }
                SettingsDivider {}
                SettingsActionRow {
                    id: activityTool
                    objectName: "tool:activity"
                    iconName: "clock"
                    text: main.sectionTitle("activity")
                    subtitle: qsTr("Imports, exports and saves made while locked")
                    shortcut: main.sectionKeys("activity")
                    onClicked: main.selectSection("activity")
                }
                SettingsDivider {}
                SettingsActionRow {
                    id: importExportTool
                    objectName: "tool:importExport"
                    iconName: "transfer"
                    text: main.sectionTitle("importExport")
                    subtitle: qsTr("Bring passwords from another manager or save a backup")
                    shortcut: main.sectionKeys("importExport")
                    onClicked: main.selectSection("importExport")
                }
            }

            Label { text: qsTr("General"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold }
            SettingsCard {
                SettingsRow {
                    objectName: "shortcutRow"
                    icon: "keyboard"
                    label: qsTr("Shortcut")
                    subtitle: main.settings.shortcutManaged ? qsTr("Set by your system configuration") : qsTr("Open Tessera from anywhere with this shortcut")
                    Label {
                        objectName: "shortcutValue"
                        Layout.alignment: Qt.AlignVCenter
                        Layout.maximumWidth: 300
                        text: Groups.shownKeys(settingsRoot.shortcutText)
                        color: main.recordingShortcut ? theme.highlight : theme.windowText
                        font.pixelSize: theme.fontBody
                        horizontalAlignment: Text.AlignRight
                        wrapMode: Text.WordWrap
                        elide: Text.ElideRight
                    }
                    OverlayButton {
                        objectName: "shortcutChange"
                        Layout.alignment: Qt.AlignVCenter
                        visible: !main.recordingShortcut && !main.settings.shortcutManaged && settingsRoot.shortcutState !== "pending"
                        compact: true
                        text: qsTr("Change")
                        onClicked: { main.recordedShortcut = ""; main.recordingShortcut = true; Qt.callLater(() => shortcutRecorder.forceActiveFocus()) }
                    }
                }
                Rectangle {
                    visible: main.recordingShortcut
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceXl
                    Layout.preferredHeight: visible ? 1 : 0
                    color: theme.mid
                }
                Flow {
                    visible: main.recordingShortcut
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceXl
                    Layout.bottomMargin: theme.rowPaddingV
                    spacing: theme.spaceS
                    OverlayButton {
                        objectName: "shortcutRemove"
                        visible: main.settings.shortcut.length > 0 && !main.settings.shortcutManaged
                        variant: "quiet"
                        compact: true
                        text: qsTr("Remove")
                        onClicked: { main.recordingShortcut = false; main.api.setShortcut("") }
                    }
                    OverlayButton {
                        objectName: "shortcutCancel"
                        variant: "quiet"
                        compact: true
                        text: qsTr("Cancel")
                        onClicked: main.recordingShortcut = false
                    }
                }
                Label {
                    objectName: "shortcutSuperHeld"
                    visible: main.settings.shortcutLosesSuper === true && !main.recordingShortcut
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceXl
                    Layout.bottomMargin: theme.rowPaddingV
                    wrapMode: Text.WordWrap
                    text: qsTr("This desktop keeps the Super key for its menu, so the shortcut may not open Tessera. Choose one without Super.")
                    color: theme.warningText
                    font.pixelSize: theme.fontSmall
                }
                Item {
                    id: shortcutRecorder
                    objectName: "shortcutRecorder"
                    visible: main.recordingShortcut
                    focus: main.recordingShortcut
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 1
                    Accessible.role: Accessible.EditableText
                    Accessible.name: Groups.shownKeys(settingsRoot.shortcutText)
                    Keys.onPressed: function(event) { main.settingsShortcutKeys(event) }
                }
                Flow {
                    id: shortcutActions
                    readonly property bool retry: settingsRoot.shortcutState === "off" && main.settings.shortcutBackend !== "manual"
                    readonly property bool configure: main.settings.shortcutBackend === "portal" && main.settings.shortcutConfigurable
                        && (settingsRoot.shortcutState === "bound" || settingsRoot.shortcutState === "off")
                    visible: !main.recordingShortcut && main.settings.shortcut.length > 0 && (retry || configure)
                    Layout.fillWidth: true
                    Layout.leftMargin: theme.spaceXl
                    Layout.rightMargin: theme.spaceXl
                    Layout.bottomMargin: theme.rowPaddingV
                    layoutDirection: Qt.RightToLeft
                    spacing: theme.spaceS
                    OverlayButton {
                        objectName: "shortcutRetry"
                        visible: shortcutActions.retry
                        compact: true
                        text: main.settings.shortcutReason === "unasked" ? qsTr("Turn on") : qsTr("Try again")
                        onClicked: main.api.setShortcut(main.settings.shortcut)
                    }
                    OverlayButton {
                        objectName: "shortcutConfigure"
                        visible: shortcutActions.configure
                        variant: "quiet"
                        compact: true
                        text: qsTr("Desktop shortcut settings")
                        onClicked: main.api.configureShortcut()
                    }
                }
                SettingsDivider { visible: settingsRoot.manualShortcut }
                SettingsRow {
                    visible: settingsRoot.manualShortcut
                    icon: "keyboard"
                    label: qsTr("No global shortcut service here. Bind a key to this command in your desktop settings:")
                    Label {
                        objectName: "shortcutCommand"
                        Layout.alignment: Qt.AlignVCenter
                        Layout.maximumWidth: 180
                        text: settingsRoot.shortcutCommand
                        color: theme.windowText
                        font.pixelSize: theme.fontSmall
                        font.family: "monospace"
                        elide: Text.ElideRight
                    }
                    OverlayButton {
                        objectName: "copyShortcutCommand"
                        Layout.alignment: Qt.AlignVCenter
                        compact: true
                        text: qsTr("Copy")
                        onClicked: main.copy(settingsRoot.shortcutCommand, qsTr("Command copied"))
                    }
                }
                SettingsDivider {}
                SettingsRow {
                    icon: "power"
                    label: qsTr("Start at login")
                    subtitle: main.settings.autostartManaged ? qsTr("Set by your system configuration") : qsTr("Open Tessera when you log in")
                    ToggleSwitch {
                        objectName: "autostartToggle"
                        Layout.alignment: Qt.AlignVCenter
                        visible: !main.settings.autostartManaged
                        label: qsTr("Start at login")
                        checked: main.settings.autostart
                        onToggled: main.api.setAutostart(!main.settings.autostart)
                    }
                }
                SettingsDivider { visible: settingsRoot.trayAvailable }
                SettingsRow {
                    visible: settingsRoot.trayAvailable
                    icon: "window"
                    label: settingsRoot.iconText
                    ToggleSwitch {
                        objectName: "trayIconToggle"
                        Layout.alignment: Qt.AlignVCenter
                        label: settingsRoot.iconText
                        checked: main.settings.trayIcon
                        onToggled: main.api.setTrayIcon(!main.settings.trayIcon)
                    }
                }
                SettingsDivider {}
                SettingsActionRow {
                    id: languagePicker
                    objectName: "languagePicker"
                    iconName: "globe"
                    text: qsTr("Language")
                    value: main.currentLanguageLabel()
                    trailing: "▾"
                    onClicked: {
                        languageMenu.roomBelow = main.height - languagePicker.mapToItem(null, 0, languagePicker.height).y
                        languageMenu.open()
                    }
                }
                SettingsDivider { visible: settingsRoot.stepsHidden }
                SettingsActionRow {
                    objectName: "settingsShowSetup"
                    visible: settingsRoot.stepsHidden
                    iconName: "check"
                    text: qsTr("Show next steps")
                    trailing: ""
                    onClicked: { main.api.showSetup(); main.selectSection("passwords") }
                }
                SettingsDivider {}
                SettingsActionRow {
                    objectName: "settingsQuit"
                    iconName: "quit"
                    text: qsTr("Quit Tessera")
                    trailing: ""
                    onClicked: main.api.quitApp()
                }
            }

            Label { text: qsTr("Security"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsChoiceRow {
                    icon: "lock"
                    compact: main.width < 980
                    label: qsTr("Lock after")
                    options: main.lockChoices
                    currentValue: main.settings.lockAfter
                    prefix: "lockAfter"
                    onPicked: value => main.api.setLockAfter(value)
                }
                SettingsDivider {}
                SettingsRow {
                    icon: "lock"
                    label: qsTr("Lock when the screen locks or the computer sleeps")
                    ToggleSwitch {
                        objectName: "lockOnScreenLockToggle"
                        Layout.alignment: Qt.AlignVCenter
                        label: qsTr("Lock when the screen locks or the computer sleeps")
                        checked: main.settings.lockOnScreenLock
                        onToggled: main.api.setLockOnScreenLock(!main.settings.lockOnScreenLock)
                    }
                }
                SettingsDivider {}
                SettingsChoiceRow {
                    icon: "copy"
                    compact: main.width < 980
                    label: qsTr("Clear copied passwords after")
                    options: main.clipboardChoices
                    currentValue: main.settings.clipboardSeconds
                    prefix: "clipboard"
                    onPicked: value => main.api.setClipboardSeconds(value)
                }
                SettingsDivider {}
                SettingsActionRow {
                    objectName: "changePasswordButton"
                    iconName: "lock"
                    text: qsTr("Change master password")
                    subtitle: main.status.hidden === true ? qsTr("Open the vault with the master password to change it") : qsTr("The password that locks and unlocks Tessera")
                    enabled: main.status.hidden !== true
                    onClicked: main.openChangePassword()
                }
            }

            Label { visible: permissionsCard.visible; text: qsTr("Permissions"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                id: permissionsCard
                objectName: "permissionsCard"
                visible: settingsRoot.permissions.length > 0
                Repeater {
                    model: settingsRoot.permissions.map(permission => permission.id)
                    ColumnLayout {
                        id: permissionRow
                        required property int index
                        required property string modelData
                        readonly property string state: (settingsRoot.permissions[index] || {}).state || ""
                        Layout.fillWidth: true
                        spacing: 0
                        SettingsDivider { visible: permissionRow.index > 0 }
                        SettingsRow {
                            icon: permissionRow.modelData === "accessibility" ? "keyboard" : "window"
                            label: permissionRow.modelData === "accessibility" ? qsTr("Typing into other apps") : qsTr("Notifications")
                            subtitle: permissionRow.state === "granted" ? qsTr("Allowed")
                                : permissionRow.state === "unasked" ? qsTr("Tessera asks when it first needs this")
                                : permissionRow.modelData === "accessibility" ? qsTr("Off. Allow Tessera under Accessibility and it can type logins for you.")
                                : qsTr("Off. Tessera cannot tell you when a browser wants to connect.")
                            OverlayButton {
                                objectName: "permission-" + permissionRow.modelData
                                Layout.alignment: Qt.AlignVCenter
                                visible: permissionRow.state === "off" || permissionRow.state === "denied"
                                compact: true
                                text: qsTr("Open settings")
                                onClicked: main.api.openPermission(permissionRow.modelData)
                            }
                        }
                    }
                }
            }

            Label { text: qsTr("Sync and devices"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsActionRow {
                    objectName: "syncNowRow"
                    iconName: "sync"
                    text: qsTr("Sync now")
                    subtitle: main.statusSummary()
                    subtitleColor: main.status.syncError ? theme.danger : theme.placeholderText
                    enabled: !main.status.syncing
                    trailing: ""
                    onClicked: main.api.syncNow()
                }
                SettingsDivider {}
                SettingsRow {
                    icon: "devices"
                    label: qsTr("Let other devices connect to this computer")
                    subtitle: main.listenFailed ? qsTr("Could not check the connection setting") : !main.listenLoaded ? qsTr("Checking…") : main.listen.managed ? qsTr("Set by your system configuration") : (main.listen.enabled ? qsTr("Other devices can add themselves from Devices → Add a device") : qsTr("Other devices cannot add themselves right now"))
                    ToggleSwitch {
                        objectName: "listenToggle"
                        Layout.alignment: Qt.AlignVCenter
                        visible: main.listenLoaded && !main.listen.managed
                        label: qsTr("Let other devices connect to this computer")
                        checked: main.listen.enabled
                        onToggled: main.api.setListen(!main.listen.enabled, false)
                    }
                    OverlayButton { objectName: "listenRetry"; compact: true; Layout.alignment: Qt.AlignVCenter; visible: main.listenFailed; text: qsTr("Retry"); onClicked: main.refreshListen() }
                }
                NetworkNote {
                    objectName: "settingsNetwork"
                    main: settingsRoot.main
                    Layout.leftMargin: 2 * theme.spaceXl + 16
                    Layout.rightMargin: theme.spaceXl
                    Layout.bottomMargin: theme.spaceM
                }
                SettingsDivider {}
                SettingsActionRow {
                    id: browsersRow
                    objectName: "browsersOpen"
                    iconName: "globe"
                    text: qsTr("Browsers")
                    subtitle: qsTr("Browsers where the Tessera extension fills your logins")
                    onClicked: settingsRoot.browsersOpen = true
                }
            }

            Label { text: qsTr("Appearance"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsChoiceRow {
                    icon: "palette"
                    compact: main.width < 980
                    label: qsTr("Theme")
                    options: main.themeChoices
                    currentValue: main.settings.theme || "system"
                    prefix: "theme"
                    onPicked: value => main.api.setTheme(value)
                }
                SettingsDivider {}
                SettingsRow {
                    icon: "globe"
                    label: qsTr("Website icons")
                    subtitle: qsTr("Shows the icon of the website in the list and the details")
                    ToggleSwitch {
                        objectName: "websiteIconsToggle"
                        Layout.alignment: Qt.AlignVCenter
                        label: qsTr("Website icons")
                        checked: main.settings.websiteIcons
                        onToggled: main.api.setWebsiteIcons(!main.settings.websiteIcons)
                    }
                }
            }

            Label { text: qsTr("Passwords"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsChoiceRow {
                    icon: "key"
                    compact: main.width < 980
                    label: qsTr("Generator style")
                    options: main.generatorStyles
                    currentValue: main.settings.generatorStyle
                    prefix: "generatorStyle"
                    onPicked: value => main.api.setGenerator(value, main.generatorLength(value, main.settings.generatorLength))
                }
                SettingsDivider { visible: main.generatorLengthOptions().length > 0 }
                SettingsChoiceRow {
                    visible: main.generatorLengthOptions().length > 0
                    icon: "key"
                    compact: main.width < 980
                    label: qsTr("Length")
                    options: main.generatorLengthOptions()
                    currentValue: main.generatorLength(main.settings.generatorStyle, main.settings.generatorLength)
                    prefix: "generatorLength"
                    numeric: true
                    onPicked: value => main.api.setGenerator(main.settings.generatorStyle, value)
                }
            }

        }
    }
    HiddenSpacesPage {
        id: hiddenPage
        objectName: "hiddenSpacesView"
        anchors.fill: parent
        visible: settingsRoot.hiddenOpen
        main: settingsRoot.main
        onCloseRequested: settingsRoot.hiddenOpen = false
    }
    BrowsersPage {
        id: browsersPage
        objectName: "browsersView"
        anchors.fill: parent
        visible: settingsRoot.browsersOpen
        main: settingsRoot.main
        onCloseRequested: {
            settingsRoot.browsersOpen = false
            browsersRow.forceActiveFocus()
        }
    }
    TesseraMenu {
        id: languageMenu
        objectName: "languageMenu"
        property real roomBelow: 0
        parent: languagePicker
        x: parent.width - width
        y: implicitHeight <= roomBelow ? parent.height : -implicitHeight
        Instantiator {
            model: main.languages
            delegate: TesseraMenuItem {
                required property var modelData
                objectName: "language:" + modelData[0]
                text: modelData[1]
                checkable: true
                checked: (main.settings.language || "system") === modelData[0]
                onTriggered: { languageMenu.close(); main.api.setLanguage(modelData[0]) }
            }
            onObjectAdded: (index, object) => languageMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => languageMenu.removeItem(object)
        }
    }
}
