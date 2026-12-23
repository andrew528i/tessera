package dev.panzer.tessera.ui

import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.text.InputType
import android.util.TypedValue
import android.view.View
import android.view.autofill.AutofillValue
import android.widget.EditText
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.widget.doAfterTextChanged
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.ui.components.IconAction
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.StatusMark
import dev.panzer.tessera.ui.theme.Palette
import dev.panzer.tessera.ui.theme.TesseraTheme

class SampleActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            val settings by TesseraApplication.of(this).settings.values.collectAsStateWithLifecycle(AppSettings())
            TesseraTheme(settings.theme) {
                SampleSignIn(onFilled = { setResult(RESULT_OK) }, onDone = ::finish)
            }
        }
    }

    companion object {
        const val EMAIL = "you@example.com"
        const val PASSWORD = "sample-password"
    }
}

@Composable
private fun SampleSignIn(onFilled: () -> Unit, onDone: () -> Unit) {
    var email by remember { mutableStateOf<String?>(null) }
    var password by remember { mutableStateOf<String?>(null) }
    val filled = email == SampleActivity.EMAIL && password == SampleActivity.PASSWORD
    LaunchedEffect(filled) { if (filled) onFilled() }
    Column(
        Modifier
            .fillMaxSize()
            .background(Palette.background)
            .statusBarsPadding()
            .navigationBarsPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 24.dp)
            .testTag("sample"),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconAction(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.setup_back), onDone, tag = "sampleBack")
            Text(stringResource(R.string.sample_title), style = MaterialTheme.typography.headlineMedium, color = Palette.text)
        }
        Text(stringResource(R.string.sample_intro), style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
        Spacer(Modifier.height(4.dp))
        SampleField(stringResource(R.string.sample_email), View.AUTOFILL_HINT_EMAIL_ADDRESS, InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS) { email = it }
        SampleField(stringResource(R.string.sample_password), View.AUTOFILL_HINT_PASSWORD, InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD) { password = it }
        if (filled) {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.testTag("sampleFilled")) {
                StatusMark(Icons.Rounded.Check, Palette.success)
                Spacer(Modifier.width(14.dp))
                Text(stringResource(R.string.sample_filled), style = MaterialTheme.typography.bodyMedium, color = Palette.text)
            }
        } else {
            Text(stringResource(R.string.sample_waiting), style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag("sampleWaiting"))
        }
        Spacer(Modifier.height(8.dp))
        PrimaryButton(text = stringResource(R.string.sample_done), onClick = onDone, tag = "sampleDone")
    }
}

@Composable
private fun SampleField(label: String, hint: String, type: Int, onFilled: (String?) -> Unit) {
    val ink = Palette.text.toArgb()
    val raised = Palette.raised.toArgb()
    val outline = Palette.outline.toArgb()
    val density = LocalDensity.current
    Column {
        Text(label, style = MaterialTheme.typography.labelMedium, color = Palette.muted, modifier = Modifier.padding(bottom = 6.dp))
        AndroidView(
            factory = { context ->
                var filling = false
                object : EditText(context) {
                    override fun autofill(value: AutofillValue) {
                        filling = true
                        super.autofill(value)
                        filling = false
                        onFilled(text?.toString())
                    }
                }.apply {
                    isSingleLine = true
                    setAutofillHints(hint)
                    inputType = type
                    contentDescription = label
                    setTextColor(ink)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                    with(density) { setPadding(16.dp.roundToPx(), 15.dp.roundToPx(), 16.dp.roundToPx(), 15.dp.roundToPx()) }
                    background = GradientDrawable().apply {
                        setColor(raised)
                        cornerRadius = with(density) { 14.dp.toPx() }
                        setStroke(with(density) { 1.dp.roundToPx() }, outline)
                    }
                    doAfterTextChanged { if (!filling) onFilled(null) }
                }
            },
            modifier = Modifier.fillMaxWidth(),
        )
    }
}
