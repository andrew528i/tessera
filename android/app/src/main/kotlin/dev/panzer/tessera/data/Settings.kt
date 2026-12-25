package dev.panzer.tessera.data

import android.app.UiModeManager
import android.content.Context
import android.content.pm.ApplicationInfo
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.core.stringSetPreferencesKey
import dev.panzer.tessera.ui.theme.ThemeMode
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import uniffi.tessera.LockAfter
import uniffi.tessera.Style
import uniffi.tessera.generatorLength
import uniffi.tessera.lockAfterChoose
import uniffi.tessera.lockAfterDefault
import uniffi.tessera.lockAfterKey
import uniffi.tessera.lockAfterMinutes
import uniffi.tessera.lockChoices
import uniffi.tessera.signupStyle

private val Context.store by preferencesDataStore("settings")

data class AppSettings(
    val biometric: Boolean = true,
    val secureScreen: Boolean = true,
    val backgroundSync: Boolean = true,
    val lastSync: Long = 0,
    val lastFetch: Long = 0,
    val deviceRemoved: Boolean = false,
    val lockAfter: LockAfter = DEFAULT_LOCK_AFTER,
    val websiteIcons: Boolean = true,
    val pushToken: String = "",
    val pushTried: Long = 0,
    val smsCodes: Boolean = true,
    val smsNotification: Boolean = true,
    val smsRelay: Boolean = true,
    val setupSeen: Int = 0,
    val closedSteps: Set<String> = emptySet(),
    val generatorStyle: String = "",
    val generatorLength: Int = 0,
    val declined: Set<String> = emptySet(),
    val saveGroup: String = "",
    val browserHintDismissed: Boolean = false,
    val theme: ThemeMode = ThemeMode.SYSTEM,
)

val LockAfter.key: String get() = lockAfterKey(this)
val LockAfter.minutes: Int? get() = lockAfterMinutes(this)?.toInt()

val LOCK_CHOICES = lockChoices()
val DEFAULT_LOCK_AFTER = lockAfterDefault()

fun themeOf(stored: String?): ThemeMode = ThemeMode.of(stored)

fun applyNightMode(context: Context, mode: ThemeMode) {
    val manager = context.getSystemService(UiModeManager::class.java) ?: return
    manager.setApplicationNightMode(
        when (mode) {
            ThemeMode.SYSTEM -> UiModeManager.MODE_NIGHT_AUTO
            ThemeMode.LIGHT -> UiModeManager.MODE_NIGHT_NO
            ThemeMode.DARK -> UiModeManager.MODE_NIGHT_YES
        },
    )
}

internal fun lockAfterOf(stored: String?, legacyMinutes: Int?): LockAfter =
    lockAfterChoose(stored, legacyMinutes?.toUInt())

const val SETUP_VERSION = 2

object Prompts {
    const val SERVICE = "service"
    const val NETWORK = "network"
    const val SMS = "sms"
    const val NOTIFICATIONS = "notifications"
}

fun AppSettings.generator(): Pair<Style, Int> {
    val style = Style.entries.firstOrNull { it.name == generatorStyle } ?: Style.STRONG
    return style to generatorLength(style, generatorLength.coerceAtLeast(0).toUInt()).toInt()
}

fun AppSettings.signupGenerator(): Pair<Style, Int> {
    val (style, length) = generator()
    val signup = signupStyle(style)
    return signup to generatorLength(signup, length.toUInt()).toInt()
}

class Settings(private val context: Context) {
    private object Keys {
        val biometric = booleanPreferencesKey("biometric")
        val secureScreen = booleanPreferencesKey("secure_screen")
        val backgroundSync = booleanPreferencesKey("background_sync")
        val lastSync = longPreferencesKey("last_sync")
        val lastFetch = longPreferencesKey("last_fetch")
        val deviceRemoved = booleanPreferencesKey("device_removed")
        val autoLock = intPreferencesKey("auto_lock_minutes")
        val lockAfter = stringPreferencesKey("lock_after")
        val websiteIcons = booleanPreferencesKey("website_icons")
        val pushToken = stringPreferencesKey("push_token")
        val pushTried = longPreferencesKey("push_tried")
        val smsCodes = booleanPreferencesKey("sms_codes")
        val smsNotification = booleanPreferencesKey("sms_notification")
        val smsRelay = booleanPreferencesKey("sms_relay")
        val setupSeen = intPreferencesKey("setup_seen")
        val closedSteps = stringSetPreferencesKey("closed_steps")
        val generatorStyle = stringPreferencesKey("generator_style")
        val generatorLength = intPreferencesKey("generator_length")
        val declined = stringSetPreferencesKey("declined_prompts")
        val saveGroup = stringPreferencesKey("save_group")
        val browserHintDismissed = booleanPreferencesKey("browser_hint_dismissed")
        val theme = stringPreferencesKey("theme")
    }

    private val debuggable = context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0

    val values: Flow<AppSettings> = context.store.data.map { read(it) }

    private fun read(stored: Preferences) = AppSettings(
        biometric = stored[Keys.biometric] ?: true,
        secureScreen = stored[Keys.secureScreen] ?: !debuggable,
        backgroundSync = stored[Keys.backgroundSync] ?: true,
        lastSync = stored[Keys.lastSync] ?: 0,
        lastFetch = stored[Keys.lastFetch] ?: 0,
        deviceRemoved = stored[Keys.deviceRemoved] ?: false,
        lockAfter = lockAfterOf(stored[Keys.lockAfter], stored[Keys.autoLock]),
        websiteIcons = stored[Keys.websiteIcons] ?: true,
        pushToken = stored[Keys.pushToken].orEmpty(),
        pushTried = stored[Keys.pushTried] ?: 0,
        smsCodes = stored[Keys.smsCodes] ?: true,
        smsNotification = stored[Keys.smsNotification] ?: true,
        smsRelay = stored[Keys.smsRelay] ?: true,
        setupSeen = stored[Keys.setupSeen] ?: 0,
        closedSteps = stored[Keys.closedSteps].orEmpty(),
        generatorStyle = stored[Keys.generatorStyle].orEmpty(),
        generatorLength = stored[Keys.generatorLength] ?: 0,
        declined = stored[Keys.declined].orEmpty(),
        saveGroup = stored[Keys.saveGroup].orEmpty(),
        browserHintDismissed = stored[Keys.browserHintDismissed] ?: false,
        theme = themeOf(stored[Keys.theme]),
    )

    suspend fun setBiometric(value: Boolean) = context.store.edit { it[Keys.biometric] = value }

    suspend fun setSecureScreen(value: Boolean) = context.store.edit { it[Keys.secureScreen] = value }

    suspend fun setBackgroundSync(value: Boolean) = context.store.edit { it[Keys.backgroundSync] = value }

    suspend fun setLastSync(value: Long) = context.store.edit { it[Keys.lastSync] = value }

    suspend fun setLastFetch(value: Long) = context.store.edit { it[Keys.lastFetch] = value }

    suspend fun setDeviceRemoved(value: Boolean) = context.store.edit { it[Keys.deviceRemoved] = value }

    suspend fun setLockAfter(value: LockAfter) = context.store.edit {
        it[Keys.lockAfter] = value.key
        it.remove(Keys.autoLock)
    }

    suspend fun setGenerator(style: Style, length: Int) = context.store.edit {
        it[Keys.generatorStyle] = style.name
        it[Keys.generatorLength] = length
    }

    suspend fun setWebsiteIcons(value: Boolean) = context.store.edit { it[Keys.websiteIcons] = value }

    suspend fun setPushToken(value: String) = context.store.edit { it[Keys.pushToken] = value }

    suspend fun setPushTried(value: Long) = context.store.edit { it[Keys.pushTried] = value }

    suspend fun setSmsCodes(value: Boolean) = context.store.edit { it[Keys.smsCodes] = value }

    suspend fun setSmsNotification(value: Boolean) = context.store.edit { it[Keys.smsNotification] = value }

    suspend fun setSmsRelay(value: Boolean) = context.store.edit { it[Keys.smsRelay] = value }

    suspend fun setSetupSeen(value: Int) = context.store.edit { it[Keys.setupSeen] = value }

    suspend fun closeStep(step: String) = context.store.edit { it[Keys.closedSteps] = it[Keys.closedSteps].orEmpty() + step }

    suspend fun showSteps() = context.store.edit {
        it.remove(Keys.setupSeen)
        it.remove(Keys.closedSteps)
    }

    suspend fun setSaveGroup(value: String?) = context.store.edit { if (value.isNullOrEmpty()) it.remove(Keys.saveGroup) else it[Keys.saveGroup] = value }

    suspend fun setBrowserHintDismissed(value: Boolean) = context.store.edit { it[Keys.browserHintDismissed] = value }

    suspend fun setTheme(value: ThemeMode) {
        context.store.edit { it[Keys.theme] = value.key }
        applyNightMode(context, value)
    }

    suspend fun decline(prompts: Collection<String>) = context.store.edit { it[Keys.declined] = it[Keys.declined].orEmpty() + prompts }

    suspend fun forgetDeclined(prompts: Collection<String>) = context.store.edit { it[Keys.declined] = it[Keys.declined].orEmpty() - prompts.toSet() }

    suspend fun forgetVault() = context.store.edit {
        it.remove(Keys.lastSync)
        it.remove(Keys.lastFetch)
        it.remove(Keys.setupSeen)
        it.remove(Keys.closedSteps)
        it.remove(Keys.deviceRemoved)
    }
}