import QtQuick

Rectangle {
    id: code
    property string rows: ""
    property int limit: 280
    property alias codeObjectName: canvas.objectName
    property string name: ""
    implicitWidth: canvas.width + 2 * theme.spaceHuge
    implicitHeight: canvas.height + 2 * theme.spaceHuge
    radius: theme.radiusL
    color: theme.qrPaper

    TesseraPalette { id: theme }

    Item {
        id: canvas
        readonly property var lines: code.rows.length > 0 ? code.rows.split("\n") : []
        readonly property int side: lines.length
        readonly property int cell: side > 0 ? Math.max(1, Math.floor(code.limit / side)) : 1
        readonly property var cells: {
            const out = []
            for (let y = 0; y < lines.length; ++y) {
                for (let x = 0; x < lines[y].length; ++x) {
                    if (lines[y][x] === "1") {
                        out.push({ "x": x, "y": y })
                    }
                }
            }
            return out
        }
        anchors.centerIn: parent
        width: side * cell
        height: side * cell
        Accessible.role: Accessible.Graphic
        Accessible.name: code.name

        Repeater {
            model: canvas.cells

            Rectangle {
                required property var modelData
                x: modelData.x * canvas.cell
                y: modelData.y * canvas.cell
                width: canvas.cell
                height: canvas.cell
                color: theme.qrInk
            }
        }
    }
}
