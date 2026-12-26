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
        return qsTr("Connected since %1").arg(new Date(Number(browser.added)).toLocaleString(dateLocale, "d MMM yyyy"))
    }

    function stateText(browser) {
        if (browser.apart) {
            return qsTr("%1 is installed as a %2, which keeps it apart from other programs, so Tessera cannot connect to it. Install %1 in the ordinary way to use Tessera in it.").arg(browser.name).arg(browser.apart === "snap" ? "Snap" : "Flatpak")
        }
        if (browser.paired && browser.state !== "missing") {
            return pairedText(browser)
        }
        if (browser.state === "installed") {
            return browser.program === asked ? qsTr("Added, waiting for you to allow it.") : qsTr("The extension is there. Click the puzzle piece in the browser’s toolbar and open Tessera to connect.")
        }
        if (browser.program === asked) {
            return qsTr("%1 asks whether to add the extension. Confirm it there.").arg(browser.name)
        }
        if (browser.paired) {
            return qsTr("The extension is no longer in this browser.")
        }
        return browser.installs ? qsTr("Tessera fills passwords here once the extension is added.") : qsTr("The extension for this browser is coming.")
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

    Timer {
        objectName: "browsersFollow"
        interval: 2000
        repeat: true
        running: page.visible && page.asked.length > 0 && !page.rows.some(browser => browser.paired && browser.program === page.asked && browser.state !== "missing")
        onTriggered: {
            page.main.api.loadBrowsers()
            page.main.api.lookForExtension()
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

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.left: parent.left
                anchors.right: parent.right
                height: Math.min(parent.height, implicitHeight)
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
                    id: browsersCard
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

                    ListView {
                        id: browsersList
                        objectName: "browsersList"
                        anchors.fill: parent
                        clip: true
                        ScrollBar.vertical: TesseraScrollBar { parent: browsersCard; x: parent.width + theme.spaceXs; height: parent.height }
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
                                    text: qsTr("Add to %1").arg(modelData.program)
                                    Accessible.name: qsTr("Add to %1").arg(modelData.program)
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
                text: qsTr("No browser was found on this computer. Tessera looks again when you come back to this page.")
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
