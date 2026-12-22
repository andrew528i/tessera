import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: settingsRoot
    required property var main
    readonly property bool manualShortcut: main.settings.shortcutBackend === "manual" && main.settings.shortcut.length > 0
    readonly property bool trayAvailable: main.api && main.api.trayAvailable()
    readonly property string shortcutCommand: "tessera-desktop --quick"
    readonly property string shortcutState: main.settings.shortcutState || ""
    readonly property string shortcutText: {
        const shortcut = main.settings.shortcut || ""
        if (main.recordingShortcut) {
            return main.recordedShortcut.length > 0 ? main.recordedShortcut : qsTr("Press the keys, Enter to keep, Esc to cancel")
        }
        if (shortcut.length === 0) {
            return qsTr("No shortcut")
        }
        switch (shortcutState) {
        case "pending":
            return qsTr("Waiting for your answer in the desktop dialog…")
        case "bound":
            return main.settings.shortcutManaged ? qsTr("%1, set by your system configuration").arg(main.settings.shortcutActive || shortcut) : main.settings.shortcutActive || shortcut
        case "manual":
            return qsTr("Bind %1 in your desktop settings").arg(shortcut)
        case "off":
            switch (main.settings.shortcutReason) {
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

    TesseraPalette { id: theme }

    ScrollView {
        id: settingsScroll
        objectName: "settingsScroll"
        anchors.fill: parent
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
            width: Math.min(settingsScroll.availableWidth, theme.pageWidth)
            x: Math.max(0, (settingsScroll.availableWidth - width) / 2)
            spacing: theme.spaceXl

            Label { text: qsTr("General"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold }
            SettingsCard {
                SettingsRow {
                    label: qsTr("Open Tessera with")
                    Label {
                        objectName: "shortcutValue"
                        Layout.alignment: Qt.AlignVCenter
                        Layout.maximumWidth: 300
                        text: settingsRoot.shortcutText
                        color: main.recordingShortcut ? theme.highlight : (main.settings.shortcutManaged ? theme.warning : theme.windowText)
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
                Item {
                    id: shortcutRecorder
                    objectName: "shortcutRecorder"
                    visible: main.recordingShortcut
                    focus: main.recordingShortcut
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 1
                    Accessible.role: Accessible.EditableText
                    Accessible.name: settingsRoot.shortcutText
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
                        text: qsTr("Try again")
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
                    label: main.settings.autostartManaged ? qsTr("Start at login: set by your system configuration") : qsTr("Start at login")
                    ToggleSwitch {
                        objectName: "autostartToggle"
                        Layout.alignment: Qt.AlignVCenter
                        enabled: !main.settings.autostartManaged
                        checked: main.settings.autostart
                        onToggled: main.api.setAutostart(!main.settings.autostart)
                    }
                }
                SettingsDivider { visible: settingsRoot.trayAvailable }
                SettingsRow {
                    visible: settingsRoot.trayAvailable
                    label: qsTr("Show icon in the tray")
                    ToggleSwitch {
                        objectName: "trayIconToggle"
                        Layout.alignment: Qt.AlignVCenter
                        checked: main.settings.trayIcon
                        onToggled: main.api.setTrayIcon(!main.settings.trayIcon)
                    }
                }
                SettingsDivider {}
                SettingsActionRow {
                    id: languagePicker
                    objectName: "languagePicker"
                    text: qsTr("Language")
                    value: main.currentLanguageLabel()
                    trailing: "▾"
                    onClicked: languageMenu.popup(languagePicker, languagePicker.width - languageMenu.width, languagePicker.height)
                }
                SettingsDivider {}
                SettingsActionRow {
                    objectName: "settingsQuit"
                    text: qsTr("Quit Tessera")
                    trailing: ""
                    onClicked: main.api.quitApp()
                }
            }

            Label { text: qsTr("Security"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsChoiceRow {
                    compact: main.width < 980
                    label: qsTr("Lock after")
                    options: main.lockChoices
                    currentValue: main.settings.lockAfter
                    prefix: "lockAfter"
                    onPicked: value => main.api.setLockAfter(value)
                }
                SettingsDivider {}
                SettingsRow {
                    label: qsTr("Lock when the screen locks or the computer sleeps")
                    ToggleSwitch {
                        objectName: "lockOnScreenLockToggle"
                        Layout.alignment: Qt.AlignVCenter
                        checked: main.settings.lockOnScreenLock
                        onToggled: main.api.setLockOnScreenLock(!main.settings.lockOnScreenLock)
                    }
                }
                SettingsDivider {}
                SettingsChoiceRow {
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
                    text: qsTr("Change master password")
                    onClicked: main.openChangePassword()
                }
            }

            Label { text: qsTr("Sync and devices"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsRow {
                    label: main.statusSummary()
                    labelColor: main.status.syncError ? theme.danger : theme.placeholderText
                }
                SettingsDivider {}
                SettingsRow {
                    label: main.listen.managed ? qsTr("Let other devices connect to this computer: set by your system configuration") : qsTr("Let other devices connect to this computer")
                    ToggleSwitch {
                        objectName: "listenToggle"
                        Layout.alignment: Qt.AlignVCenter
                        enabled: !main.listen.managed
                        checked: main.listen.enabled
                        onToggled: main.api.setListen(!main.listen.enabled)
                    }
                }
            }

            Label { text: qsTr("Appearance"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsChoiceRow {
                    compact: main.width < 980
                    label: qsTr("Theme")
                    options: main.themeChoices
                    currentValue: main.settings.theme || "system"
                    prefix: "theme"
                    onPicked: value => main.api.setTheme(value)
                }
                SettingsDivider {}
                SettingsRow {
                    label: qsTr("Website icons")
                    ToggleSwitch {
                        objectName: "websiteIconsToggle"
                        Layout.alignment: Qt.AlignVCenter
                        checked: main.settings.websiteIcons
                        onToggled: main.api.setWebsiteIcons(!main.settings.websiteIcons)
                    }
                }
            }

            Label { text: qsTr("Passwords"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsChoiceRow {
                    compact: main.width < 980
                    label: qsTr("Generator style")
                    options: main.generatorStyles
                    currentValue: main.settings.generatorStyle
                    prefix: "generatorStyle"
                    onPicked: value => main.api.setGenerator(value, main.settings.generatorLength)
                }
                SettingsDivider {}
                SettingsChoiceRow {
                    compact: main.width < 980
                    label: qsTr("Length")
                    options: main.generatorLengthOptions()
                    currentValue: main.settings.generatorLength
                    prefix: "generatorLength"
                    numeric: true
                    onPicked: value => main.api.setGenerator(main.settings.generatorStyle, value)
                }
            }

            Label { text: qsTr("Backup"); color: theme.windowText; font.pixelSize: theme.fontLarge; font.weight: Font.DemiBold; Layout.topMargin: theme.spaceS }
            SettingsCard {
                SettingsActionRow {
                    objectName: "backupOpen"
                    text: qsTr("Import and export")
                    onClicked: main.selectSection("importExport")
                }
            }
            Item { Layout.preferredHeight: 8 }
        }
    }
    TesseraMenu {
        id: languageMenu
        objectName: "languageMenu"
        Instantiator {
            model: main.languages
            delegate: TesseraMenuItem {
                required property var modelData
                objectName: "language:" + modelData[0]
                text: modelData[1]
                checkable: true
                checked: (main.settings.language || "system") === modelData[0]
                onTriggered: main.api.setLanguage(modelData[0])
            }
            onObjectAdded: (index, object) => languageMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => languageMenu.removeItem(object)
        }
    }
}
