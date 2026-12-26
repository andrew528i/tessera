package dev.panzer.tessera

import android.content.pm.PackageManager
import android.os.Build
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import dev.panzer.tessera.credentials.Base64Url
import dev.panzer.tessera.credentials.Passkeys
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.Stage
import java.security.KeyFactory
import java.security.Signature
import java.security.spec.X509EncodedKeySpec
import java.util.regex.Pattern
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tessera.FieldValue
import uniffi.tessera.Kind

@RunWith(AndroidJUnit4::class)
class CredentialFlowTest {
    @get:Rule
    val clean = LeavesNoEntries()

    private val arguments = InstrumentationRegistry.getArguments()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = instrumentation.targetContext.applicationContext as TesseraApplication
    private val caller = instrumentation.context.packageName
    private val provider = "${app.packageName}/dev.panzer.tessera.credentials.TesseraCredentialService"

    private companion object {
        const val RP = "shop.tessera.test"
    }

    private fun shell(command: String) = device.executeShellCommand(command).trim()

    private fun call(action: String, vararg extras: Pair<String, String>) {
        val arguments = extras.joinToString(" ") { (key, value) -> "--es $key $value" }
        shell("am start -W -n $caller/dev.panzer.tessera.CredentialCallerActivity --es action $action $arguments")
    }

    private fun tap(pattern: String) {
        val wanted = By.text(Pattern.compile(pattern, Pattern.CASE_INSENSITIVE))
        val found = device.wait(Until.findObject(wanted), 15_000)
            ?: device.findObject(By.scrollable(true))?.scrollUntil(Direction.DOWN, Until.findObject(wanted))
            ?: error("no \"$pattern\" on screen, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
        found.click()
    }

    private fun result(expected: String) {
        device.wait(Until.findObject(By.text("result: $expected")), 15_000)
            ?: error("the caller does not show \"$expected\", visible: " + device.findObjects(By.textStartsWith("result:")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
    }

    private fun verifyWith(password: String) {
        device.wait(Until.findObject(By.text("Master password")), 15_000) ?: error("Tessera did not ask who is there")
        device.findObject(By.clazz("android.widget.EditText").pkg(app.packageName)).click()
        shell("input text ${password.replace(" ", "%s")}")
        tap("^Unlock$")
    }

    private fun json(): String {
        val shown = device.wait(Until.findObject(By.textStartsWith("result: ")), 20_000)?.text.orEmpty()
        val deadline = System.currentTimeMillis() + 20_000
        var text = shown
        while (!text.startsWith("result: {") && !text.startsWith("result: failed") && System.currentTimeMillis() < deadline) {
            Thread.sleep(200)
            text = device.findObject(By.textStartsWith("result: "))?.text.orEmpty()
        }
        assertTrue("the caller got a credential: $text", text.startsWith("result: {"))
        return text.removePrefix("result: ")
    }

    private fun origin(): String {
        val signing = instrumentation.context.packageManager
            .getPackageInfo(caller, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo!!
        return "android:apk-key-hash:" + Base64Url.encode(Passkeys.sha256(signing.apkContentsSigners.first().toByteArray()))
    }

    private fun restore(key: String, value: String) {
        shell(if (value == "null") "settings delete secure $key" else "settings put secure $key $value")
    }

    @Test
    fun savesAndOffersPasswordsThroughCredentialManager() {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        assumeTrue("Credential Manager providers start with Android 14", Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
        }
        runBlocking {
            app.vault.entries.value.filter { entry -> entry.urls.any { it.equals("androidapp://$caller", ignoreCase = true) } }.forEach { app.vault.purge(it.id) }
        }
        val previous = shell("settings get secure credential_service")
        val primary = shell("settings get secure credential_service_primary")
        shell("settings put secure credential_service $provider")
        shell("settings put secure credential_service_primary $provider")
        try {
            val username = "manager${System.nanoTime()}@example.com"
            call("save", "username" to username, "password" to "from-manager-1")
            tap("^(save|create|continue)$")
            result("saved")
            val saved = app.vault.entries.value.firstOrNull { it.username == username } ?: error("the password was not saved")
            assertTrue(saved.urls.contains("androidapp://$caller"))
            device.pressBack()

            call("get")
            tap(Pattern.quote(username))
            result("$username/from-manager-1")
            device.pressBack()

            val shopper = "passkey${System.nanoTime()}@example.com"
            val handle = Base64Url.encode(shopper.toByteArray())
            call("passkey-create", "rp" to RP, "username" to shopper, "user" to handle, "challenge" to "cmVnaXN0ZXI")
            tap("^(create|continue|save)$")
            verifyWith(password!!)
            val registration = JSONObject(json())
            val publicKey = Base64Url.decode(registration.getJSONObject("response").getString("publicKey"))
            val created = JSONObject(String(Base64Url.decode(registration.getJSONObject("response").getString("clientDataJSON"))))
            assertEquals("cmVnaXN0ZXI", created.getString("challenge"))
            assertEquals(origin(), created.getString("origin"))
            val holder = app.vault.entries.value.firstOrNull { it.username == shopper } ?: error("the passkey login was not saved")
            assertEquals(listOf("https://$RP"), holder.urls)
            val fields = runBlocking { app.vault.item(holder.id) }.fields.associate { it.name to it.value }
            assertEquals(RP, fields["passkey.rp"])
            assertEquals(registration.getString("id"), fields["passkey.id"])
            device.pressBack()

            call("passkey-get", "rp" to RP, "challenge" to "c2lnbiBpbg")
            tap(Pattern.quote(shopper))
            verifyWith(password)
            val assertion = JSONObject(json())
            assertEquals(registration.getString("id"), assertion.getString("id"))
            val response = assertion.getJSONObject("response")
            val clientData = Base64Url.decode(response.getString("clientDataJSON"))
            assertEquals("c2lnbiBpbg", JSONObject(String(clientData)).getString("challenge"))
            assertEquals(handle, response.getString("userHandle"))
            val signed = Base64Url.decode(response.getString("authenticatorData")) + Passkeys.sha256(clientData)
            val key = KeyFactory.getInstance("EC").generatePublic(X509EncodedKeySpec(publicKey))
            assertTrue(
                "the assertion verifies with the registered key",
                Signature.getInstance("SHA256withECDSA").run {
                    initVerify(key)
                    update(signed)
                    verify(Base64Url.decode(response.getString("signature")))
                },
            )
            device.pressBack()

            instrumentation.runOnMainSync { app.vault.lock() }
            call("passkey-get", "rp" to RP, "challenge" to "bG9ja2Vk")
            tap(Pattern.quote(shopper))
            verifyWith(password)
            assertEquals("a locked Tessera offers the passkey itself", registration.getString("id"), JSONObject(json()).getString("id"))
            assertTrue(
                "the log tells what was offered",
                Diagnostics.records().any { "asked for a passkey for $RP, offered 1 of 1 kept while locked" in it.message },
            )
            device.pressBack()
        } finally {
            restore("credential_service", previous)
            restore("credential_service_primary", primary)
        }
    }

    @Test
    fun aLockedEntryAsksToUnlockOnlyAfterThePick() {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        assumeTrue("Credential Manager providers start with Android 14", Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
        val username = "locked${System.nanoTime()}@example.com"
        val savedPassword = "from-locked-entry-1"
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
            if (app.vault.stage.value != Stage.Unlocked) {
                app.vault.unlock(password!!)
                app.vault.enter()
            }
            app.vault.entries.value.filter { entry -> entry.urls.any { it.equals("androidapp://$caller", ignoreCase = true) } }.forEach { app.vault.purge(it.id) }
            app.vault.create(
                Kind.LOGIN,
                listOf(
                    FieldValue("title", "Locked pick", false),
                    FieldValue("username", username, false),
                    FieldValue("password", savedPassword, true),
                    FieldValue("urls", "androidapp://$caller", false),
                ),
                null,
            )
            app.vault.lock()
        }
        val previous = shell("settings get secure credential_service")
        val primary = shell("settings get secure credential_service_primary")
        shell("settings put secure credential_service $provider")
        shell("settings put secure credential_service_primary $provider")
        try {
            call("get")
            val entry = device.wait(Until.findObject(By.textContains(username)), 15_000)
                ?: error("the locked entry is not offered by Credential Manager, visible: " + device.findObjects(By.textContains("")).joinToString { runCatching { it.text }.getOrNull().orEmpty() })
            val quiet = System.currentTimeMillis() + 1_000
            while (System.currentTimeMillis() < quiet) {
                assertTrue("no Tessera unlock prompt before the user picks an entry", noUnlockPrompt())
                Thread.sleep(100)
            }
            entry.click()
            verifyWith(password!!)
            result("$username/$savedPassword")
            device.pressBack()
            assertTrue(
                "the log tells what was offered while locked",
                Diagnostics.records().any { "asked for a password, offered 1 while locked" in it.message },
            )
        } finally {
            restore("credential_service", previous)
            restore("credential_service_primary", primary)
        }
    }

    private fun noUnlockPrompt(): Boolean =
        !device.hasObject(By.textContains("Unlock Tessera")) &&
            !device.hasObject(By.textContains("Unlock sign-in options")) &&
            !device.hasObject(By.textContains("Sign in with Tessera")) &&
            !device.hasObject(By.text("Master password"))

    @Test
    fun nothingMatchingNeverAsksToUnlockTessera() {
        val link = arguments.getString("link")
        val password = arguments.getString("password")
        assumeTrue("needs a test hub, run make check", link != null && password != null)
        assumeTrue("Credential Manager providers start with Android 14", Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
        runBlocking {
            if (app.vault.stage.value == Stage.Unpaired) app.vault.pair(link!!, "Emulator")
            app.vault.unlock(password!!)
            app.vault.enter()
            app.vault.entries.value.filter { entry -> entry.urls.any { it.equals("androidapp://$caller", ignoreCase = true) } }.forEach { app.vault.purge(it.id) }
            app.vault.lock()
        }
        val previous = shell("settings get secure credential_service")
        val primary = shell("settings get secure credential_service_primary")
        shell("settings put secure credential_service $provider")
        shell("settings put secure credential_service_primary $provider")
        fun noTesseraPrompt(): Boolean =
            !device.hasObject(By.textContains("Unlock Tessera")) && !device.hasObject(By.textContains("Unlock sign-in options"))
        try {
            call("get")
            val deadline = System.currentTimeMillis() + 4_000
            while (System.currentTimeMillis() < deadline) {
                assertTrue("Tessera asks nothing when no password matches", noTesseraPrompt())
                Thread.sleep(100)
            }
            if (device.findObject(By.textContains("No saved passwords")) != null || device.findObject(By.textContains("No sign-in info")) != null) device.pressBack()
            device.pressBack()

            call("passkey-get", "rp" to RP, "challenge" to "bm90aGluZw")
            val second = System.currentTimeMillis() + 4_000
            while (System.currentTimeMillis() < second) {
                assertTrue("Tessera asks nothing when no passkey matches", noTesseraPrompt())
                Thread.sleep(100)
            }
            device.pressBack()
            assertTrue(
                "the passkey request still leaves one log line with its outcome",
                Diagnostics.records().any { "asked for a passkey for $RP, offered 0 of 0 kept while locked" in it.message },
            )
        } finally {
            restore("credential_service", previous)
            restore("credential_service_primary", primary)
        }
    }
}
