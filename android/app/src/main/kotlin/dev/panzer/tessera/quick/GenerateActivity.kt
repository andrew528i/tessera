package dev.panzer.tessera.quick

import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.lifecycle.lifecycleScope
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Clipboard
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.describe
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

class GenerateActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState != null) {
            finish()
            return
        }
        val app = TesseraApplication.of(this)
        lifecycleScope.launch(Dispatchers.Main.immediate) {
            runCatching { app.vault.generate() }.onSuccess { password ->
                Clipboard.copy(this@GenerateActivity, password, sensitive = true)
                Toast.makeText(this@GenerateActivity, Clipboard.copied(this@GenerateActivity, getString(R.string.field_password), sensitive = true), Toast.LENGTH_SHORT).show()
                runCatching { app.vault.keepGenerated(password, null, null, null) }
                    .onFailure { Diagnostics.log("shortcut", "could not keep the generated password in the history", it) }
            }.onFailure {
                Diagnostics.log("shortcut", "could not generate a password", it)
                Toast.makeText(this@GenerateActivity, describe(this@GenerateActivity, it), Toast.LENGTH_LONG).show()
            }
            finish()
        }
    }
}
