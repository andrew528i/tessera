package dev.panzer.tessera

import dev.panzer.tessera.data.IconLinks
import java.net.URL
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class IconLinksTest {
    @Test
    fun theLargestTouchIconComesFirstThenOrdinaryIconsAndUnusableOnesAreLeftOut() {
        val html = """
            <html><head>
            <link rel="stylesheet" href="/style.css">
            <link rel="icon" href="/favicon.ico" sizes="32x32">
            <LINK REL="apple-touch-icon" SIZES="120x120" HREF="/touch-120.png">
            <link href='https://www.gstatic.com/touch-180.png' rel='apple-touch-icon' sizes='180x180'>
            <link rel="shortcut icon" href=//cdn.example.com/plain.png>
            <link rel="icon" href="data:image/png;base64,AAAA">
            <link rel="icon" type="image/svg+xml" href="/logo.svg?v=2">
            <link rel="icon" href="http://insecure.example.com/i.png">
            <link rel="icon" href="/favicon.ico" sizes="16x16 32x32">
            </head></html>
        """.trimIndent()
        assertEquals(
            listOf(
                "https://www.gstatic.com/touch-180.png",
                "https://www.google.com/touch-120.png",
                "https://www.google.com/favicon.ico",
                "https://cdn.example.com/plain.png",
                "https://www.google.com/logo.svg?v=2",
            ),
            IconLinks.declared(html, URL("https://www.google.com/gmail/about/")),
        )
    }

    @Test
    fun aPageWithoutIconsGivesNothing() {
        assertEquals(emptyList<String>(), IconLinks.declared("<html><head><title>x</title></head></html>", URL("https://example.com/")))
        assertEquals(emptyList<String>(), IconLinks.declared("<link rel=icon>", URL("https://example.com/")))
    }

    @Test
    fun picturesNamedInMetaTagsComeAfterTheDeclaredIcons() {
        val html = """
            <meta property="og:image" content="https://bank.example.am/wide-logo.png">
            <meta itemprop="image" content="/images/g-128.png">
            <meta name="msapplication-TileImage" content="/tile-144.png">
            <meta name="description" content="not a picture">
            <link rel="icon" href="/favicon.ico">
        """.trimIndent()
        assertEquals(
            listOf("https://www.google.com/favicon.ico", "https://www.google.com/tile-144.png", "https://www.google.com/images/g-128.png", "https://bank.example.am/wide-logo.png"),
            IconLinks.declared(html, URL("https://www.google.com/")),
        )
    }

    @Test
    fun theLargestManifestIconsComeFirstAndMonochromeOnesAreLeftOut() {
        val page = URL("https://shop.example.com/")
        val manifest = IconLinks.manifest("""<link rel="manifest" href="/app.webmanifest">""", page)!!
        assertEquals("https://shop.example.com/app.webmanifest", manifest.toString())
        val json = """{"icons":[{"src":"icons/192.png","sizes":"192x192"},{"src":"/512.png","sizes":"512x512","purpose":"any maskable"},{"src":"/mono.png","sizes":"1024x1024","purpose":"monochrome"},{"src":"http://insecure.example.com/x.png","sizes":"256x256"}]}"""
        assertEquals(listOf("https://shop.example.com/512.png", "https://shop.example.com/icons/192.png"), IconLinks.manifestIcons(json, manifest))
        assertEquals(emptyList<String>(), IconLinks.manifestIcons("not json", manifest))
        assertEquals(null, IconLinks.manifest("<link rel=icon href=/a.png>", page))
    }

    @Test
    fun onlyRoughlySquarePicturesCanBeIcons() {
        assertTrue(IconLinks.square(512, 512))
        assertTrue(IconLinks.square(180, 160))
        assertFalse("a wide banner is not an icon", IconLinks.square(1200, 630))
        assertFalse(IconLinks.square(100, 300))
    }
}
