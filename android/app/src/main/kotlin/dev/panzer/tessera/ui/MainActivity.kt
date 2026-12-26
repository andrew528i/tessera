package dev.panzer.tessera.ui

import android.Manifest
import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.autofill.SavedOutcomes
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Permissions
import dev.panzer.tessera.data.Prompts
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.data.TesseraFile
import dev.panzer.tessera.data.describe
import dev.panzer.tessera.ui.components.LocalVeil
import dev.panzer.tessera.ui.components.Veil
import dev.panzer.tessera.ui.components.veiled
import dev.panzer.tessera.ui.screens.AddDeviceScreen
import dev.panzer.tessera.ui.screens.DevicesScreen
import dev.panzer.tessera.ui.screens.EditScreen
import dev.panzer.tessera.ui.screens.GeneratedScreen
import dev.panzer.tessera.ui.screens.GeneratorScreen
import dev.panzer.tessera.ui.screens.GroupEntriesScreen
import dev.panzer.tessera.ui.screens.GroupsScreen
import dev.panzer.tessera.ui.screens.HealthScreen
import dev.panzer.tessera.ui.screens.HeldSaveDialog
import dev.panzer.tessera.ui.screens.HiddenSpacesScreen
import dev.panzer.tessera.ui.screens.HistoryScreen
import dev.panzer.tessera.ui.screens.ImportFlowScreen
import dev.panzer.tessera.ui.screens.ItemScreen
import dev.panzer.tessera.ui.screens.JournalScreen
import dev.panzer.tessera.ui.screens.NextStep
import dev.panzer.tessera.ui.screens.PermissionsScreen
import dev.panzer.tessera.ui.screens.RecoveryDialog
import dev.panzer.tessera.ui.screens.SettingsScreen
import dev.panzer.tessera.ui.screens.SetupScreen
import dev.panzer.tessera.ui.screens.StartScreen
import dev.panzer.tessera.ui.screens.TrashScreen
import dev.panzer.tessera.ui.screens.UnlockScreen
import dev.panzer.tessera.ui.screens.VaultScreen
import dev.panzer.tessera.ui.screens.turnOnBiometric
import dev.panzer.tessera.ui.theme.Palette
import dev.panzer.tessera.ui.theme.TesseraTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import uniffi.tessera.Kind

data class Opening(val route: String, val space: String? = null)

class MainActivity : FragmentActivity() {
    private var pairingLink by mutableStateOf<String?>(null)
    private var opening by mutableStateOf<Opening?>(null)
    private val veil = Veil()
    private val askNetwork = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (!granted) lifecycleScope.launch { TesseraApplication.of(this@MainActivity).settings.decline(setOf(Prompts.NETWORK)) }
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean = Touches.dispatch(event) { super.dispatchTouchEvent(it) }

    @SuppressLint("InlinedApi")
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        window.decorView.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        pairingLink = link(intent)
        opening = route(intent)
        val app = TesseraApplication.of(this)
        lifecycleScope.launch {
            if (Permissions.missing(this@MainActivity, Manifest.permission.ACCESS_LOCAL_NETWORK).isNotEmpty() && Prompts.NETWORK !in app.settings.values.first().declined) {
                askNetwork.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
            }
        }
        setContent {
            val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
            val hiddenInfo by app.vault.hiddenInfo.collectAsStateWithLifecycle()
            LaunchedEffect(settings.secureScreen, hiddenInfo != null, hiddenInfo?.waitingForDevices, hiddenInfo?.weakerDeniability) {
                if (settings.secureScreen || hiddenInfo != null) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            }
            LaunchedEffect(veil) { veil.follow(lifecycle) }
            CompositionLocalProvider(LocalVeil provides veil) {
                TesseraTheme(settings.theme) {
                    Box(Modifier.fillMaxSize().background(Palette.background).veiled().keepsAwake(app)) {
                        Root(this@MainActivity, pairingLink, opening) { opening = null }
                    }
                }
            }
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        veil.focusChanged(hasFocus)
    }

    override fun onStart() {
        super.onStart()
        val app = TesseraApplication.of(this)
        app.returned()
        app.background.foreground()
    }

    override fun onResume() {
        super.onResume()
        TesseraApplication.of(this).returned()
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) TesseraApplication.of(this).left()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        link(intent)?.let { pairingLink = it }
        route(intent)?.let { opening = it }
    }

    private fun link(intent: Intent?): String? =
        intent?.data?.takeIf { it.scheme == "tessera" && it.host == "pair" }?.toString()

    private fun route(intent: Intent?): Opening? = when {
        intent == null -> null
        intent.action == NEW_LOGIN -> Opening("new/${Kind.LOGIN.name}")
        intent.action == OPEN_CHOSEN -> TesseraApplication.of(this).takeChosen()
        else -> TesseraFile.incoming(intent)?.let { Opening(TesseraFile.route(it)) }
    }

    companion object {
        const val OPEN_CHOSEN = "dev.panzer.tessera.OPEN_CHOSEN"
        const val NEW_LOGIN = "dev.panzer.tessera.NEW_LOGIN"
    }
}

private const val PUSH_MILLIS = 340
private val PushEasing = CubicBezierEasing(0.2f, 0.9f, 0.1f, 1f)

private fun popEnter(): EnterTransition =
    slideInHorizontally(tween(PUSH_MILLIS, easing = PushEasing)) { -it / 4 } +
        fadeIn(tween(PUSH_MILLIS, easing = PushEasing), initialAlpha = 0.5f)

private fun popExit(): ExitTransition = slideOutHorizontally(tween(PUSH_MILLIS, easing = PushEasing)) { it }

@Composable
private fun Screen(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(Palette.background)) { content() }
}

@Composable
private fun Root(activity: FragmentActivity, pairingLink: String?, opening: Opening?, onOpened: () -> Unit) {
    val vault = TesseraApplication.of(activity).vault
    val stage by vault.stage.collectAsStateWithLifecycle()
    val unlock by vault.unlock.collectAsStateWithLifecycle()
    AnimatedContent(
        targetState = stage,
        transitionSpec = {
            (fadeIn(tween(260, delayMillis = 60)) + scaleIn(tween(320, easing = PushEasing), initialScale = 0.96f)) togetherWith
                fadeOut(tween(160))
        },
        label = "stage",
    ) { current ->
        Screen {
            when (current) {
                Stage.Unpaired -> StartScreen(activity, pairingLink)
                Stage.Locked -> UnlockScreen(activity)
                Stage.Unlocked -> key(unlock) { Unlocked(activity, opening, onOpened) }
            }
        }
    }
}

@Composable
private fun Unlocked(activity: FragmentActivity, opening: Opening?, onOpened: () -> Unit) {
    val app = TesseraApplication.of(activity)
    val navigation = rememberNavController()
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val mainHandler = remember { android.os.Handler(android.os.Looper.getMainLooper()) }
    val openItem: (String) -> Unit = { id ->
        if (app.vault.cachedOpening(id) != null) {
            navigation.navigate("item/$id")
        } else {
            scope.launch {
                runCatching { app.vault.preloadItem(id) }
                mainHandler.post { navigation.navigate("item/$id") }
            }
        }
    }
    val freshOpen = remember(navigation) {
        FreshOpen(
            scope = scope,
            post = { action -> mainHandler.post(action) },
            currentRoute = { navigation.currentBackStackEntry?.destination?.route },
            active = { scope.isActive },
            preload = { id -> app.vault.preloadItem(id) },
            navigate = { id ->
                navigation.popBackStack()
                navigation.navigate("item/$id")
            },
        )
    }
    val openFresh: (String) -> Unit = { id -> freshOpen.start(id) }
    val space = remember { app.vault.space }
    val pending = app.awaited(space)
    LaunchedEffect(pending) {
        if (pending != null) {
            app.arrived(space)
            navigation.navigate(pending)
        }
    }
    val message: (String) -> Unit = { text ->
        scope.launch(Dispatchers.Main.immediate) {
            snackbar.currentSnackbarData?.dismiss()
            snackbar.showSnackbar(text)
        }
    }
    val undoable: (String, suspend () -> Unit) -> Unit = { text, undo ->
        scope.launch(Dispatchers.Main.immediate) {
            snackbar.currentSnackbarData?.dismiss()
            if (snackbar.showSnackbar(text, actionLabel = activity.getString(R.string.main_undo), duration = SnackbarDuration.Long) == SnackbarResult.ActionPerformed) {
                runCatching { undo() }.onFailure { snackbar.showSnackbar(describe(activity, it)) }
            }
        }
    }
    Box(Modifier.fillMaxSize()) {
        NavHost(
            navController = navigation,
            startDestination = "vault",
            enterTransition = { slideInHorizontally(tween(PUSH_MILLIS, easing = PushEasing)) { it } },
            exitTransition = {
                slideOutHorizontally(tween(PUSH_MILLIS, easing = PushEasing)) { -it / 4 } +
                    fadeOut(tween(PUSH_MILLIS, easing = PushEasing), targetAlpha = 0.5f)
            },
            popEnterTransition = { popEnter() },
            popExitTransition = { popExit() },
            predictivePopEnterTransition = { popEnter() },
            predictivePopExitTransition = { popExit() },
        ) {
            composable("vault") {
                Screen {
                    VaultScreen(
                        onOpen = openItem,
                        onCreate = { kind, group -> navigation.navigate("new/${kind.name}" + (group?.let { "?group=${Uri.encode(it)}" } ?: "")) },
                        onChooseEntries = { navigation.navigate("groupEntries/$it") },
                        onSettings = { navigation.navigate("settings") },
                        onPermissions = { navigation.navigate("permissions") },
                        onStep = { step ->
                            when (step) {
                                NextStep.Autofill -> navigation.navigate("setup")
                                NextStep.Biometric -> scope.launch(Dispatchers.Main.immediate) {
                                    runCatching { turnOnBiometric(activity) }.onFailure { message(describe(activity, it)) }
                                }
                                NextStep.Device -> navigation.navigate("addDevice")
                                NextStep.Import -> navigation.navigate("import")
                            }
                        },
                        onMessage = message,
                        onUndoable = undoable,
                    )
                }
            }
            composable("groupEntries/{id}", arguments = listOf(navArgument("id") { type = NavType.StringType })) { entry ->
                val id = entry.arguments?.getString("id").orEmpty()
                Screen {
                    GroupEntriesScreen(
                        group = id,
                        onBack = { navigation.popBackStack() },
                        onMessage = message,
                        onUndoable = undoable,
                    )
                }
            }
            composable("item/{id}", arguments = listOf(navArgument("id") { type = NavType.StringType })) { entry ->
                val id = entry.arguments?.getString("id").orEmpty()
                Screen {
                    ItemScreen(
                        id = id,
                        onBack = { navigation.popBackStack() },
                        onEdit = { navigation.navigate("edit/$id") },
                        onHistory = { navigation.navigate("history/$id") },
                        onMessage = message,
                        onUndoable = undoable,
                    )
                }
            }
            composable("history/{id}", arguments = listOf(navArgument("id") { type = NavType.StringType })) { entry ->
                Screen {
                    HistoryScreen(
                        id = entry.arguments?.getString("id").orEmpty(),
                        onBack = { navigation.popBackStack() },
                        onMessage = message,
                    )
                }
            }
            composable(
                "new/{kind}?generated={generated}&group={group}",
                arguments = listOf(
                    navArgument("generated") { type = NavType.StringType; nullable = true; defaultValue = null },
                    navArgument("group") { type = NavType.StringType; nullable = true; defaultValue = null },
                ),
            ) { entry ->
                val kind = Kind.valueOf(entry.arguments?.getString("kind") ?: Kind.LOGIN.name)
                Screen {
                    EditScreen(
                        id = null,
                        newKind = kind,
                        onDone = { id ->
                            scope.launch {
                                runCatching { app.vault.preloadItem(id) }
                                mainHandler.post {
                                    navigation.popBackStack()
                                    navigation.navigate("item/$id")
                                }
                            }
                        },
                        onCancel = { navigation.popBackStack() },
                        onTrashed = { navigation.popBackStack("vault", inclusive = false) },
                        onMessage = message,
                        onUndoable = undoable,
                        onOpen = { id ->
                            scope.launch {
                                runCatching { app.vault.preloadItem(id) }
                                mainHandler.post {
                                    navigation.popBackStack()
                                    navigation.navigate("item/$id")
                                }
                            }
                        },
                        onGenerated = { navigation.navigate("generated") },
                        generatedId = entry.arguments?.getString("generated"),
                        newGroupId = entry.arguments?.getString("group"),
                    )
                }
            }
            composable("edit/{id}") { entry ->
                Screen {
                    EditScreen(
                        id = entry.arguments?.getString("id"),
                        newKind = Kind.LOGIN,
                        onDone = { id ->
                            scope.launch {
                                runCatching { app.vault.preloadItem(id) }
                                mainHandler.post { navigation.popBackStack() }
                            }
                        },
                        onCancel = { navigation.popBackStack() },
                        onTrashed = { navigation.popBackStack("vault", inclusive = false) },
                        onMessage = message,
                        onUndoable = undoable,
                        onOpen = openFresh,
                        onGenerated = { navigation.navigate("generated") },
                    )
                }
            }
            composable(
                "settings?changePassword={changePassword}",
                arguments = listOf(navArgument("changePassword") { type = NavType.BoolType; defaultValue = false }),
            ) { entry ->
                val changePassword by entry.savedStateHandle.getStateFlow("changePassword", false).collectAsStateWithLifecycle()
                Screen {
                    SettingsScreen(
                        activity = activity,
                        onBack = { navigation.popBackStack() },
                        onGroups = { navigation.navigate("groups") },
                        onTrash = { navigation.navigate("trash") },
                        onGenerated = { navigation.navigate("generated") },
                        onGenerator = { navigation.navigate("generator") },
                        onHealth = { navigation.navigate("health") },
                        onDevices = { navigation.navigate("devices") },
                        onPermissions = { navigation.navigate("permissions") },
                        onJournal = { navigation.navigate("journal") },
                        onImport = { navigation.navigate("import") },
                        onNextSteps = { navigation.popBackStack("vault", inclusive = false) },
                        onHiddenSpaces = { navigation.navigate("hiddenSpaces") },
                        onMessage = message,
                        openChangePassword = changePassword,
                        onChangePasswordConsumed = { entry.savedStateHandle["changePassword"] = false },
                    )
                }
            }
            composable("setup") { Screen { SetupScreen(activity, onDone = { navigation.popBackStack() }) } }
            composable("groups") { Screen { GroupsScreen(onBack = { navigation.popBackStack() }, onMessage = message, onUndoable = undoable) } }
            composable("hiddenSpaces") { Screen { HiddenSpacesScreen(activity, onBack = { navigation.popBackStack() }, onMessage = message) } }
            composable("devices") {
                Screen {
                    DevicesScreen(
                        onBack = { navigation.popBackStack() },
                        onAdd = { navigation.navigate("addDevice") },
                        onMessage = message,
                        onRemoved = { name ->
                            val app = TesseraApplication.of(activity)
                            scope.launch(Dispatchers.Main.immediate) {
                                app.settings.setDeviceRemoved(true)
                                snackbar.currentSnackbarData?.dismiss()
                                val result = snackbar.showSnackbar(
                                    activity.getString(R.string.devices_removed_keep, name),
                                    actionLabel = activity.getString(R.string.settings_change_password),
                                    duration = SnackbarDuration.Long,
                                )
                                if (result == SnackbarResult.ActionPerformed) {
                                    navigation.navigate("settings?changePassword=true") { popUpTo("vault") }
                                }
                            }
                        },
                        onChangePassword = { navigation.navigate("settings?changePassword=true") { popUpTo("vault") } },
                    )
                }
            }
            composable("addDevice") { Screen { AddDeviceScreen(onBack = { navigation.popBackStack() }, onMessage = message) } }
            composable("generated") {
                Screen {
                    GeneratedScreen(
                        onBack = { navigation.popBackStack() },
                        onSave = { navigation.navigate("new/${Kind.LOGIN.name}?generated=${it.id}") },
                        onMessage = message,
                        onUndoable = undoable,
                    )
                }
            }
            composable("generator") { Screen { GeneratorScreen(onBack = { navigation.popBackStack() }, onGenerated = { navigation.navigate("generated") }) } }
            composable("permissions") { Screen { PermissionsScreen(activity, onBack = { navigation.popBackStack() }) } }
            composable("journal") { Screen { JournalScreen(onBack = { navigation.popBackStack() }, onMessage = message) } }
            composable(
                "import?file={file}",
                arguments = listOf(navArgument("file") { type = NavType.StringType; nullable = true; defaultValue = null }),
            ) { entry ->
                val file = TesseraFile.fromRoute(entry.arguments?.getString("file"))
                Screen {
                    ImportFlowScreen(
                        initialFile = file,
                        onBack = { navigation.popBackStack() },
                        onDone = { groupId ->
                            if (groupId != null) TesseraApplication.of(activity).filters.group.value = groupId
                            navigation.popBackStack("vault", inclusive = false)
                        },
                        onHealth = { navigation.navigate("health") },
                        onMessage = message,
                    )
                }
            }
            composable("health") {
                Screen { HealthScreen(onBack = { navigation.popBackStack() }, onOpen = openItem, onMessage = message) }
            }
            composable("trash") { Screen { TrashScreen(onBack = { navigation.popBackStack() }, onMessage = message) } }
        }
        LaunchedEffect(opening) {
            opening?.let {
                if (it.space == null || it.space == space) {
                    if (it.route.startsWith("item/")) runCatching { app.vault.preloadItem(it.route.removePrefix("item/")) }
                    navigation.navigate(it.route) { popUpTo("vault") }
                }
                onOpened()
            }
        }
        LaunchedEffect(Unit) {
            val vault = TesseraApplication.of(activity).vault
            vault.lockedNotice.collect { applied ->
                if (applied.isNullOrEmpty()) return@collect
                vault.clearLockedNotice()
                val text = applied.joinToString("\n") { SavedOutcomes.lockedMessage(activity, it) }
                val result = snackbar.showSnackbar(text, actionLabel = activity.getString(R.string.journal_title), duration = SnackbarDuration.Long)
                if (result == SnackbarResult.ActionPerformed) navigation.navigate("journal")
            }
        }
        var recovery by remember { mutableStateOf(false) }
        LaunchedEffect(Unit) { recovery = runCatching { TesseraApplication.of(activity).vault.needsRecovery() }.getOrDefault(false) }
        if (recovery) RecoveryDialog(onDone = { recovery = false }, onMessage = message)
        val held by TesseraApplication.of(activity).vault.held.collectAsStateWithLifecycle()
        held.firstOrNull()?.let { draft -> HeldSaveDialog(draft, onMessage = message) }
        val current by navigation.currentBackStackEntryAsState()
        val route = current?.destination?.route
        SnackbarHost(
            snackbar,
            modifier = Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = if (route == "vault") 104.dp else 16.dp),
        ) { data ->
            val swipe = rememberSwipeToDismissBoxState()
            LaunchedEffect(swipe.currentValue) { if (swipe.currentValue != SwipeToDismissBoxValue.Settled) data.dismiss() }
            SwipeToDismissBox(swipe, backgroundContent = {}) {
                Snackbar(data, containerColor = Palette.raised, contentColor = Palette.text, actionColor = Palette.accent)
            }
        }
    }
}