import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: card

    property string title: ""
    property var fields: ({})
    property var face: ({ "label": "", "start": "#23262b", "end": "#454b55" })
    property bool back: false
    property bool numberShown: false
    property bool backShown: false
    readonly property color ink: "#ffffff"
    readonly property color faded: Qt.rgba(1, 1, 1, 0.7)

    signal copyRequested(var field)

    implicitWidth: 340
    implicitHeight: Math.round(width / 1.586)

    function shownValue(name) {
        const field = fields[name]
        const shown = name === "card.number" ? numberShown : backShown
        return field ? (shown ? field.shown : field.masked) : ""
    }

    component Labeled: Item {
        id: labeled
        property string name: ""
        property string label: ""
        property string text: ""
        visible: !!card.fields[name]
        implicitWidth: column.implicitWidth
        implicitHeight: column.implicitHeight
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("Copy %1").arg(labeled.label)
        Accessible.onPressAction: card.copyRequested(card.fields[labeled.name])

        ColumnLayout {
            id: column
            anchors.fill: parent
            spacing: 1

            Label {
                text: labeled.label.toUpperCase()
                color: card.faded
                font.pixelSize: 8
                font.letterSpacing: 1
            }
            Label {
                objectName: "cardValue:" + labeled.name
                Layout.fillWidth: true
                text: labeled.text
                color: card.ink
                font.family: "monospace"
                font.pixelSize: 13
                elide: Text.ElideRight
            }
        }
        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: card.copyRequested(card.fields[labeled.name]) }
    }

    component Reveal: AbstractButton {
        id: reveal
        property bool shown: false
        property string what: ""
        objectName: "cardReveal"
        implicitWidth: 28
        implicitHeight: 28
        hoverEnabled: true
        focusPolicy: Qt.StrongFocus
        Accessible.role: Accessible.Button
        Accessible.name: shown ? qsTr("Hide %1").arg(what) : qsTr("Show %1").arg(what)
        ToolTip.visible: hovered
        ToolTip.delay: 500
        ToolTip.text: Accessible.name
        contentItem: Item {
            Icon {
                anchors.centerIn: parent
                name: reveal.shown ? "eyeOff" : "eye"
                color: reveal.hovered || reveal.activeFocus ? card.ink : card.faded
            }
        }
        background: Rectangle {
            radius: height / 2
            color: reveal.hovered ? Qt.rgba(1, 1, 1, 0.14) : "transparent"
            border.width: reveal.activeFocus ? 1 : 0
            border.color: card.ink
        }
    }

    Flipable {
        id: flipable
        anchors.fill: parent

        transform: Rotation {
            origin.x: flipable.width / 2
            origin.y: flipable.height / 2
            axis { x: 0; y: 1; z: 0 }
            angle: card.back ? 180 : 0
            Behavior on angle { NumberAnimation { duration: 380; easing.type: Easing.InOutQuad } }
        }

        front: Rectangle {
            objectName: "cardFront"
            anchors.fill: parent
            radius: 14
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: card.face.start }
                GradientStop { position: 1; color: card.face.end }
            }

            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: card.back = true }

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16

                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        Layout.fillWidth: true
                        text: card.title
                        elide: Text.ElideRight
                        color: card.ink
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                    }
                    Label {
                        text: card.face.label
                        color: card.ink
                        font.pixelSize: 15
                        font.weight: Font.Black
                        font.italic: true
                    }
                }
                Canvas {
                    id: chip
                    Layout.preferredWidth: 38
                    Layout.preferredHeight: 29
                    onPaint: {
                        const context = getContext("2d")
                        const left = width * 0.34
                        const right = width * 0.66
                        const top = height * 0.24
                        const bottom = height * 0.76
                        const fill = context.createLinearGradient(0, 0, width, height)
                        fill.addColorStop(0, "#f1dca5")
                        fill.addColorStop(0.5, "#c9a04d")
                        fill.addColorStop(1, "#e4c77f")
                        context.clearRect(0, 0, width, height)
                        context.fillStyle = fill
                        context.beginPath()
                        context.roundedRect(0, 0, width, height, 6, 6)
                        context.fill()
                        context.strokeStyle = "rgba(122, 90, 28, 0.75)"
                        context.lineWidth = 1
                        context.beginPath()
                        context.roundedRect(left, top, right - left, bottom - top, 3, 3)
                        for (const y of [height / 3, height * 2 / 3]) {
                            context.moveTo(0, y)
                            context.lineTo(left, y)
                            context.moveTo(right, y)
                            context.lineTo(width, y)
                        }
                        context.moveTo(width / 2, 0)
                        context.lineTo(width / 2, top)
                        context.moveTo(width / 2, bottom)
                        context.lineTo(width / 2, height)
                        context.stroke()
                    }
                }
                Item { Layout.fillHeight: true }
                RowLayout {
                    Layout.fillWidth: true
                    visible: !!card.fields["card.number"]
                    Label {
                        objectName: "cardValue:card.number"
                        Layout.fillWidth: true
                        text: card.shownValue("card.number")
                        color: card.ink
                        font.family: "monospace"
                        font.pixelSize: 17
                        font.letterSpacing: 1
                        elide: Text.ElideRight
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("Copy %1").arg(card.fields["card.number"] ? card.fields["card.number"].label : "")
                        Accessible.onPressAction: card.copyRequested(card.fields["card.number"])
                        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: card.copyRequested(card.fields["card.number"]) }
                    }
                    Reveal {
                        shown: card.numberShown
                        what: card.fields["card.number"] ? card.fields["card.number"].label : ""
                        onClicked: card.numberShown = !card.numberShown
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 16
                    Labeled { name: "card.holder"; label: qsTr("Card holder"); text: (card.fields["card.holder"] || {}).value ? card.fields["card.holder"].value.toUpperCase() : ""; Layout.fillWidth: true }
                    Labeled { name: "card.expiry"; label: qsTr("Expires"); text: card.fields["card.expiry"] ? card.fields["card.expiry"].shown : "" }
                }
            }
        }

        back: Rectangle {
            objectName: "cardBack"
            anchors.fill: parent
            radius: 14
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: card.face.end }
                GradientStop { position: 1; color: card.face.start }
            }

            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: card.back = false }

            ColumnLayout {
                anchors.fill: parent
                anchors.topMargin: 18
                anchors.bottomMargin: 14
                spacing: 12

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 34
                    color: Qt.rgba(0, 0, 0, 0.8)
                }
                RowLayout {
                    Layout.leftMargin: 16
                    Layout.rightMargin: 16
                    visible: !!card.fields["card.cvv"]
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 32
                        radius: 3
                        color: "#f3f1ea"
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("Copy %1").arg(qsTr("CVV"))
                        Accessible.onPressAction: card.copyRequested(card.fields["card.cvv"])
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 10
                            anchors.rightMargin: 10
                            Label { Layout.fillWidth: true; text: qsTr("CVV"); color: "#6b6b6b"; font.pixelSize: 9; font.letterSpacing: 1 }
                            Label {
                                objectName: "cardValue:card.cvv"
                                text: card.shownValue("card.cvv")
                                color: "#1a1a1a"
                                font.family: "monospace"
                                font.pixelSize: 15
                                font.italic: true
                            }
                        }
                        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: card.copyRequested(card.fields["card.cvv"]) }
                    }
                    Reveal {
                        objectName: "cardRevealBack"
                        shown: card.backShown
                        what: [card.fields["card.cvv"], card.fields["card.pin"]].filter(field => !!field).map(field => field.label).join(", ")
                        onClicked: card.backShown = !card.backShown
                    }
                }
                Labeled {
                    Layout.leftMargin: 16
                    name: "card.pin"
                    label: qsTr("PIN")
                    text: card.shownValue("card.pin")
                }
                Item { Layout.fillHeight: true }
            }
        }
    }
}
