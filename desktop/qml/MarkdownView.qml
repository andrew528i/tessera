import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: view
    property var document: ({ "blocks": [], "links": [] })
    property int fontSize: theme.fontBody
    property bool interactive: false
    signal linkRequested(var link)
    signal taskToggled(int line, bool done, string text)
    spacing: theme.spaceL
    onDocumentChanged: {
        const blocks = view.document.blocks || []
        if (shownBlocks.count > blocks.length) {
            shownBlocks.remove(blocks.length, shownBlocks.count - blocks.length)
        }
        grow()
    }
    Component.onCompleted: grow()

    function grow() {
        const blocks = view.document.blocks || []
        const end = Math.min(blocks.length, shownBlocks.count + 20)
        for (let at = shownBlocks.count; at < end; ++at) {
            shownBlocks.append({ "at": at })
        }
        if (end < blocks.length) {
            growTimer.restart()
        }
    }

    ListModel { id: shownBlocks }

    Timer {
        id: growTimer
        interval: 0
        onTriggered: view.grow()
    }

    TesseraPalette { id: theme }

    FontMetrics {
        id: metrics
        font.pixelSize: view.fontSize
    }

    function headingSize(level) {
        return level === 1 ? theme.fontHeadline : level === 2 ? theme.fontTitle : level === 3 ? theme.fontLarge : view.fontSize
    }

    function bullet(level) {
        return ["\u2022", "\u25e6", "\u25aa"][level % 3]
    }

    function linkShown(link) {
        const found = link.length > 0 ? view.document.links[Number(link)] : null
        return found ? found.shown : ""
    }

    function activate(link) {
        const found = view.document.links[Number(link)]
        if (found && found.target) {
            view.linkRequested(found)
        }
    }

    component RichLine: TextEdit {
        Layout.fillWidth: true
        readOnly: true
        selectByMouse: true
        activeFocusOnTab: false
        textFormat: TextEdit.RichText
        wrapMode: TextEdit.Wrap
        color: theme.windowText
        selectionColor: theme.highlight
        selectedTextColor: theme.highlightedText
        font.pixelSize: view.fontSize
        Accessible.role: Accessible.StaticText
        onLinkActivated: link => view.activate(link)
        ToolTip.visible: view.linkShown(hoveredLink).length > 0
        ToolTip.text: view.linkShown(hoveredLink)
        ToolTip.delay: 400

        HoverHandler {
            cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.IBeamCursor
        }
    }

    Repeater {
        model: shownBlocks

        Loader {
            id: block
            required property int at
            readonly property var modelData: view.document.blocks[at]
            Layout.fillWidth: true
            Layout.topMargin: at > 0 && modelData.kind === "heading" ? (modelData.level <= 2 ? theme.spaceXl : theme.spaceS) : 0
            sourceComponent: ({
                "heading": heading,
                "paragraph": paragraph,
                "list": list,
                "quote": quote,
                "code": code,
                "table": table,
                "rule": rule
            })[modelData.kind] || null

            Component {
                id: heading
                RichLine {
                    objectName: "markdownHeading"
                    text: block.modelData.html
                    font.pixelSize: view.headingSize(block.modelData.level)
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                    Accessible.name: block.modelData.text
                }
            }
            Component {
                id: paragraph
                RichLine {
                    objectName: "markdownParagraph"
                    text: block.modelData.html
                    Accessible.name: block.modelData.text
                }
            }
            Component {
                id: quote
                Rectangle {
                    objectName: "markdownQuote"
                    implicitHeight: quoteText.implicitHeight + 2 * theme.spaceM
                    radius: theme.radiusS
                    color: Qt.rgba(theme.markup.r, theme.markup.g, theme.markup.b, 0.1)

                    Rectangle {
                        anchors.left: parent.left
                        anchors.top: parent.top
                        anchors.bottom: parent.bottom
                        width: 3
                        radius: 1.5
                        color: theme.markup
                    }
                    RichLine {
                        id: quoteText
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: theme.spaceXl + theme.spaceXxs
                        anchors.rightMargin: theme.spaceXl
                        text: block.modelData.html
                        color: theme.placeholderText
                        Accessible.name: block.modelData.text
                    }
                }
            }
            Component {
                id: code
                Rectangle {
                    objectName: "markdownCode"
                    implicitHeight: codeFlick.implicitHeight + 2 * theme.spaceL
                    radius: theme.radiusS
                    color: theme.midlight
                    border.width: 1
                    border.color: theme.mid

                    Flickable {
                        id: codeFlick
                        objectName: "markdownCodeScroll"
                        anchors.fill: parent
                        anchors.margins: theme.spaceL
                        anchors.leftMargin: theme.spaceXl
                        anchors.rightMargin: theme.spaceXl
                        implicitHeight: codeText.implicitHeight + (interactive ? theme.spaceM : 0)
                        contentWidth: codeText.implicitWidth
                        contentHeight: codeText.implicitHeight
                        flickableDirection: Flickable.HorizontalFlick
                        interactive: contentWidth > width
                        boundsBehavior: Flickable.StopAtBounds
                        clip: true
                        ScrollBar.horizontal: TesseraScrollBar {
                            policy: codeFlick.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                        }

                        TextEdit {
                            id: codeText
                            readOnly: true
                            selectByMouse: true
                            activeFocusOnTab: false
                            textFormat: TextEdit.PlainText
                            wrapMode: TextEdit.NoWrap
                            text: block.modelData.text
                            color: theme.windowText
                            selectionColor: theme.highlight
                            selectedTextColor: theme.highlightedText
                            font.family: "monospace"
                            font.pixelSize: theme.fontSmall
                            Accessible.role: Accessible.StaticText
                            Accessible.name: block.modelData.text
                        }
                    }
                }
            }
            Component {
                id: rule
                Item {
                    objectName: "markdownRule"
                    implicitHeight: theme.spaceXl + 1

                    Rectangle {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        height: 1
                        color: theme.mid
                    }
                }
            }
            Component {
                id: list
                ColumnLayout {
                    id: listColumn
                    objectName: "markdownList"
                    readonly property real numberWidth: block.modelData.items.reduce((widest, entry) => Math.max(widest, metrics.advanceWidth(entry.marker)), theme.spaceXxl)
                    spacing: theme.spaceS

                    Repeater {
                        model: block.modelData.items.length

                        RowLayout {
                            id: item
                            required property int index
                            readonly property var modelData: block.modelData.items[index] || ({ "checked": null, "level": 0, "marker": "", "html": "", "text": "" })
                            readonly property bool task: modelData.checked !== null && modelData.checked !== undefined
                            objectName: task ? (modelData.checked ? "markdownChecked" : "markdownUnchecked") : "markdownItem"
                            Layout.fillWidth: true
                            Layout.leftMargin: modelData.level * theme.spaceHuge
                            spacing: theme.spaceM
                            Accessible.role: task ? Accessible.CheckBox : Accessible.ListItem
                            Accessible.checkable: task
                            Accessible.checked: task && modelData.checked
                            Accessible.name: modelData.text
                            Accessible.description: task ? (modelData.checked ? qsTr("Done") : qsTr("To do")) : ""
                            Accessible.onToggleAction: item.toggle()
                            Accessible.onPressAction: item.toggle()
                            activeFocusOnTab: task && view.interactive
                            Keys.onSpacePressed: item.toggle()
                            Keys.onReturnPressed: item.toggle()
                            Keys.onEnterPressed: item.toggle()

                            function toggle() {
                                if (item.task && view.interactive) {
                                    view.taskToggled(item.modelData.line, !item.modelData.checked, item.modelData.text)
                                }
                            }

                            Rectangle {
                                visible: item.task
                                Layout.alignment: Qt.AlignTop
                                Layout.topMargin: Math.max(0, Math.round((metrics.height - height) / 2))
                                implicitWidth: theme.spaceXl + theme.spaceS
                                implicitHeight: implicitWidth
                                radius: theme.radiusXs + theme.spaceXxs
                                color: item.modelData.checked ? theme.highlight : (boxArea.containsMouse ? theme.midlight : theme.base)
                                border.width: item.modelData.checked ? 0 : 1.5
                                border.color: boxArea.containsMouse && view.interactive ? theme.highlight : theme.placeholderText

                                Rectangle {
                                    visible: item.activeFocus
                                    anchors.fill: parent
                                    anchors.margins: -theme.spaceXxs - 1
                                    radius: parent.radius + theme.spaceXxs
                                    color: "transparent"
                                    border.width: 2
                                    border.color: theme.highlight
                                }
                                Icon {
                                    anchors.centerIn: parent
                                    visible: !!item.modelData.checked
                                    name: "check"
                                    color: theme.highlightedText
                                    size: theme.spaceXl
                                }
                                MouseArea {
                                    id: boxArea
                                    objectName: "markdownTaskBox"
                                    anchors.fill: parent
                                    anchors.margins: -theme.spaceS
                                    enabled: view.interactive
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: item.toggle()
                                }
                            }
                            Label {
                                visible: !item.task
                                Layout.alignment: Qt.AlignTop
                                Layout.preferredWidth: item.modelData.marker === "\u2022" ? theme.spaceXxl : listColumn.numberWidth
                                horizontalAlignment: item.modelData.marker === "\u2022" ? Text.AlignHCenter : Text.AlignRight
                                text: item.modelData.marker === "\u2022" ? view.bullet(item.modelData.level) : item.modelData.marker
                                color: theme.placeholderText
                                font.pixelSize: view.fontSize
                                Accessible.ignored: true
                            }
                            RichLine {
                                objectName: "markdownItemText"
                                text: item.modelData.html
                                color: item.task && item.modelData.checked ? theme.placeholderText : theme.windowText
                                Accessible.ignored: true
                            }
                        }
                    }
                }
            }
            Component {
                id: table
                Flickable {
                    id: tableFlick
                    objectName: "markdownTable"
                    readonly property var natural: block.modelData.widths.map(width => width * metrics.averageCharacterWidth + 2 * theme.spaceL)
                    readonly property real naturalWidth: natural.reduce((sum, width) => sum + width, 0)
                    readonly property real scale: naturalWidth > 0 && naturalWidth < width ? width / naturalWidth : 1
                    implicitHeight: tableColumn.implicitHeight + (contentWidth > width ? theme.spaceM : 0)
                    contentWidth: tableColumn.implicitWidth
                    contentHeight: tableColumn.implicitHeight
                    flickableDirection: Flickable.HorizontalFlick
                    interactive: contentWidth > width
                    boundsBehavior: Flickable.StopAtBounds
                    clip: true
                    ScrollBar.horizontal: TesseraScrollBar {
                        policy: tableFlick.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                    }

                    Rectangle {
                        width: tableColumn.implicitWidth
                        height: tableColumn.implicitHeight
                        radius: theme.radiusS
                        color: "transparent"
                        border.width: 1
                        border.color: theme.mid
                    }

                    Column {
                        id: tableColumn

                        Repeater {
                            model: [block.modelData.headers].concat(block.modelData.rows)

                            Rectangle {
                                id: tableRow
                                required property var modelData
                                required property int index
                                implicitWidth: cells.implicitWidth
                                implicitHeight: cells.implicitHeight
                                radius: index === 0 ? theme.radiusS : 0
                                color: index === 0 ? theme.midlight : index % 2 === 0 ? Qt.rgba(theme.midlight.r, theme.midlight.g, theme.midlight.b, 0.5) : "transparent"

                                Rectangle {
                                    visible: tableRow.index > 0
                                    width: parent.width
                                    height: 1
                                    color: theme.mid
                                }

                                Row {
                                    id: cells

                                    Repeater {
                                        model: tableRow.modelData

                                        Item {
                                            id: cell
                                            required property string modelData
                                            required property int index
                                            implicitWidth: Math.floor(tableFlick.natural[index] * tableFlick.scale)
                                            implicitHeight: cellText.implicitHeight + 2 * theme.spaceM

                                            RichLine {
                                                id: cellText
                                                x: theme.spaceL
                                                y: theme.spaceM
                                                width: cell.implicitWidth - 2 * theme.spaceL
                                                text: cell.modelData
                                                font.weight: tableRow.index === 0 ? Font.DemiBold : Font.Normal
                                                font.pixelSize: tableRow.index === 0 ? theme.fontSmall : view.fontSize
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
