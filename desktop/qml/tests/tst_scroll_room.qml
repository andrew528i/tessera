import QtQuick
import QtTest
import ".."

TestCase {
    name: "ScrollRoom"
    when: windowShown
    visible: true
    width: 500
    height: 500

    Flickable {
        id: flick
        width: 428
        height: 422
        property int turns: 0
        property real wide: 431
        property real narrow: 413
        contentHeight: content.height

        ScrollRoom { id: room; flick: flick }

        Item {
            id: content
            width: flick.width - room.space
            height: 100
            onWidthChanged: {
                if (++flick.turns < 50) {
                    settle.restart()
                }
            }
            Timer { id: settle; interval: 0; onTriggered: content.height = content.width === flick.width ? flick.wide : flick.narrow }
        }
    }

    function test_lines_that_break_better_in_a_narrow_pane_do_not_flip_it_forever() {
        content.height = flick.wide
        wait(300)
        verify(flick.turns < 5, "the pane settles, it changed " + flick.turns + " times")
        compare(content.width, flick.width - room.space)
        verify(room.space > 0, "the room stays although the narrow text fits")
        flick.wide = 100
        flick.narrow = 100
        content.height = 100
        wait(50)
        compare(room.space, 0, "a short text gets the whole width back")
    }
}
