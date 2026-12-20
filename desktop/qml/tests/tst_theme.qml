import QtQuick
import QtTest
import "../Theme.js" as ThemeJs
import ".."

TestCase {
    id: testCase
    name: "ThemeChoice"
    when: windowShown

    property var main: null
    property var fake: null

    function init() {
        const fakeComponent = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml"))
        verify(fakeComponent.status === Component.Ready, fakeComponent.errorString())
        fake = fakeComponent.createObject(null)
        const component = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml"))
        verify(component.status === Component.Ready, component.errorString())
        main = component.createObject(null, { "api": fake })
        verify(main !== null, "cannot create MainWindow.qml")
        main.setEntries([], [])
        main.reloadSettings()
        main.reloadStatus()
        tryVerify(() => main.visible, 3000, "the window shows")
        settle()
    }

    function cleanup() {
        if (main) {
            main.close()
            main.destroy()
        }
        main = null
        fake = null
        ThemeJs.state().mode = "system"
        ThemeJs.state().systemDark = false
        wait(0)
    }

    function settle() {
        wait(0)
    }

    function findNamed(node, name) {
        const stack = [node]
        while (stack.length > 0) {
            const current = stack.pop()
            if (current.objectName === name) {
                return current
            }
            stack.push(...current.children)
        }
        return null
    }

    function test_the_offered_choices_are_system_light_and_dark() {
        const values = main.themeChoices.map(choice => choice[0])
        compare(values, ["system", "light", "dark"])
        const labels = main.themeChoices.map(choice => choice[1])
        compare(labels, ["System", "Light", "Dark"])
    }

    function test_the_choice_is_saved_and_applied() {
        main.selectSection("settings")
        settle()
        const light = findNamed(main.contentItem, "theme:light")
        verify(light !== null, "the Light option is in Settings")
        light.clicked()
        settle()
        compare(fake.last("setTheme"), ["setTheme", "light"])
        verify(!ThemeJs.state().dark, "light theme is active")
        verify(ThemeJs.state().mode === "light")
        compare(fake.appliedThemeDark, false)

        const dark = findNamed(main.contentItem, "theme:dark")
        verify(dark !== null, "the Dark option is in Settings")
        dark.clicked()
        settle()
        compare(fake.last("setTheme"), ["setTheme", "dark"])
        verify(ThemeJs.state().dark, "dark theme is active")
        compare(fake.appliedThemeDark, true)
        verify(fake.prefs.theme === "dark")
    }

    function test_system_follows_a_system_change() {
        fake.prefs.theme = "system"
        fake.systemDark = false
        main.reloadSettings()
        settle()
        verify(!ThemeJs.state().dark, "system light is applied")
        verify(fake.appliedThemeDark === false)

        fake.systemDark = true
        main.reloadSettings()
        settle()
        verify(ThemeJs.state().dark, "system dark is applied when the system turns dark")
        verify(ThemeJs.state().mode === "system")
        verify(fake.appliedThemeDark === true)

        fake.systemDark = false
        main.reloadSettings()
        settle()
        verify(!ThemeJs.state().dark, "system light returns")
    }

    function test_the_palette_and_logo_tile_follow_the_theme() {
        const paletteComponent = Qt.createComponent(Qt.resolvedUrl("../TesseraPalette.qml"))
        verify(paletteComponent.status === Component.Ready, paletteComponent.errorString())
        const palette = paletteComponent.createObject(null)
        fake.prefs.theme = "dark"
        main.reloadSettings()
        settle()
        const darkWindow = String(palette.window)
        const darkText = String(palette.windowText)
        const darkTile = String(palette.logoTile)
        fake.prefs.theme = "light"
        main.reloadSettings()
        settle()
        verify(String(palette.window) !== darkWindow, "the window colour changes between themes")
        verify(String(palette.window) === "#f4f5f7")
        verify(String(palette.windowText) !== darkText, "the text colour changes between themes")
        compare(String(palette.logoTile), darkTile, "website logos keep the same light tile in both themes")
        compare(String(palette.logoTile), "#f2f3f5")
        palette.destroy()
    }

    function test_a_logo_sits_on_a_light_tile_in_both_themes() {
        const iconComponent = Qt.createComponent(Qt.resolvedUrl("../EntryIcon.qml"))
        verify(iconComponent.status === Component.Ready, iconComponent.errorString())
        const icon = iconComponent.createObject(null, { "title": "GitHub", "size": 36 })
        for (const mode of ["light", "dark"]) {
            ThemeJs.state().mode = mode
            wait(0)
            verify(String(icon.color) !== "#f2f3f5", "a letter tile keeps its colour")
            verify(icon.border.width === 0)
        }
        icon.source = Qt.resolvedUrl("../qr-code.png")
        tryVerify(() => icon.hasImage, 2000, "the image loads")
        for (const mode of ["light", "dark"]) {
            ThemeJs.state().mode = mode
            wait(0)
            compare(String(icon.color), "#f2f3f5", "a website logo sits on the light tile in " + mode)
            compare(icon.border.width, 1)
        }
        icon.destroy()
    }

    function test_the_saved_theme_is_ready_when_the_window_opens() {
        const fakeComponent = Qt.createComponent(Qt.resolvedUrl("FakeBackend.qml"))
        const other = fakeComponent.createObject(null)
        other.prefs.theme = "dark"
        other.systemDark = false
        const component = Qt.createComponent(Qt.resolvedUrl("../MainWindow.qml"))
        const window = component.createObject(null, { "api": other })
        verify(window !== null, "cannot create the dark MainWindow")
        window.reloadStatus()
        tryVerify(() => window.visible, 3000, "the dark window shows")
        verify(ThemeJs.state().dark, "the saved dark theme is applied before the first frame")
        compare(String(window.color), "#141619")
        compare(other.appliedThemeDark, true)
        window.close()
        window.destroy()
        other.destroy()
        ThemeJs.state().mode = "system"
        ThemeJs.state().systemDark = false
        wait(0)
    }
}
