import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import "Groups.js" as Groups

Button {
    id: control
    property string variant: "normal"
    property bool iconTile: false
    property bool alignLeft: false
    property bool compact: false
    property int fontSize: compact ? theme.fontCaption : theme.fontBody
    property bool flush: false
    property int elide: Text.ElideRight
    property int iconSize: 16
    property string iconName: ""
    property bool confirmed: false
    property bool invalid: false
    property string hint: ""
    property string shortcut: ""
    property bool hintSuppressed: false
    property bool hintBeside: false
    readonly property string hintLabel: hint.length > 0 ? hint : text.length > 0 ? text : iconLabel()
    readonly property color dangerColor: theme.danger
    readonly property bool primary: variant === "primary"
    readonly property bool danger: variant === "danger"
    readonly property bool dangerQuiet: variant === "dangerQuiet"
    readonly property bool quiet: variant === "quiet"
    readonly property bool selected: variant === "selected"
    readonly property color foreground: !control.enabled ? theme.placeholderText
        : control.primary ? theme.highlightedText
        : control.selected ? theme.windowText
        : control.quiet ? theme.highlight
        : control.danger || control.dangerQuiet ? control.dangerColor : theme.buttonText

    implicitWidth: flush ? contentItem.implicitWidth
        : text.length === 0 ? Math.max(implicitHeight, contentItem.implicitWidth + 2 * theme.spaceM)
        : Math.max(compact ? 64 : 72, contentItem.implicitWidth + (compact ? 2 * theme.spaceL : 2 * theme.spaceXl))
    implicitHeight: iconTile ? 40 : compact ? theme.controlHeightCompact : theme.controlHeight
    padding: flush ? 0 : theme.spaceM
    horizontalPadding: flush ? 0 : theme.spaceL
    focusPolicy: Qt.TabFocus
    hoverEnabled: true
    Accessible.role: Accessible.Button
    Accessible.name: control.text.length > 0 ? control.text : control.hintLabel
    Accessible.description: Groups.shownKeys(control.shortcut)
    Accessible.checkable: control.selected
    Accessible.checked: control.selected
    Keys.onReturnPressed: if (control.enabled) control.clicked()
    Keys.onEnterPressed: if (control.enabled) control.clicked()

    function confirm() {
        confirmed = true
        confirmTimer.restart()
    }

    function iconLabel() {
        const labels = {
            "back": qsTr("Back"),
            "close": qsTr("Close"),
            "copy": qsTr("Copy"),
            "eye": qsTr("Show password"),
            "eyeOff": qsTr("Hide password"),
            "lock": qsTr("Lock"),
            "unlock": qsTr("Unlock"),
            "more": qsTr("More actions"),
            "open": qsTr("Open"),
            "plus": qsTr("New entry"),
            "settings": qsTr("Settings"),
            "sync": qsTr("Sync now")
        }
        return labels[control.iconName] || ""
    }

    TesseraPalette { id: theme }

    Timer {
        id: confirmTimer
        interval: 1500
        onTriggered: control.confirmed = false
    }

    contentItem: Item {
        id: buttonContent
        readonly property bool pictured: control.icon.source.toString().length > 0
        readonly property real besideText: (control.iconName.length > 0 ? control.iconSize + contentRow.spacing : 0)
            + (pictured ? (control.iconTile ? buttonTile.width : control.iconSize) + contentRow.spacing : 0)
        implicitWidth: control.text.length > 0 ? Math.ceil(besideText + buttonLabel.implicitWidth) : Math.max(0, besideText - contentRow.spacing)
        implicitHeight: contentRow.implicitHeight

        Row {
            id: contentRow
            x: control.alignLeft ? theme.spaceXl : (parent.width - width) / 2
            y: (parent.height - height) / 2
            spacing: control.iconTile ? theme.spaceM : theme.spaceXs

            EntryIcon {
                id: buttonTile
                objectName: "buttonIconTile"
                visible: control.iconTile && buttonContent.pictured
                title: control.text
                source: control.icon.source
                size: 30
            }
            Icon {
                objectName: "buttonGlyph"
                visible: control.iconName.length > 0
                anchors.verticalCenter: parent.verticalCenter
                name: control.confirmed ? "check" : control.iconName
                color: control.confirmed ? theme.synced : control.foreground
                size: control.iconSize
            }
            Image {
                objectName: "buttonIcon"
                visible: !control.iconTile && buttonContent.pictured
                opacity: control.enabled ? 1 : 0.45
                source: control.icon.source
                width: visible ? control.iconSize : 0
                height: visible ? control.iconSize : 0
                sourceSize.width: Math.ceil(control.iconSize * Screen.devicePixelRatio)
                sourceSize.height: Math.ceil(control.iconSize * Screen.devicePixelRatio)
                fillMode: Image.PreserveAspectFit
                smooth: true
            }
            Label {
                id: buttonLabel
                width: Math.min(implicitWidth, Math.max(0, buttonContent.width - (control.alignLeft ? theme.spaceXl : 0) - buttonContent.besideText))
                visible: control.text.length > 0
                text: control.text
                horizontalAlignment: control.alignLeft ? Text.AlignLeft : Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                elide: control.elide
                color: control.foreground
                font.pixelSize: control.fontSize
                font.weight: control.primary || control.selected || control.danger ? Font.DemiBold : Font.Normal
            }
        }
    }

    background: Rectangle {
        radius: theme.radiusS
        border.width: control.activeFocus && theme.keyboard && !control.primary ? 2 : control.selected ? 1 : ((control.primary && control.enabled) || control.quiet || control.dangerQuiet ? 0 : 1)
        border.color: control.activeFocus && theme.keyboard ? theme.highlight
            : control.invalid ? theme.danger
            : control.selected ? theme.highlight
            : control.danger && control.enabled ? Qt.rgba(control.dangerColor.r, control.dangerColor.g, control.dangerColor.b, 0.42)
            : theme.mid
        color: control.quiet || control.dangerQuiet ? (control.pressed ? theme.mid : control.hovered ? theme.midlight : "transparent")
            : !control.enabled ? (control.primary ? theme.mid : theme.button)
            : control.selected && control.pressed ? Qt.rgba(theme.highlight.r, theme.highlight.g, theme.highlight.b, 0.32)
            : control.selected && control.hovered ? Qt.rgba(theme.highlight.r, theme.highlight.g, theme.highlight.b, 0.28)
            : control.selected ? Qt.rgba(theme.highlight.r, theme.highlight.g, theme.highlight.b, 0.22)
            : control.primary && control.pressed ? Qt.darker(theme.highlight, 1.15)
            : control.primary && control.hovered ? Qt.lighter(theme.highlight, 1.08)
            : control.primary ? theme.highlight
            : control.danger && control.pressed ? Qt.rgba(control.dangerColor.r, control.dangerColor.g, control.dangerColor.b, 0.24)
            : control.danger && control.hovered ? Qt.rgba(control.dangerColor.r, control.dangerColor.g, control.dangerColor.b, 0.16)
            : control.danger ? Qt.rgba(control.dangerColor.r, control.dangerColor.g, control.dangerColor.b, 0.10)
            : control.pressed ? theme.mid
            : control.hovered ? theme.midlight : theme.button

        Rectangle {
            visible: control.primary && control.activeFocus && theme.keyboard
            anchors.fill: parent
            anchors.margins: 2
            radius: parent.radius - 2
            color: "transparent"
            border.width: 2
            border.color: theme.highlightedText
        }
    }

    Loader {
        objectName: "buttonHintLoader"
        active: !control.hintSuppressed && (control.hovered && !control.pressed || control.visualFocus)
            && (control.text.length === 0 || control.shortcut.length > 0 || control.hint.length > 0 && control.hint !== control.text)
        sourceComponent: Hint {
            objectName: "buttonHint"
            parent: control
            target: control
            beside: control.hintBeside
            label: control.hintLabel
            keys: control.shortcut
            wanted: true
        }
    }
}
