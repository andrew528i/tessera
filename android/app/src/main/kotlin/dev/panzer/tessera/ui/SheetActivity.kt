package dev.panzer.tessera.ui

import android.os.Bundle
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Fingerprint
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.Target
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Biometric
import dev.panzer.tessera.data.Diagnostics
import dev.panzer.tessera.data.FingerprintsChanged
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.Mark
import dev.panzer.tessera.ui.components.DisabledReason
import dev.panzer.tessera.ui.components.PrimaryButton
import dev.panzer.tessera.ui.components.QuietButton
import dev.panzer.tessera.ui.components.TesseraTextField
import dev.panzer.tessera.ui.components.rememberShake
import dev.panzer.tessera.ui.components.rememberThrottle
import dev.panzer.tessera.ui.components.shaking
import dev.panzer.tessera.ui.theme.Palette
import dev.panzer.tessera.ui.theme.TesseraTheme
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import uniffi.tessera.TesseraException

abstract class SheetActivity : FragmentActivity() {
    protected enum class Step { Fingerprint, Password, Content, Working }

    protected var step by mutableStateOf(Step.Working)
    protected var error by mutableStateOf<String?>(null)

    protected abstract val heading: String

    protected open suspend fun needsUnlock(): Boolean = true

    protected open val verifies: Boolean = false

    protected open val showsVault: Boolean = false

    protected open fun fillTarget(): Target? = null

    protected abstract fun proceed()

    @Composable
    protected open fun Content() = Unit

    override fun dispatchTouchEvent(event: MotionEvent): Boolean = Touches.dispatch(event) { super.dispatchTouchEvent(it) }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        window.decorView.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        val app = TesseraApplication.of(this)
        app.vault.hold()
        setResult(RESULT_CANCELED)
        setContent {
            val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
            val hiddenInfo by app.vault.hiddenInfo.collectAsStateWithLifecycle()
            LaunchedEffect(settings.secureScreen, hiddenInfo != null) {
                if (settings.secureScreen || hiddenInfo != null) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            }
            LaunchedEffect(Unit) { start() }
            BackHandler { finish() }
            val drag = remember { SheetDrag() }
            TesseraTheme(settings.theme) {
                Box(
                    Modifier
                        .fillMaxSize()
                        .keepsAwake(app)
                        .background(Color.Black.copy(alpha = if (step == Step.Fingerprint) 0f else SCRIM_ALPHA * (1f - drag.progress)))
                        .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { if (step == Step.Content) finish() },
                ) {
                    AnimatedVisibility(
                        visible = step == Step.Password || step == Step.Content,
                        enter = slideInVertically { it },
                        exit = slideOutVertically { it },
                        modifier = Modifier.align(Alignment.BottomCenter),
                    ) {
                        Sheet(drag) {
                            when (step) {
                                Step.Password -> PasswordStep()
                                Step.Content -> Content()
                                else -> Unit
                            }
                        }
                    }
                    if (step == Step.Working) {
                        CircularProgressIndicator(Modifier.align(Alignment.Center).size(36.dp), color = Palette.accent)
                    }
                }
            }
        }
    }

    override fun onDestroy() {
        TesseraApplication.of(this).vault.release()
        super.onDestroy()
    }

    private suspend fun start() {
        val app = TesseraApplication.of(this)
        val target = fillTarget()
        val open = if (target != null) app.vault.isUnlockedFor(target) else app.vault.isUiUnlocked()
        when {
            !needsUnlock() -> proceed()
            app.vault.stage.value == Stage.Unpaired -> {
                Toast.makeText(this, R.string.sheet_pair_first, Toast.LENGTH_LONG).show()
                finish()
            }
            open && !verifies -> proceed()
            app.settings.values.first().biometric && app.biometric.available && app.biometric.enrolled -> fingerprint()
            else -> step = Step.Password
        }
    }

    private fun entered() {
        val vault = TesseraApplication.of(this).vault
        val target = fillTarget()
        if (target != null && vault.stage.value != Stage.Unlocked) vault.enterFill(target) else vault.enter()
    }

    private suspend fun fingerprint() {
        val app = TesseraApplication.of(this)
        step = Step.Fingerprint
        val cipher = try {
            app.biometric.decrypter()
        } catch (changed: FingerprintsChanged) {
            Diagnostics.log("unlock", resources.getResourceEntryName(changed.reason))
            error = describe(this, changed)
            null
        }
        if (cipher == null) {
            step = Step.Password
            return
        }
        when (val outcome = app.biometric.authenticate(this, cipher, heading)) {
            is Biometric.Outcome.Passed -> {
                step = Step.Working
                runCatching { app.vault.unlockWith(app.biometric.open(outcome.cipher)) }
                    .onSuccess {
                        entered()
                        proceed()
                    }
                    .onFailure {
                        Diagnostics.log("unlock", "fingerprint unlock failed", it)
                        if (it is TesseraException.Rekeyed) app.biometric.disable()
                        error = describe(this, it)
                        step = Step.Password
                    }
            }
            Biometric.Outcome.UsePassword -> step = Step.Password
            Biometric.Outcome.Cancelled, Biometric.Outcome.Interrupted -> finish()
        }
    }

    @Composable
    private fun Sheet(drag: SheetDrag, content: @Composable () -> Unit) {
        val scope = rememberCoroutineScope()
        val fling = with(LocalDensity.current) { DISMISS_VELOCITY.toPx() }
        Column(
            Modifier
                .fillMaxWidth()
                .onSizeChanged { drag.height = it.height.toFloat() }
                .offset { IntOffset(0, drag.offset.value.roundToInt()) }
                .draggable(
                    state = rememberDraggableState { delta -> scope.launch { drag.offset.snapTo((drag.offset.value + delta).coerceAtLeast(0f)) } },
                    orientation = Orientation.Vertical,
                    onDragStopped = { velocity ->
                        if (drag.offset.value > drag.height * DISMISS_FRACTION || velocity > fling) {
                            drag.offset.animateTo(drag.height, tween(DISMISS_MILLIS))
                            finish()
                        } else {
                            drag.offset.animateTo(0f, spring(stiffness = Spring.StiffnessMediumLow))
                        }
                    },
                )
                .clip(RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                .background(Palette.surface)
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
                .navigationBarsPadding()
                .imePadding()
                .padding(top = 10.dp, bottom = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(Modifier.size(width = 40.dp, height = 4.dp).clip(RoundedCornerShape(2.dp)).background(Palette.outline))
            Spacer(Modifier.size(12.dp))
            Box(Modifier.animateContentSize()) { content() }
        }
    }

    private class SheetDrag {
        val offset = Animatable(0f)
        var height by mutableFloatStateOf(0f)
        val progress: Float get() = if (height > 0f) (offset.value / height).coerceIn(0f, 1f) else 0f
    }

    @Composable
    private fun PasswordStep() {
        val app = TesseraApplication.of(this)
        var password by remember { mutableStateOf("") }
        var passwordTouched by remember { mutableStateOf(false) }
        var busy by remember { mutableStateOf(false) }
        val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
        val canUseFingerprint = settings.biometric && app.biometric.available && app.biometric.enrolled
        val focus = remember { FocusRequester() }
        val throttle = rememberThrottle()
        val shake = rememberShake()
        val view = LocalView.current
        LaunchedEffect(Unit) { focus.requestFocus() }

        fun unlock() {
            if (password.isEmpty() || busy || throttle.active) return
            busy = true
            error = null
            lifecycleScope.launch(Dispatchers.Main.immediate) {
                runCatching { app.vault.unlock(password) }
                    .onSuccess {
                        password = ""
                        entered()
                        proceed()
                    }
                    .onFailure {
                        if (!throttle.adopt(it)) error = describe(this@SheetActivity, it)
                        busy = false
                        shake.play(view)
                    }
                busy = false
            }
        }

        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Mark(22.dp)
                Spacer(Modifier.size(10.dp))
                Text(heading, style = MaterialTheme.typography.titleLarge, color = Palette.text)
            }
            TesseraTextField(
                value = password,
                onValueChange = {
                    password = it
                    passwordTouched = true
                    error = null
                },
                label = stringResource(R.string.unlock_password),
                modifier = Modifier.shaking(shake),
                secret = true,
                imeAction = if (throttle.active) ImeAction.None else ImeAction.Go,
                onDone = { unlock() },
                tag = "sheetPassword",
                focusRequester = focus,
            )
            val shownError = if (throttle.active) getString(R.string.error_throttled, throttle.seconds) else error
            shownError?.let { Text(it, color = Palette.danger, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
            DisabledReason(stringResource(R.string.reason_master_password), tag = "sheetUnlockReason", show = password.isEmpty() && passwordTouched)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                if (canUseFingerprint) {
                    Icon(Icons.Rounded.Fingerprint, contentDescription = null, tint = Palette.accent)
                    QuietButton(stringResource(R.string.unlock_use_biometric), onClick = { lifecycleScope.launch(Dispatchers.Main.immediate) { fingerprint() } })
                    Spacer(Modifier.width(12.dp))
                }
                PrimaryButton(text = stringResource(R.string.unlock_button), onClick = { unlock() }, enabled = password.isNotEmpty() && !throttle.active, busy = busy, tag = "sheetUnlock")
            }
        }
    }
}

private const val SCRIM_ALPHA = 0.45f
private const val DISMISS_FRACTION = 0.3f
private const val DISMISS_MILLIS = 180
private val DISMISS_VELOCITY = 1200.dp
