package dev.panzer.tessera

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

class ManifestQueriesTest {
    @Test
    fun playServicesAreDeclaredForPushDetection() {
        val manifest = listOf(File("src/main/AndroidManifest.xml"), File("app/src/main/AndroidManifest.xml")).first { it.isFile }.readText()
        val queries = manifest.substringAfter("<queries>").substringBefore("</queries>")
        assertTrue(queries.contains("android:name=\"com.google.android.gms\""))
    }
}
