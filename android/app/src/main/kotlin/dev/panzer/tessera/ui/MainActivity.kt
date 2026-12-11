package dev.panzer.tessera.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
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
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.SETUP_VERSION
import dev.panzer.tessera.data.AppSettings
import dev.panzer.tessera.data.Stage
import dev.panzer.tessera.ui.screens.EditScreen
import dev.panzer.tessera.ui.screens.GeneratedScreen
import dev.panzer.tessera.ui.screens.GroupsScreen
import dev.panzer.tessera.ui.screens.ItemScreen
import dev.panzer.tessera.ui.screens.PairScreen
import dev.panzer.tessera.ui.screens.SettingsScreen
import dev.panzer.tessera.ui.screens.SetupScreen
import dev.panzer.tessera.ui.screens.TrashScreen
import dev.panzer.tessera.ui.screens.UnlockScreen
import dev.panzer.tessera.ui.screens.VaultScreen
import dev.panzer.tessera.ui.theme.Palette
import dev.panzer.tessera.ui.theme.TesseraTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import uniffi.tessera.Kind

class MainActivity : FragmentActivity() {
    private var pairingLink by mutableStateOf<String?>(null)
    private val askNetwork = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        pairingLink = link(intent)
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.ACCESS_LOCAL_NETWORK) != PackageManager.PERMISSION_GRANTED) {
            askNetwork.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
        }
        val app = TesseraApplication.of(this)
        setContent {
            val settings by app.settings.values.collectAsStateWithLifecycle(AppSettings())
            LaunchedEffect(settings.secureScreen) {
                if (settings.secureScreen) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            }
            TesseraTheme {
                Box(Modifier.fillMaxSize().background(Palette.background)) {
                    Root(this@MainActivity, pairingLink)
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        link(intent)?.let { pairingLink = it }
    }

    private fun link(intent: Intent?): String? =
        intent?.data?.takeIf { it.scheme == "tessera" && it.host == "pair" }?.toString()
}

private const val PUSH_MILLIS = 340
private val PushEasing = CubicBezierEasing(0.2f, 0.9f, 0.1f, 1f)

@Composable
private fun Screen(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().background(Palette.background)) { content() }
}

@Composable
private fun Root(activity: FragmentActivity, pairingLink: String?) {
    val vault = TesseraApplication.of(activity).vault
    val stage by vault.stage.collectAsStateWithLifecycle()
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
                Stage.Unpaired -> PairScreen(pairingLink)
                Stage.Locked -> UnlockScreen(activity)
                Stage.Unlocked -> Unlocked(activity)
            }
        }
    }
}

@Composable
private fun Unlocked(activity: FragmentActivity) {
    val navigation = rememberNavController()
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val message: (String) -> Unit = { text -> scope.launch(Dispatchers.Main.immediate) { snackbar.showSnackbar(text) } }
    Box(Modifier.fillMaxSize()) {
        NavHost(
            navController = navigation,
            startDestination = "vault",
            enterTransition = { slideInHorizontally(tween(PUSH_MILLIS, easing = PushEasing)) { it } },
            exitTransition = {
                slideOutHorizontally(tween(PUSH_MILLIS, easing = PushEasing)) { -it / 4 } +
                    fadeOut(tween(PUSH_MILLIS, easing = PushEasing), targetAlpha = 0.5f)
            },
            popEnterTransition = {
                slideInHorizontally(tween(PUSH_MILLIS, easing = PushEasing)) { -it / 4 } +
                    fadeIn(tween(PUSH_MILLIS, easing = PushEasing), initialAlpha = 0.5f)
            },
            popExitTransition = { slideOutHorizontally(tween(PUSH_MILLIS, easing = PushEasing)) { it } },
        ) {
            composable("vault") {
                Screen {
                    VaultScreen(
                        onOpen = { navigation.navigate("item/$it") },
                        onCreate = { navigation.navigate("new/${it.name}") },
                        onSettings = { navigation.navigate("settings") },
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
                        onMessage = message,
                    )
                }
            }
            composable(
                "new/{kind}?generated={generated}",
                arguments = listOf(navArgument("generated") { type = NavType.StringType; nullable = true; defaultValue = null }),
            ) { entry ->
                val kind = Kind.valueOf(entry.arguments?.getString("kind") ?: Kind.LOGIN.name)
                Screen {
                    EditScreen(
                        id = null,
                        newKind = kind,
                        onDone = { id ->
                            navigation.popBackStack()
                            navigation.navigate("item/$id")
                        },
                        onCancel = { navigation.popBackStack() },
                        generatedId = entry.arguments?.getString("generated"),
                    )
                }
            }
            composable("edit/{id}") { entry ->
                Screen {
                    EditScreen(
                        id = entry.arguments?.getString("id"),
                        newKind = Kind.LOGIN,
                        onDone = { navigation.popBackStack() },
                        onCancel = { navigation.popBackStack() },
                    )
                }
            }
            composable("settings") {
                Screen {
                    SettingsScreen(
                        activity = activity,
                        onBack = { navigation.popBackStack() },
                        onGroups = { navigation.navigate("groups") },
                        onTrash = { navigation.navigate("trash") },
                        onSetup = { navigation.navigate("setup") },
                        onGenerated = { navigation.navigate("generated") },
                        onMessage = message,
                    )
                }
            }
            composable("setup") { Screen { SetupScreen(activity, onDone = { navigation.popBackStack() }) } }
            composable("groups") { Screen { GroupsScreen(onBack = { navigation.popBackStack() }, onMessage = message) } }
            composable("generated") {
                Screen {
                    GeneratedScreen(
                        onBack = { navigation.popBackStack() },
                        onSave = { navigation.navigate("new/${Kind.LOGIN.name}?generated=${it.id}") },
                        onMessage = message,
                    )
                }
            }
            composable("trash") { Screen { TrashScreen(onBack = { navigation.popBackStack() }, onMessage = message) } }
        }
        LaunchedEffect(Unit) {
            if (TesseraApplication.of(activity).settings.values.first().setupSeen < SETUP_VERSION) navigation.navigate("setup")
        }
        SnackbarHost(snackbar, modifier = Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(16.dp)) { data ->
            Snackbar(containerColor = Palette.raised, contentColor = Palette.text) { Text(data.visuals.message) }
        }
    }
}
