import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    property bool active: false
    property bool embedded: false
    property bool ownBack: true
    readonly property real contentHeight: column.implicitHeight
    property string mode: "code"
    property string linkError: ""
    property bool linkBusy: false
    readonly property var join: main.join
    readonly property string stage: join.failed ? "failed" : join.stage || "starting"
    readonly property bool arriving: stage === "confirm" || stage === "copying" || stage === "joined"
    property real codeHeight: 0
    readonly property int submitHeight: embedded ? 38 : theme.controlHeight
    readonly property int textAlignment: embedded ? Text.AlignLeft : Text.AlignHCenter
    property bool told: false
    readonly property bool telling: !told && !arriving && main.listen.permission === "asks"
    readonly property string shownMode: arriving ? "progress" : telling ? "network" : mode
    signal backRequested()

    function goBack() {
        if (page.mode === "code") {
            page.backRequested()
        } else {
            page.mode = "code"
        }
    }
    function start() {
        told = true
        main.join = ({})
        main.api.joinStart()
        main.api.lookForCamera()
    }
    function goOn() {
        main.beginSetupStep()
        start()
    }
    function startOver() {
        main.join = ({})
        main.api.joinStop()
        main.api.joinStart()
    }
    function clear() {
        linkField.text = ""
        linkError = ""
        linkBusy = false
        mode = "code"
        connectionHelp.open = false
    }
    function openLink(text) {
        const link = text.trim()
        if (linkBusy) {
            return
        }
        if (link.length === 0) {
            linkError = qsTr("Paste the link from the other device first")
            linkField.field.forceActiveFocus()
            return
        }
        linkError = ""
        linkBusy = true
        main.api.joinLink(link)
    }
    function scanned(text) {
        const code = text.toLowerCase()
        if (code.indexOf("tessera://join/") === 0) {
            cameraScanner.problem = qsTr("This is the code of another new device. Scan the code of a device that already has your vault.")
        } else if (code.indexOf("tessera://pair?") !== 0) {
            cameraScanner.problem = qsTr("This is not a Tessera code.")
        } else {
            mode = "link"
            linkField.text = text
            openLink(text)
        }
    }

    onActiveChanged: {
        if (active) {
            told = false
            main.api.loadListen()
            if (!telling) {
                start()
            }
        } else {
            clear()
            main.api.joinStop()
        }
    }

    TesseraPalette { id: theme }

    Connections {
        target: page.main
        function onJoinLinkAnswered(data) {
            page.linkBusy = false
            page.linkError = data && data.failed ? data.failed : ""
            if (page.linkError.length === 0) {
                page.main.api.requestStatus()
            }
        }
    }
    Timer {
        interval: 700
        repeat: true
        running: page.active && !page.telling && page.stage !== "failed" && page.stage !== "joined"
        onTriggered: page.main.api.joinStatus()
    }
    Timer {
        interval: 5000
        repeat: true
        running: page.active && !page.telling && page.mode === "code" && !page.arriving
        onTriggered: page.main.api.lookForCamera()
    }
    Timer {
        interval: 40000
        running: page.active && !page.embedded && page.stage === "waiting" && page.mode === "code"
        onTriggered: connectionHelp.open = true
    }
    onStageChanged: if (active && stage === "joined") main.api.requestStatus()

    Flickable {
        id: scroll
        anchors.fill: parent
        contentWidth: width
        contentHeight: Math.max(height, column.implicitHeight)
        interactive: !page.embedded
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: TesseraScrollBar {}

        ColumnLayout {
            id: column
            width: page.embedded ? scroll.width : Math.min(480, scroll.width - 2 * theme.spaceXxl)
            x: (scroll.width - width) / 2
            y: page.embedded ? 0 : Math.max(0, (scroll.contentHeight - implicitHeight) / 2)
            spacing: theme.spaceL

            OverlayButton {
                objectName: "joinBack"
                visible: page.embedded && page.ownBack && !page.arriving
                variant: "quiet"
                flush: true
                iconName: "back"
                text: qsTr("Back")
                Layout.alignment: Qt.AlignLeft
                onClicked: page.goBack()
            }

            Label {
                objectName: "joinTitle"
                Layout.fillWidth: true
                horizontalAlignment: page.textAlignment
                wrapMode: Text.WordWrap
                text: page.stage === "confirm" ? qsTr("Confirm on %1").arg(page.join.host)
                    : page.stage === "copying" ? qsTr("Copying your vault from %1…").arg(page.join.host)
                    : page.stage === "joined" ? qsTr("Your vault is on this computer")
                    : qsTr("Join your vault")
                color: theme.windowText
                font.pixelSize: page.embedded ? theme.fontTitle : theme.fontHeadline
                font.weight: Font.DemiBold
            }

            NetworkStep {
                objectName: "joinNetworkMode"
                visible: page.shownMode === "network"
                main: page.main
                buttonHeight: page.submitHeight
                onUnderstood: page.goOn()
            }

            ColumnLayout {
                objectName: "joinCodeMode"
                visible: page.shownMode === "code"
                onImplicitHeightChanged: if (visible && page.stage === "waiting") page.codeHeight = implicitHeight
                Layout.fillWidth: true
                spacing: page.embedded ? theme.spaceM : theme.spaceL

                Label {
                    id: instruction
                    objectName: "joinInstruction"
                    visible: page.stage === "waiting" || page.stage === "starting"
                    Layout.fillWidth: true
                    horizontalAlignment: page.textAlignment
                    wrapMode: Text.WordWrap
                    text: qsTr("On your phone or another device that already has your vault, open Devices, choose Add a device and scan this code.")
                    color: theme.windowText
                    font.pixelSize: theme.fontBody
                }
                NetworkNote {
                    id: networkLine
                    main: page.main
                    visible: sentence.length > 0 && instruction.visible
                    horizontalAlignment: page.textAlignment
                }
                Label {
                    id: noteLine
                    objectName: "joinNote"
                    visible: text.length > 0
                    Layout.fillWidth: true
                    horizontalAlignment: page.textAlignment
                    wrapMode: Text.WordWrap
                    text: page.join.note === "declined" ? qsTr("The other device did not add this computer. To try again, scan the new code.")
                        : page.join.note === "lost" ? qsTr("The connection was lost before your vault arrived. Scan the new code to try again.")
                        : page.join.note === "failed" ? page.join.detail || ""
                        : ""
                    color: theme.warningText
                    font.pixelSize: theme.fontSmall
                }
                Item {
                    visible: page.stage === "waiting" || page.stage === "starting"
                    Layout.fillWidth: true
                    Layout.preferredHeight: joinQr.limit
                    QrCode {
                        id: joinQr
                        anchors.centerIn: parent
                        visible: page.stage === "waiting"
                        codeObjectName: "joinQr"
                        name: qsTr("Code to scan with the device that has your vault")
                        rows: page.join.link && page.main.api ? page.main.api.qrMatrix(page.join.link) : ""
                        limit: page.embedded ? Math.min(320, page.width - 2 * theme.spaceHuge) : Math.max(200, Math.min(400, page.height - 220 - instruction.implicitHeight - (networkLine.visible ? networkLine.implicitHeight + theme.spaceL : 0) - (noteLine.visible ? noteLine.implicitHeight + theme.spaceL : 0)))
                    }
                    TesseraBusyIndicator {
                        visible: page.stage === "starting"
                        running: visible
                        anchors.centerIn: parent
                        width: 28
                        height: 28
                    }
                }
                Label {
                    objectName: "joinProblem"
                    visible: page.stage === "no-network" || page.stage === "expired" || page.stage === "failed"
                    Layout.fillWidth: true
                    Layout.topMargin: page.embedded ? 0 : theme.spaceXxl
                    Layout.bottomMargin: theme.spaceS
                    horizontalAlignment: page.textAlignment
                    wrapMode: Text.WordWrap
                    text: page.stage === "no-network" ? qsTr("This computer is not connected to a network. Connect it to the same network as the device that has your vault, and the code appears here.")
                        : page.stage === "expired" ? qsTr("The code was hidden because nobody scanned it for a while.")
                        : page.join.failed || ""
                    color: page.stage === "failed" ? theme.danger : theme.windowText
                    font.pixelSize: theme.fontBody
                }
                OverlayButton {
                    objectName: "joinRetry"
                    visible: page.stage === "expired" || page.stage === "failed"
                    variant: "primary"
                    Layout.alignment: Qt.AlignHCenter
                    Layout.fillWidth: page.embedded
                    Layout.preferredHeight: page.submitHeight
                    text: page.stage === "expired" ? qsTr("Show a new code") : qsTr("Try again")
                    onClicked: page.stage === "expired" ? page.main.api.joinRenew() : page.start()
                }
                Label {
                    objectName: "joinSameNetwork"
                    visible: page.stage === "waiting" || page.stage === "starting"
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: qsTr("Both devices need to be on the same network. The code renews itself.")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
                OverlayButton {
                    objectName: "joinHelp"
                    visible: page.embedded && (page.stage === "waiting" || page.stage === "starting") && !connectionHelp.open
                    variant: "quiet"
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("Nothing happens after scanning?")
                    onClicked: connectionHelp.open = true
                }
                ConnectionHelp { id: connectionHelp; visible: page.stage === "waiting" && (!page.embedded || open); Layout.fillWidth: true }
            }

            CameraScanner {
                id: cameraScanner
                objectName: "joinCamera"
                main: page.main
                visible: page.shownMode === "camera"
                active: page.active && page.shownMode === "camera"
                Layout.fillWidth: true
                limit: page.embedded ? page.width : Math.max(180, Math.min(320, page.height - 260))
                instruction: qsTr("On the device that has your vault, open Devices → Add a device and show its code to this camera.")
                onScanned: text => page.scanned(text)
            }

            ColumnLayout {
                objectName: "joinLinkMode"
                visible: page.shownMode === "link"
                Layout.fillWidth: true
                Layout.minimumHeight: page.embedded ? 0 : Math.min(page.codeHeight, page.height - 160)
                spacing: theme.spaceL

                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: page.textAlignment
                    wrapMode: Text.WordWrap
                    text: qsTr("The device that has your vault shows its link under Devices → Add a device.")
                    color: theme.windowText
                    font.pixelSize: theme.fontBody
                }
                LabeledField {
                    id: linkField
                    objectName: "joinLink"
                    Layout.topMargin: theme.spaceS
                    label: qsTr("Link from the other device")
                    error: page.linkError
                    onAccepted: page.openLink(text)
                    onEdited: page.linkError = ""
                }
                OverlayButton {
                    objectName: "joinLinkSubmit"
                    variant: "primary"
                    Layout.fillWidth: true
                    Layout.preferredHeight: page.submitHeight
                    enabled: !page.linkBusy
                    text: page.linkBusy ? qsTr("Joining…") : qsTr("Join the vault")
                    onClicked: page.openLink(linkField.text)
                }
                Rectangle {
                    visible: !!page.join.link
                    Layout.fillWidth: true
                    Layout.topMargin: theme.spaceXl
                    Layout.bottomMargin: theme.spaceXl
                    implicitHeight: 1
                    color: theme.mid
                }
                RowLayout {
                    visible: !!page.join.link
                    Layout.fillWidth: true
                    spacing: theme.spaceXl
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: qsTr("Or give this computer’s link to the other device")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontBody
                    }
                    OverlayButton {
                        objectName: "joinCopyLink"
                        iconName: "copy"
                        text: confirmed ? qsTr("Copied") : qsTr("Copy link")
                        onClicked: {
                            page.main.api.copyValue(page.join.link, qsTr("Copied"), 0, true)
                            confirm()
                        }
                    }
                }
                Item { Layout.fillHeight: true }
            }

            ColumnLayout {
                objectName: "joinProgress"
                visible: page.shownMode === "progress"
                Layout.fillWidth: true
                spacing: theme.spaceXxl

                Label {
                    objectName: "joinProgressText"
                    Layout.fillWidth: true
                    horizontalAlignment: page.textAlignment
                    wrapMode: Text.WordWrap
                    text: page.stage === "confirm" ? qsTr("%1 scanned the code. Choose Add there, and your vault comes to this computer.").arg(page.join.host)
                        : page.stage === "copying" ? qsTr("Keep both devices on and Tessera open on them.")
                        : ""
                    color: theme.placeholderText
                    font.pixelSize: theme.fontBody
                }
                TesseraBusyIndicator {
                    running: page.shownMode === "progress"
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32
                }
                OverlayButton {
                    objectName: "joinStartOver"
                    visible: page.stage === "confirm"
                    variant: "quiet"
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("Not your device? Start over")
                    onClicked: page.startOver()
                }
            }

            GridLayout {
                id: ways
                objectName: "joinWays"
                readonly property var shown: [bottomBack, useCamera, useLink].filter(button => button.visible)
                visible: !page.arriving && !(page.telling && page.embedded)
                Layout.alignment: Qt.AlignHCenter
                columns: shown.reduce((sum, button) => sum + button.implicitWidth + columnSpacing, -columnSpacing) <= column.width ? 3 : 1
                columnSpacing: theme.spaceM
                rowSpacing: theme.spaceS

                OverlayButton {
                    id: bottomBack
                    objectName: "joinBottomBack"
                    Layout.alignment: Qt.AlignHCenter
                    visible: !page.embedded
                    iconName: "back"
                    text: qsTr("Back")
                    onClicked: page.goBack()
                }
                OverlayButton {
                    id: useCamera
                    objectName: "joinUseCamera"
                    Layout.alignment: Qt.AlignHCenter
                    visible: page.shownMode === "code" && page.main.camera.present === true
                    variant: "quiet"
                    iconName: "camera"
                    text: qsTr("Scan with the camera")
                    onClicked: page.mode = "camera"
                }
                OverlayButton {
                    id: useLink
                    objectName: "joinUseLink"
                    Layout.alignment: Qt.AlignHCenter
                    visible: page.shownMode === "code"
                    variant: "quiet"
                    text: qsTr("Use a link")
                    onClicked: {
                        page.mode = "link"
                        Qt.callLater(() => linkField.field.forceActiveFocus())
                    }
                }
            }
        }
    }
}
