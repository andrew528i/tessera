package dev.panzer.tessera.ui.components

import android.graphics.Bitmap
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.panzer.tessera.R
import dev.panzer.tessera.TesseraApplication
import dev.panzer.tessera.data.Apps
import dev.panzer.tessera.data.Search
import dev.panzer.tessera.data.Tags
import dev.panzer.tessera.data.WebsiteIcons
import dev.panzer.tessera.ui.continueMarkdownList
import dev.panzer.tessera.ui.theme.ChoiceShape
import dev.panzer.tessera.ui.theme.Mono
import dev.panzer.tessera.ui.theme.Palette
import dev.panzer.tessera.ui.theme.TagShape
import uniffi.tessera.Entry
import uniffi.tessera.Tag

@Composable
fun Avatar(title: String, size: Dp = 42.dp, websites: List<String> = emptyList(), retryIcon: Boolean = false) {
    Tile(title, rememberWebsiteIcon(websites, retryIcon), size)
}

@Composable
fun rememberWebsiteIcon(websites: List<String>, retryIcon: Boolean = false): ImageBitmap? {
    val context = LocalContext.current
    val icon by produceState<ImageBitmap?>(null, websites) {
        val packages = websites.mapNotNull { url ->
            url.trim().lowercase().takeIf { it.startsWith("androidapp://") }?.removePrefix("androidapp://")
        }.distinct()
        val vault = TesseraApplication.of(context).vault
        if (packages.isNotEmpty()) {
            for (packageName in packages) {
                val found = Apps.resolve(context, packageName, vault).icon ?: continue
                value = found
                break
            }
        }
        if (value == null) {
            val hidden = vault.isHidden()
            var shown: String? = null
            websites.mapNotNull(Search::site).distinct().forEach { site ->
                val found = WebsiteIcons.load(context, site, fetch = !hidden) ?: return@forEach
                if (found.width > (value?.width ?: 0)) {
                    value = found
                    shown = site
                }
            }
            if (retryIcon && !hidden) {
                val target = shown ?: websites.mapNotNull(Search::site).firstOrNull()
                target?.let { site -> WebsiteIcons.retry(context, site)?.let { value = it } }
            }
        }
    }
    return icon
}

@Composable
fun Tile(
    title: String,
    icon: ImageBitmap?,
    size: Dp,
    modifier: Modifier = Modifier,
    logo: Boolean = false,
    painter: Painter? = null,
    iconTag: String = "tileIcon",
) {
    val shape = RoundedCornerShape(size * 0.28f)
    val hasImage = icon != null || painter != null
    val base = modifier.size(size).clip(shape)
    val image = if (logo) Modifier.size(size * 0.625f) else Modifier.fillMaxSize()
    val scale = if (logo) ContentScale.Fit else ContentScale.Crop
    Box(
        modifier = if (hasImage) {
            base.background(Palette.logoTile).border(0.5.dp, Palette.logoBorder, shape)
        } else {
            base.background(Palette.tile(title))
        },
        contentAlignment = Alignment.Center,
    ) {
        if (icon != null) {
            Image(icon, contentDescription = null, modifier = image.testTag(iconTag), contentScale = scale)
        } else if (painter != null) {
            Image(painter, contentDescription = null, modifier = image.testTag(iconTag), contentScale = scale)
        } else {
            Text(
                text = title.trim().firstOrNull()?.uppercase() ?: "?",
                color = Palette.letter,
                fontWeight = FontWeight.SemiBold,
                fontSize = (size.value * 0.4f).sp,
            )
        }
    }
}

@Composable
fun Mark(size: Dp, modifier: Modifier = Modifier) {
    val gap = size * 0.08f
    val tile = (size - gap) / 2
    val shape = RoundedCornerShape(tile * 0.22f)
    Column(modifier.clearAndSetSemantics { }, verticalArrangement = Arrangement.spacedBy(gap)) {
        Row(horizontalArrangement = Arrangement.spacedBy(gap)) {
            Box(Modifier.size(tile).clip(shape).background(Palette.text))
            Box(Modifier.size(tile).clip(shape).background(Palette.accent))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(gap)) {
            Box(Modifier.size(tile).clip(shape).background(Palette.muted))
            Box(Modifier.size(tile).clip(shape).background(Palette.text))
        }
    }
}

@Composable
fun Panel(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.medium,
        color = Palette.surface,
        border = BorderStroke(1.dp, Palette.outline),
        content = content,
    )
}

@Composable
fun PanelSlice(first: Boolean, last: Boolean, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val radius = 18.dp
    val surface = Palette.surface
    val outline = Palette.outline
    val top = if (first) radius else 0.dp
    val bottom = if (last) radius else 0.dp
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(topStart = top, topEnd = top, bottomStart = bottom, bottomEnd = bottom))
            .background(surface)
            .drawWithContent {
                drawContent()
                val line = 1.dp.toPx()
                val hidden = radius.toPx() * 2
                val start = if (first) line / 2 else -hidden
                val end = if (last) size.height - line / 2 else size.height + hidden
                drawRoundRect(outline, Offset(line / 2, start), Size(size.width - line, end - start), CornerRadius(radius.toPx() - line / 2), style = Stroke(line))
            },
    ) {
        content()
        if (!last) Divider()
    }
}

@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text.uppercase(),
        style = MaterialTheme.typography.labelSmall,
        color = Palette.faint,
        modifier = modifier.padding(bottom = 8.dp, top = 4.dp),
    )
}

@Composable
fun PrimaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    busy: Boolean = false,
    tag: String = "",
    fill: Boolean = true,
) {
    val shape = MaterialTheme.shapes.small
    val source = remember { MutableInteractionSource() }
    Box(
        modifier = modifier
            .scaled(pressedScale(source))
            .widthIn(min = 96.dp)
            .heightIn(min = 44.dp)
            .clip(shape)
            .background(if (enabled) Palette.accent else Palette.raised)
            .clickable(interactionSource = source, indication = LocalIndication.current, enabled = enabled && !busy, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = text }
            .padding(horizontal = 20.dp, vertical = 8.dp)
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        if (busy) {
            CircularProgressIndicator(modifier = Modifier.size(22.dp), color = Color.White, strokeWidth = 2.dp)
        } else {
            Text(text, style = MaterialTheme.typography.labelLarge, color = if (enabled) Color.White else Palette.faint, textAlign = TextAlign.Center)
        }
    }
}

@Composable
fun OutlinedButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, color: Color = Palette.accent, tag: String = "", fill: Boolean = true, enabled: Boolean = true, busy: Boolean = false) {
    val shape = MaterialTheme.shapes.small
    val tint = outlinedTint(enabled, color, Palette.faint)
    val source = remember { MutableInteractionSource() }
    Box(
        modifier = modifier
            .scaled(pressedScale(source))
            .widthIn(min = 96.dp)
            .heightIn(min = 44.dp)
            .clip(shape)
            .border(1.dp, tint, shape)
            .clickable(interactionSource = source, indication = LocalIndication.current, enabled = enabled && !busy, role = Role.Button, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 8.dp)
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = MaterialTheme.typography.labelLarge, color = tint, textAlign = TextAlign.Center)
    }
}

internal fun outlinedTint(enabled: Boolean, color: Color, disabled: Color): Color =
    if (enabled) color else disabled.copy(alpha = 0.45f)

@Composable
fun QuietButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, color: Color = Palette.accent, tag: String = "", flush: Boolean = false, enabled: Boolean = true, icon: ImageVector? = null) {
    val tint = if (enabled) color else Palette.faint
    Row(
        modifier = modifier
            .clip(MaterialTheme.shapes.small)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = if (flush) 0.dp else 14.dp, vertical = 12.dp)
            .testTag(tag),
        horizontalArrangement = if (flush) Arrangement.Start else Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(8.dp))
        }
        Text(text, style = MaterialTheme.typography.labelLarge, color = tint, textAlign = if (flush) TextAlign.Start else TextAlign.Center)
    }
}

@Composable
fun spacePasswordLabel(): String =
    stringResource(if (TesseraApplication.of(LocalContext.current).vault.isHidden()) R.string.space_password else R.string.backup_master_password)

@Composable
fun spacePasswordReason(): String =
    stringResource(if (TesseraApplication.of(LocalContext.current).vault.isHidden()) R.string.reason_space_password else R.string.reason_master_password)

@Composable
fun DisabledReason(text: String, modifier: Modifier = Modifier, tag: String = "", show: Boolean = true) {
    Box(modifier.heightIn(min = 20.dp)) {
        if (show) Text(text, style = MaterialTheme.typography.bodyMedium, color = Palette.muted, modifier = Modifier.testTag(tag))
    }
}

@Composable
fun TesseraTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    secret: Boolean = false,
    singleLine: Boolean = true,
    monospace: Boolean = false,
    keyboardType: KeyboardType = KeyboardType.Text,
    imeAction: ImeAction = ImeAction.Next,
    onDone: () -> Unit = {},
    capitalize: Boolean = false,
    tag: String = "",
    focusRequester: FocusRequester? = null,
    trailing: @Composable (() -> Unit)? = null,
    typed: ((String) -> String)? = null,
    shown: (String) -> String = { it },
    problem: String? = null,
    insist: Boolean = false,
    supporting: @Composable (() -> Unit)? = null,
    highlight: VisualTransformation? = null,
    markdownLists: Boolean = false,
) {
    val app = TesseraApplication.of(LocalContext.current)
    var revealed by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    var editing by remember { mutableStateOf(TextFieldValue(value, TextRange(0))) }
    val current = if (editing.text == value) editing else TextFieldValue(value, TextRange(if (focused) value.length else 0))
    val shownProblem = problem?.takeIf { insist || !focused }
    val bring = remember { BringIntoViewRequester() }
    LaunchedEffect(shownProblem, insist) { if (shownProblem != null && insist) bring.bringIntoView() }
    Column(modifier = modifier.fillMaxWidth().bringIntoViewRequester(bring)) {
        if (label.isNotEmpty()) {
            Text(label, style = MaterialTheme.typography.labelMedium, color = Palette.muted, modifier = Modifier.padding(bottom = 6.dp))
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(MaterialTheme.shapes.small)
                .background(Palette.raised)
                .border(1.dp, if (shownProblem != null) Palette.warning else if (focused) Palette.accent else Palette.outline, MaterialTheme.shapes.small)
                .padding(start = 16.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BasicTextField(
                value = current,
                onValueChange = { entered ->
                    app.touched()
                    val next = (if (markdownLists && (!secret || revealed)) continueMarkdownList(current, entered) else null) ?: entered
                    val cleaned = typed?.invoke(next.text) ?: next.text
                    editing = when {
                        cleaned == next.text -> next
                        next.selection.end >= next.text.length -> TextFieldValue(cleaned, TextRange(cleaned.length))
                        else -> TextFieldValue(cleaned, TextRange(next.selection.end.coerceAtMost(cleaned.length)))
                    }
                    if (cleaned != value) onValueChange(cleaned)
                },
                modifier = Modifier
                    .weight(1f)
                    .padding(vertical = 15.dp)
                    .let { if (focusRequester != null) it.focusRequester(focusRequester) else it }
                    .let { if (label.isNotEmpty()) it.semantics { contentDescription = label } else it }
                    .let { if (shownProblem != null) it.semantics { error(shownProblem) } else it }
                    .onFocusChanged {
                        focused = it.isFocused
                        editing = editing.copy(selection = TextRange(if (it.isFocused) editing.text.length else 0))
                    }
                    .testTag(tag),
                singleLine = singleLine,
                minLines = if (singleLine) 1 else 3,
                textStyle = TextStyle(
                    color = Palette.text,
                    fontSize = 17.sp,
                    fontFamily = if (monospace || (secret && revealed)) Mono else null,
                ),
                cursorBrush = SolidColor(Palette.accent),
                visualTransformation = when {
                    typed != null -> Masked(shown, hidden = secret && !revealed)
                    secret && !revealed -> PasswordVisualTransformation()
                    highlight != null -> highlight
                    else -> VisualTransformation.None
                },
                keyboardOptions = KeyboardOptions(
                    keyboardType = when {
                        secret && (keyboardType == KeyboardType.Number || keyboardType == KeyboardType.NumberPassword) -> KeyboardType.NumberPassword
                        secret -> KeyboardType.Password
                        else -> keyboardType
                    },
                    imeAction = if (singleLine) imeAction else ImeAction.Default,
                    autoCorrectEnabled = !secret && keyboardType == KeyboardType.Text && capitalize,
                    capitalization = if (capitalize) KeyboardCapitalization.Sentences else KeyboardCapitalization.None,
                ),
                keyboardActions = KeyboardActions(onDone = { onDone() }, onGo = { onDone() }, onSearch = { onDone() }),
            )
            if (secret) {
                IconButton(onClick = { revealed = !revealed }) {
                    Icon(
                        if (revealed) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                        contentDescription = if (revealed) stringResource(R.string.field_hide) else stringResource(R.string.field_show),
                        tint = Palette.muted,
                    )
                }
            }
            trailing?.invoke()
            if (!secret && trailing == null) Spacer(Modifier.width(10.dp))
        }
        if (shownProblem != null) {
            Text(
                shownProblem,
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.warning,
                modifier = Modifier.padding(top = 6.dp).testTag("$tag:problem"),
            )
        } else {
            supporting?.invoke()
        }
    }
}

@Composable
fun FieldRow(
    label: String,
    value: String,
    protected: Boolean,
    onCopy: (() -> Unit)?,
    modifier: Modifier = Modifier,
    monospace: Boolean = false,
    onClick: (() -> Unit)? = onCopy,
    trailing: @Composable (() -> Unit)? = null,
    masked: String = "••••••••••••",
    badge: String? = null,
) {
    var revealed by remember(value) { mutableStateOf(false) }
    Row(
        modifier = modifier
            .fillMaxWidth()
            .let { if (onClick != null) it.clickable(onClick = onClick) else it }
            .padding(start = 18.dp, end = 6.dp, top = 12.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(label, style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                if (badge != null) {
                    Spacer(Modifier.width(8.dp))
                    Text(badge, style = MaterialTheme.typography.labelSmall, color = Palette.accent, modifier = Modifier.testTag("fieldBadge"))
                }
            }
            Spacer(Modifier.height(3.dp))
            if (protected) {
                if (revealed) {
                    SelectionContainer {
                        Text(text = value, style = MaterialTheme.typography.bodyLarge, fontFamily = Mono, color = Palette.text)
                    }
                } else {
                    Text(text = masked, style = MaterialTheme.typography.bodyLarge, color = Palette.text, maxLines = 1)
                }
            } else {
                SelectionContainer {
                    Text(text = value, style = MaterialTheme.typography.bodyLarge, fontFamily = if (monospace) Mono else null, color = Palette.text)
                }
            }
        }
        if (protected) {
            IconButton(onClick = { revealed = !revealed }) {
                Icon(
                    if (revealed) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                    contentDescription = if (revealed) stringResource(R.string.field_hide_named, label) else stringResource(R.string.field_show_named, label),
                    tint = Palette.muted,
                )
            }
        }
        if (onCopy != null) CopyButton(stringResource(R.string.field_copy_named, label), onCopy, tag = "fieldCopy")
        trailing?.invoke()
    }
}

@Composable
fun Divider() {
    Box(Modifier.fillMaxWidth().padding(start = 18.dp).height(1.dp).background(Palette.outline))
}

@Composable
fun Countdown(remaining: Long, period: Long, modifier: Modifier = Modifier, size: Dp = 26.dp) {
    val fraction by animateFloatAsState(remaining.toFloat() / period.coerceAtLeast(1), tween(400), label = "countdown")
    val color = when {
        remaining <= 5 -> Palette.danger
        remaining <= 10 -> Palette.warning
        else -> Palette.accent
    }
    val track = Palette.outline
    Box(
        modifier = modifier.size(size).drawBehind {
            val stroke = 3.dp.toPx()
            val inset = stroke / 2
            val arc = Size(this.size.width - stroke, this.size.height - stroke)
            drawArc(track, 0f, 360f, false, Offset(inset, inset), arc, style = Stroke(stroke))
            drawArc(color, -90f, 360f * fraction, false, Offset(inset, inset), arc, style = Stroke(stroke, cap = StrokeCap.Round))
        },
        contentAlignment = Alignment.Center,
    ) {
        Text("$remaining", fontSize = (size.value * 0.36f).sp, color = Palette.muted)
    }
}

@Composable
fun Pill(text: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, tag: String = "") {
    Box(
        modifier = modifier
            .clip(ChoiceShape)
            .background(if (selected) Palette.selected else Palette.raised)
            .border(1.dp, if (selected) Palette.selected else Palette.outline, ChoiceShape)
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 9.dp)
            .testTag(tag),
    ) {
        Text(text, style = MaterialTheme.typography.labelLarge, color = if (selected) Palette.onSelected else Palette.text, maxLines = 1)
    }
}

@Composable
fun IconAction(icon: ImageVector, description: String, onClick: () -> Unit, tint: Color = Palette.text, tag: String = "") {
    IconButton(onClick = onClick, modifier = Modifier.testTag(tag)) {
        Icon(icon, contentDescription = description, tint = tint)
    }
}

@Composable
fun SettingRow(title: String, subtitle: String?, onClick: (() -> Unit)?, trailing: @Composable (() -> Unit)? = null, tag: String = "", color: Color = Palette.text, leading: @Composable (() -> Unit)? = null, subtitleFullWidth: Boolean = false, toggled: Boolean? = null, onToggle: ((Boolean) -> Unit)? = null) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .let {
                when {
                    onClick != null -> it.clickable(onClick = onClick)
                    toggled != null && onToggle != null -> it.toggleable(value = toggled, role = Role.Switch, onValueChange = onToggle)
                    else -> it
                }
            }
            .then(if (subtitle == null) Modifier.height(52.dp) else Modifier.padding(vertical = 14.dp))
            .padding(horizontal = 18.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        if (leading != null) {
            leading()
            Spacer(Modifier.width(12.dp))
        }
        if (subtitleFullWidth && trailing != null) {
            Column(modifier = Modifier.weight(1f)) {
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(title, style = MaterialTheme.typography.bodyLarge, color = color, modifier = Modifier.weight(1f))
                    Spacer(Modifier.width(12.dp))
                    trailing()
                }
                if (subtitle != null) {
                    Spacer(Modifier.height(2.dp))
                    Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                }
            }
        } else {
            Column(modifier = Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.bodyLarge, color = color)
                if (subtitle != null) {
                    Spacer(Modifier.height(2.dp))
                    Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = Palette.muted)
                }
            }
            if (trailing != null) {
                Spacer(Modifier.width(12.dp))
                trailing()
            }
        }
    }
}

val ScreenPadding = PaddingValues(horizontal = 20.dp)


@Composable
fun EntryChoice(entry: Entry, tag: String, modifier: Modifier = Modifier, held: Boolean = false, onClick: () -> Unit) {
    Row(
        modifier.fillMaxWidth().background(heldTint(held)).clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = 10.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Avatar(entry.title, size = 38.dp, websites = entry.urls)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            EntryLines(entry.title, entry.tags, entry.username)
        }
    }
}

@Composable
fun EntryLines(title: String, tags: List<Tag>, detail: String?) {
    Box(contentAlignment = Alignment.CenterStart) {
        if (detail == null) {
            Column(Modifier.alpha(0f).clearAndSetSemantics { }) {
                Text(" ", style = MaterialTheme.typography.titleMedium)
                Text(" ", style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 4.dp))
            }
        }
        Column {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                tags.forEach { TagLabel(it) }
            }
            if (detail != null) {
                Text(detail, color = Palette.muted, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
            }
        }
    }
}

@Composable
fun TagLabel(tag: Tag) {
    val tint = tagTint(tag)
    Box(
        modifier = Modifier
            .height(20.dp)
            .clip(TagShape)
            .background(tint.copy(alpha = 0.12f))
            .border(1.dp, tint.copy(alpha = 0.24f), TagShape)
            .padding(horizontal = 8.dp)
            .testTag("tag:${tag.name.lowercase()}"),
        contentAlignment = Alignment.Center,
    ) {
        Text(text = stringResource(Tags.name(tag)), color = tint, style = TagText, maxLines = 1)
    }
}

private val TagText = TextStyle(
    fontSize = 11.sp,
    fontWeight = FontWeight.Medium,
    letterSpacing = 0.2.sp,
    lineHeight = 12.sp,
    platformStyle = PlatformTextStyle(includeFontPadding = false),
    lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.Both),
)

@Composable
fun TagChip(tag: Tag, count: Int, selected: Boolean, onClick: () -> Unit) {
    val tint = tagTint(tag)
    Box(
        modifier = Modifier
            .clip(ChoiceShape)
            .background(if (selected) tint else Palette.raised)
            .border(1.dp, if (selected) tint else Palette.outline, ChoiceShape)
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 7.dp)
            .testTag("tagFilter:${tag.name.lowercase()}"),
    ) {
        Text(
            "${stringResource(Tags.name(tag))}  $count",
            style = MaterialTheme.typography.labelLarge,
            color = if (selected) Palette.onSelected else tint,
            maxLines = 1,
        )
    }
}

@Composable
@ReadOnlyComposable
fun tagTint(tag: Tag): Color = when (tag) {
    Tag.NOTE -> Palette.warning
    Tag.CARD -> Palette.coral
    Tag.SSH -> Palette.steel
    Tag.WIFI -> Palette.accent
    Tag.APP -> Palette.teal
    Tag.TOTP -> Palette.synced
    Tag.PASSKEY -> Palette.violet
    Tag.FILES -> Palette.muted
}

@Composable
fun StatusMark(icon: ImageVector, tint: Color) {
    Box(
        Modifier.size(40.dp).clip(CircleShape).background(tint.copy(alpha = 0.15f)),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(22.dp))
    }
}

@Composable
fun SelectionMark(selected: Boolean, modifier: Modifier = Modifier) {
    val fill by animateColorAsState(if (selected) Palette.accent else Color.Transparent, label = "selectionFill")
    val line by animateColorAsState(if (selected) Palette.accent else Palette.faint, label = "selectionLine")
    val pop = remember { Animatable(1f) }
    var was by remember { mutableStateOf(selected) }
    LaunchedEffect(selected) {
        if (selected && !was) {
            pop.snapTo(SELECTION_POP)
            pop.animateTo(1f, spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium))
        }
        was = selected
    }
    Box(
        modifier = modifier
            .scaled(pop.value)
            .size(24.dp)
            .clip(CircleShape)
            .background(fill)
            .border(1.dp, line, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        if (selected) Icon(Icons.Rounded.Check, contentDescription = null, tint = Color.White, modifier = Modifier.size(16.dp))
    }
}

private const val SELECTION_POP = 0.7f

@Composable
fun heldTint(held: Boolean): Color = animateColorAsState(if (held) Palette.accent.copy(alpha = 0.16f) else Color.Transparent, label = "held").value

private class Masked(private val shown: (String) -> String, private val hidden: Boolean) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        val raw = text.text
        val display = shown(raw)
        val positions = IntArray(raw.length + 1) { display.length }
        var matched = 0
        display.forEachIndexed { index, character ->
            if (matched < raw.length && character == raw[matched]) positions[matched++] = index
        }
        if (matched < raw.length) return TransformedText(AnnotatedString(if (hidden) "•".repeat(raw.length) else raw), OffsetMapping.Identity)
        val drawn = if (hidden) display.map { if (it.isLetterOrDigit()) '•' else it }.joinToString("") else display
        val mapping = object : OffsetMapping {
            override fun originalToTransformed(offset: Int): Int = positions[offset.coerceIn(0, raw.length)]
            override fun transformedToOriginal(offset: Int): Int = positions.take(raw.length).count { it < offset }
        }
        return TransformedText(AnnotatedString(drawn), mapping)
    }
}
