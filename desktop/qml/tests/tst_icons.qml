import QtQuick
import QtTest
import ".."

Item {
    width: 200
    height: 200

    Rectangle {
        anchors.fill: parent
        color: "white"
    }

    Flickable {
        width: 200
        height: 100
        clip: true
        contentHeight: 300

        Icon { objectName: "shownIcon"; x: 20; y: 60; size: 40; name: "plus"; color: "red" }
        Icon { objectName: "scrolledAwayIcon"; x: 120; y: 120; size: 40; name: "plus"; color: "red" }
    }

    TestCase {
        name: "Icons"
        when: windowShown

        function redPixels(image, left, top) {
            let count = 0
            for (let x = left; x < left + 40; ++x) {
                for (let y = top; y < top + 40; ++y) {
                    if (image.red(x, y) > 200 && image.green(x, y) < 100) {
                        ++count
                    }
                }
            }
            return count
        }

        function test_an_icon_scrolled_out_of_a_clipped_list_is_not_drawn() {
            waitForRendering(parent)
            const image = grabImage(parent)
            verify(redPixels(image, 20, 60) > 50, "an icon inside the list is drawn")
            compare(redPixels(image, 120, 120), 0, "an icon below the clipped list is not drawn over the next control")
        }
    }
}
