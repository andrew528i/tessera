import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

FocusScope {
    id: page
    required property var main
    property var browsers: []
    property var extension: null
    property var apart: []
    readonly property bool installed: extension !== null && extension.state === "installed"
    property bool loaded: false
    property var removing: null
    property string removeName: ""
    property string removingId: ""
    readonly property string loadError: main.screenErrors["browsers"] || ""
    readonly property var dateLocale: Qt.locale(main.settings.language && main.settings.language !== "system" ? main.settings.language : Qt.locale().name)
    signal closeRequested()

    function reload() {
        loaded = false
        main.api.loadBrowsers()
    }

    function pairedText(browser) {
        return qsTr("Paired %1").arg(new Date(Number(browser.added)).toLocaleString(dateLocale, "d MMM yyyy"))
    }

    function apartText(browser) {
        const kind = browser.kind === "snap" ? "Snap" : "Flatpak"
        return qsTr("%1 is installed as a %2, which keeps it apart from other programs, so Tessera cannot connect to it. Install %1 in the ordinary way to use Tessera in it.").arg(browser.name).arg(kind)
    }

    function askRemove(browser) {
        removing = browser
        removeName = browser.name
        removeDialog.open()
    }

    function confirmRemove() {
        if (removing === null) {
            return
        }
        removingId = removing.id
        main.api.removeBrowser(removing.id)
    }

    function removed(result) {
        if (result.id !== removingId || removing === null) {
            return
        }
        const name = removing.name
        removingId = ""
        removing = null
        if (result.error) {
            main.showMessage(result.error, true)
        } else {
            main.showMessage(qsTr("Browser removed: %1").arg(name), false)
        }
    }

    onVisibleChanged: {
        removeDialog.close()
        removing = null
        removingId = ""
        if (visible) {
            browsers = []
            reload()
            main.api.lookForExtension()
            main.api.lookForBrowsersApart()
            forceActiveFocus()
        }
    }
    Keys.onEscapePressed: closeRequested()

    Connections {
        target: page.main.api
        ignoreUnknownSignals: true
        function onScreenReady(screen, data) {
            if (screen === "browsers") {
                page.browsers = JSON.parse(data) || []
                page.loaded = true
            } else if (screen === "browsersApart") {
                page.apart = JSON.parse(data) || []
            } else if (screen === "extension") {
                page.extension = JSON.parse(data)
            } else if (screen === "browserRemoved") {
                page.removed(JSON.parse(data))
            }
        }
    }

    TesseraPalette { id: theme }

    ColumnLayout {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, theme.pageWidth)
        spacing: theme.cardGap

        PageHeader {
            title: qsTr("Browsers")
            titleObjectName: "browsersTitle"
            back: true
            backObjectName: "browsersBack"
            onBackRequested: page.closeRequested()
        }

        Repeater {
            model: page.apart

            Label {
                required property var modelData
                objectName: "browserApart:" + modelData.name
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: page.apartText(modelData)
                color: theme.placeholderText
                font.pixelSize: theme.fontSmall
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.left: parent.left
                anchors.right: parent.right
                height: Math.min(parent.height, implicitHeight)
                visible: page.loaded && page.browsers.length > 0
                spacing: theme.spaceL
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("To pair another browser, open the Tessera extension in it.")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 64
                    Layout.preferredHeight: browsersList.contentHeight
                    Layout.maximumHeight: Math.max(64, browsersList.contentHeight)
                    onHeightChanged: browsersList.forceLayout()
                    radius: theme.radiusM
                    color: theme.base
                    border.width: 1
                    border.color: theme.mid
                    clip: true

                    ListView {
                        id: browsersList
                        objectName: "browsersList"
                        anchors.fill: parent
                        clip: true
                        ScrollBar.vertical: TesseraScrollBar {}
                        spacing: 0
                        model: page.browsers
                        delegate: Rectangle {
                            required property var modelData
                            required property int index
                            objectName: "browserRow:" + modelData.name
                            width: browsersList.width
                            height: Math.max(64, rowContent.implicitHeight + 2 * theme.spaceXl)
                            color: "transparent"

                            RowLayout {
                                id: rowContent
                                anchors.fill: parent
                                anchors.leftMargin: theme.spaceXxl
                                anchors.rightMargin: theme.spaceXl
                                spacing: theme.spaceL

                                BrowserIcon {
                                    name: modelData.name
                                    size: 32
                                    Layout.alignment: Qt.AlignVCenter
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: theme.spaceXxs
                                    Label {
                                        Layout.fillWidth: true
                                        text: modelData.name
                                        color: theme.windowText
                                        font.pixelSize: theme.fontBody
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }
                                    Label {
                                        objectName: "browserPaired:" + modelData.name
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                        text: page.pairedText(modelData)
                                        color: theme.placeholderText
                                        font.pixelSize: theme.fontSmall
                                    }
                                }
                                OverlayButton {
                                    objectName: "removeBrowser:" + modelData.name
                                    compact: true
                                    variant: "danger"
                                    enabled: page.removingId.length === 0
                                    text: qsTr("Remove")
                                    Accessible.name: qsTr("Remove %1").arg(modelData.name)
                                    onClicked: page.askRemove(modelData)
                                }
                            }
                            Rectangle {
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                height: 1
                                color: theme.mid
                                visible: index < page.browsers.length - 1
                            }
                        }
                    }
                }
            }

            TesseraBusyIndicator {
                objectName: "browsersLoading"
                visible: !page.loaded && page.loadError.length === 0
                running: visible
                anchors.centerIn: parent
                width: 24
                height: 24
            }

            EmptyState {
                objectName: "browsersEmpty"
                visible: page.loaded && page.browsers.length === 0
                anchors.fill: parent
                iconName: "globe"
                text: page.installed ? qsTr("The Tessera extension is in %1. Open it from the browser’s toolbar, and Tessera asks here whether to allow it.").arg(page.extension.browsers.join(", "))
                    : qsTr("No browsers are paired. Open the Tessera extension in your browser to pair it.")
                actionText: page.installed ? "" : qsTr("How to install it")
                actionObjectName: "browsersInstall"
                onActionTriggered: main.api.openUrl("https://github.com/andrew528i/tessera/blob/master/docs/browser.md")
            }

            EmptyState {
                objectName: "browsersError"
                visible: page.loadError.length > 0
                anchors.fill: parent
                iconName: "alert"
                iconColor: theme.warning
                title: qsTr("Could not load")
                text: page.loadError
                actionText: qsTr("Try again")
                actionObjectName: "browsersRetry"
                onActionTriggered: page.reload()
            }
        }
    }

    AppDialog {
        id: removeDialog
        objectName: "removeBrowserDialog"
        title: qsTr("Remove %1?").arg(page.removeName)
        message: qsTr("It can no longer fill logins until you pair it again.")
        acceptText: qsTr("Remove")
        acceptVariant: "danger"
        rejectText: qsTr("Cancel")
        acceptObjectName: "removeBrowserAccept"
        rejectObjectName: "removeBrowserCancel"
        onAcceptRequested: page.confirmRemove()
        onRejected: page.removing = null
    }
}
