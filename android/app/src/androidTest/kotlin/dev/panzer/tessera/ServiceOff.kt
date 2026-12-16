package dev.panzer.tessera

import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import org.junit.rules.ExternalResource

class ServiceOff : ExternalResource() {
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as TesseraApplication
    private var saved = emptyMap<String, String>()

    fun turnOn() {
        val name = app.packageName
        setting("autofill_service", "$name/dev.panzer.tessera.autofill.TesseraAutofillService")
        listOf("credential_service", "credential_service_primary").forEach { setting(it, "$name/dev.panzer.tessera.credentials.TesseraCredentialService") }
    }

    override fun before() {
        saved = KEYS.associateWith { device.executeShellCommand("settings get secure $it").trim() }
        KEYS.forEach { setting(it, "null") }
    }

    override fun after() = saved.forEach { (key, value) -> setting(key, value) }

    private fun setting(key: String, value: String) {
        device.executeShellCommand(if (value == "null" || value.isEmpty()) "settings delete secure $key" else "settings put secure $key $value")
    }

    private companion object {
        val KEYS = listOf("autofill_service", "credential_service", "credential_service_primary")
    }
}
