import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: pairing
    required property var main
    readonly property bool active: main.visible && main.status.known === true && !!main.status.vault && main.status.unlocked === true
    property var request: null
    property var shown: ({ "code": "", "name": "" })
    property var answered: ({})

    function groupedCode(code) {
        return code.length === 6 ? code.slice(0, 3) + " " + code.slice(3) : code
    }

    function remember(asked) {
        const next = Object.assign({}, answered)
        next[asked.code] = asked.name
        answered = next
    }

    function offer(requests) {
        if (!active) {
            return
        }
        const waiting = requests || []
        if (request !== null) {
            if (!waiting.some(asked => asked.code === request.code)) {
                remember(request)
                request = null
                dialog.close()
                main.showMessage(qsTr("This pairing request has expired. Ask again from the browser."), true)
            }
            return
        }
        const next = waiting.find(asked => answered[asked.code] === undefined)
        if (next) {
            request = next
            shown = next
            dialog.open()
        }
    }

    function answer(allow) {
        if (request === null) {
            return
        }
        const asked = request
        remember(asked)
        request = null
        main.api.answerBrowser(asked.code, allow)
    }

    function finished(result) {
        const name = answered[result.code] || ""
        if (result.error) {
            main.showMessage(result.error, true)
        } else if (result.allow) {
            main.showMessage(qsTr("Browser paired: %1").arg(name), false)
        } else {
            main.showMessage(qsTr("Browser not paired: %1").arg(name), false)
        }
    }

    function reset() {
        request = null
        answered = ({})
        dialog.close()
    }

    onActiveChanged: if (!active) reset()

    Connections {
        target: pairing.main.api
        ignoreUnknownSignals: true
        function onScreenReady(screen, data) {
            if (screen === "browserRequests") {
                pairing.offer(JSON.parse(data))
            } else if (screen === "browserAnswer") {
                pairing.finished(JSON.parse(data))
            }
        }
    }

    Timer {
        objectName: "browserRequestsTimer"
        interval: 2000
        repeat: true
        triggeredOnStart: true
        running: pairing.active
        onTriggered: pairing.main.api.loadBrowserRequests()
    }

    TesseraPalette { id: theme }

    AppDialog {
        id: dialog
        objectName: "browserPairingDialog"
        title: qsTr("Allow this browser?")
        acceptText: qsTr("Allow")
        rejectText: qsTr("Don't allow")
        acceptObjectName: "browserPairingAllow"
        rejectObjectName: "browserPairingRefuse"
        rejectFocused: true
        onAcceptRequested: pairing.answer(true)
        onRejected: pairing.answer(false)

        BrowserIcon {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: theme.spaceS
            size: 48
            name: pairing.shown.name
        }
        Label {
            objectName: "browserPairingName"
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: pairing.shown.name
            color: theme.windowText
            font.pixelSize: theme.fontLarge
            font.weight: Font.DemiBold
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
            maximumLineCount: 2
            elide: Text.ElideRight
        }
        Rectangle {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: theme.spaceXs
            Layout.preferredWidth: codeLabel.implicitWidth + 2 * theme.spaceHuge
            Layout.preferredHeight: codeLabel.implicitHeight + 2 * theme.spaceL
            radius: theme.radiusM
            color: theme.base
            border.width: 1
            border.color: theme.mid
            Label {
                id: codeLabel
                objectName: "browserPairingCode"
                anchors.centerIn: parent
                text: pairing.groupedCode(pairing.shown.code)
                color: theme.windowText
                font.family: "monospace"
                font.pixelSize: theme.fontDisplay
                font.weight: Font.DemiBold
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }
        }
        Label {
            Layout.fillWidth: true
            Layout.topMargin: theme.spaceXs
            horizontalAlignment: Text.AlignHCenter
            text: qsTr("Allow it only if your browser's Tessera window shows the same code.")
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
            wrapMode: Text.WordWrap
        }
    }
}
