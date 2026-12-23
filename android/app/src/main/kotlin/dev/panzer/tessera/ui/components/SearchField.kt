package dev.panzer.tessera.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Icon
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.ui.theme.Palette

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SearchField(query: String, onFocus: (Boolean) -> Unit, onChange: (String) -> Unit) {
    val app = TesseraApplication.of(LocalContext.current)
    val focus = LocalFocusManager.current
    val keyboard = WindowInsets.isImeVisible
    LaunchedEffect(keyboard) { if (!keyboard) focus.clearFocus() }
    val search = stringResource(R.string.vault_search)
    val field = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val edge by animateColorAsState(if (focused) Palette.accent else Palette.outline, label = "searchEdge")
    Row(
        modifier = Modifier
            .padding(horizontal = 20.dp, vertical = 4.dp)
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .background(Palette.raised)
            .border(1.dp, edge, MaterialTheme.shapes.small)
            .pointerInput(Unit) { detectTapGestures { field.requestFocus() } }
            .padding(start = 14.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Search, contentDescription = null, tint = Palette.faint, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(10.dp))
        Box(Modifier.weight(1f).padding(vertical = 13.dp)) {
            if (query.isEmpty()) Text(search, color = Palette.faint, fontSize = 17.sp)
            BasicTextField(
                value = query,
                onValueChange = {
                    app.touched()
                    onChange(it)
                },
                singleLine = true,
                textStyle = TextStyle(color = Palette.text, fontSize = 17.sp),
                cursorBrush = SolidColor(Palette.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { focus.clearFocus() }),
                modifier = Modifier
                    .fillMaxWidth()
                    .focusRequester(field)
                    .onFocusChanged {
                        focused = it.isFocused
                        onFocus(it.isFocused)
                    }
                    .semantics { contentDescription = search }
                    .testTag("search"),
            )
        }
        AnimatedVisibility(visible = query.isNotEmpty(), enter = fadeIn() + scaleIn(initialScale = 0.6f), exit = fadeOut() + scaleOut(targetScale = 0.6f)) {
            Box(
                Modifier.size(40.dp).clip(CircleShape).clickable(role = Role.Button) { onChange("") }.testTag("clearSearch"),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Close, contentDescription = stringResource(R.string.vault_clear_search), tint = Palette.muted, modifier = Modifier.size(20.dp))
            }
        }
        if (query.isEmpty()) Spacer(Modifier.width(10.dp))
    }
    Spacer(Modifier.height(12.dp))
}
