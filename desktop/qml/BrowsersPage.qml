import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

FocusScope {
    id: page
    required property var main
    property var browsers: []
    property var extension: null
    property string asked: ""
    readonly property var rows: {
        const here = extension === null ? [] : extension.found || []
        const same = (browser, found) => browser.name.toLowerCase().indexOf(found.name.toLowerCase()) >= 0
        const paired = browsers.map(browser => Object.assign({}, here.find(found => same(browser, found)), browser, { "paired": true, "program": (here.find(found => same(browser, found)) || browser).name }))
        return paired.concat(here.filter(found => !browsers.some(browser => same(browser, found))).map(found => Object.assign({ "paired": false, "program": found.name }, found)))
    }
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

    function stateText(browser) {
        if (browser.paired && browser.state !== "missing") {
            return pairedText(browser)
        }
        if (browser.state === "installed") {
            return qsTr("The extension is there. Open it from the browser’s toolbar to connect it.")
        }
        if (browser.program === asked) {
            return qsTr("%1 asks whether to add the extension. Then open it from the toolbar.").arg(browser.name)
        }
        if (browser.state === "unknown") {
            return qsTr("If the extension is there, open it from the browser’s toolbar to connect it.")
        }
        if (browser.paired) {
            return qsTr("The extension is no longer in this browser.")
        }
        return browser.installs ? qsTr("The extension is not installed yet.") : qsTr("The extension is not available for this browser yet.")
    }

    function install(browser) {
        asked = browser.program
        main.api.installExtension(browser.program)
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
        asked = ""
        if (visible) {
            browsers = []
            reload()
            main.api.lookForExtension()
            forceActiveFocus()
        }
    }
    Keys.onEscapePressed: closeRequested()

    Connections {
        target: page.main
        function onActiveChanged() {
            if (page.main.active && page.visible) {
                main.api.lookForExtension()
            }
        }
    }

    Connections {
        target: page.main.api
        ignoreUnknownSignals: true
        function onScreenReady(screen, data) {
            if (screen === "browsers") {
                page.browsers = JSON.parse(data) || []
                page.loaded = true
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
        spacing: theme.spaceL

        RowLayout {
            Layout.fillWidth: true
            Layout.bottomMargin: theme.spaceXs
            spacing: theme.spaceM
            OverlayButton {
                objectName: "browsersBack"
                variant: "quiet"
                iconName: "back"
                Layout.preferredWidth: theme.controlHeight
                Accessible.name: qsTr("Back")
                onClicked: page.closeRequested()
                hint: qsTr("Back")
            }
            Label {
                objectName: "browsersTitle"
                Layout.fillWidth: true
                text: qsTr("Browsers")
                color: theme.windowText
                font.pixelSize: theme.fontTitle
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                visible: page.loaded && page.rows.length > 0
                spacing: theme.spaceL
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Tessera fills passwords in the browsers that are connected here.")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.alignment: Qt.AlignTop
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
                        model: page.rows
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
                                        objectName: "browserState:" + modelData.name
                                        Layout.fillWidth: true
                                        wrapMode: Text.WordWrap
                                        text: page.stateText(modelData)
                                        color: theme.placeholderText
                                        font.pixelSize: theme.fontSmall
                                    }
                                }
                                OverlayButton {
                                    objectName: "installExtension:" + modelData.name
                                    visible: modelData.installs === true && (modelData.state === "missing" || !modelData.paired && modelData.state === "unknown")
                                    compact: true
                                    text: qsTr("Install")
                                    Accessible.name: qsTr("Install in %1").arg(modelData.name)
                                    onClicked: page.install(modelData)
                                }
                                OverlayButton {
                                    objectName: "removeBrowser:" + modelData.name
                                    visible: modelData.paired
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
                                visible: index < page.rows.length - 1
                            }
                        }
                    }
                }
            }

            TesseraBusyIndicator {
                objectName: "browsersLoading"
                visible: (!page.loaded || page.rows.length === 0 && page.extension === null) && page.loadError.length === 0
                running: visible
                anchors.centerIn: parent
                width: 24
                height: 24
            }

            EmptyState {
                objectName: "browsersEmpty"
                visible: page.loaded && page.extension !== null && page.rows.length === 0
                anchors.fill: parent
                iconName: "globe"
                text: qsTr("No browsers are paired. Open the Tessera extension in your browser to pair it.")
                actionText: qsTr("How to install it")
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
