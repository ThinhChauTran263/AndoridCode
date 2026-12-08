package dev.androidcode.app.presentation.editor

import android.graphics.Typeface
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.NoteAdd
import androidx.compose.material.icons.automirrored.rounded.Redo
import androidx.compose.material.icons.automirrored.rounded.Undo
import androidx.compose.material.icons.automirrored.rounded.WrapText
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.DoneAll
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.rounded.FileDownload
import androidx.compose.material.icons.rounded.FileUpload
import androidx.compose.material.icons.rounded.FindReplace
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Save
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeMotion
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeSemanticColors
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.AppleIconTile
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.DoubleBezelCard
import dev.androidcode.app.designsystem.GlassButtonStyle
import dev.androidcode.app.designsystem.GlassHairlineDivider
import dev.androidcode.app.designsystem.GlassThickness
import dev.androidcode.app.designsystem.GlassTone
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.designsystem.LiquidGlassTextField
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitStatusData
import dev.androidcode.app.presentation.AdeUiState
import io.github.rosemoe.sora.event.ContentChangeEvent
import io.github.rosemoe.sora.event.SelectionChangeEvent
import io.github.rosemoe.sora.widget.CodeEditor
import io.github.rosemoe.sora.widget.EditorSearcher
import io.github.rosemoe.sora.widget.SelectionMovement
import io.github.rosemoe.sora.widget.schemes.EditorColorScheme

private data class SymbolKey(val label: String, val insert: String? = null, val action: String? = null)

private val PROGRAMMING_SYMBOLS: List<SymbolKey> = listOf(
    SymbolKey("Tab", insert = "  "),
    SymbolKey("{", insert = "{"),
    SymbolKey("}", insert = "}"),
    SymbolKey("(", insert = "("),
    SymbolKey(")", insert = ")"),
    SymbolKey("[", insert = "["),
    SymbolKey("]", insert = "]"),
    SymbolKey("/", insert = "/"),
    SymbolKey("|", insert = "|"),
    SymbolKey("=", insert = "="),
    SymbolKey(";", insert = ";"),
    SymbolKey("←", action = "LEFT"),
    SymbolKey("↓", action = "DOWN"),
    SymbolKey("↑", action = "UP"),
    SymbolKey("→", action = "RIGHT"),
)

private val EditorDarkBg = Color(0xFF0B0E14)
private val EditorLightBg = Color(0xFFFFFFFF)
private val RustAccentColor = Color(0xFFF97316)

@Composable
fun CodeEditorScreen(
    state: AdeUiState,
    onOpenFile: (String) -> Unit,
    onContentChanged: (String) -> Unit,
    onSaveFile: () -> Unit,
    onRefreshTree: () -> Unit,
    onOpenGitSheet: (Boolean) -> Unit,
    onLoadGitDiff: (String) -> Unit,
    onCommitGit: (String) -> Unit,
    onImportSafFolder: () -> Unit,
    onExportSafFolder: () -> Unit,
    onCloseTab: (String) -> Unit = {},
    onCreateNewFile: (String) -> Unit = {},
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    var showFileTree by rememberSaveable { mutableStateOf(false) }
    var fileTreeInitialized by rememberSaveable { mutableStateOf(false) }
    var showFindBar by rememberSaveable { mutableStateOf(false) }
    var showNewFileDialog by rememberSaveable { mutableStateOf(false) }
    var wordWrap by rememberSaveable { mutableStateOf(false) }
    var findQuery by rememberSaveable { mutableStateOf("") }
    var replaceQuery by rememberSaveable { mutableStateOf("") }
    var cursorLine by remember { mutableIntStateOf(1) }
    var cursorCol by remember { mutableIntStateOf(1) }
    var editorRef by remember { mutableStateOf<CodeEditor?>(null) }
    var appliedLangPath by remember { mutableStateOf<String?>(null) }

    // Memoize studio-grade Sora color scheme so theme polarity switches update cleanly without redundant redraws.
    val soraScheme = remember(colors) {
        buildAdeSoraColorScheme(colors)
    }

    val filesToggleDesc = stringResource(R.string.editor_files_toggle)
    val newFileDesc = stringResource(R.string.editor_new_file)
    val closeTabDesc = stringResource(R.string.editor_close_tab)

    Column(
        modifier = modifier
            .fillMaxSize()
            .imePadding(),
    ) {
        // Floating Liquid Glass Workspace Strip (Row 1: Tree Toggle + Tab Pills + New File; Row 2: Action Rail)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp)
                .padding(top = 6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            // Row 1: Translucent Tab Strip
            LiquidGlassSurface(
                modifier = Modifier.fillMaxWidth(),
                shape = AdeRadii.Card,
                thickness = GlassThickness.Regular,
                shadowElevation = 4.dp,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 6.dp, vertical = 5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    // File tree toggle (tinted emerald when open)
                    LiquidGlassSurface(
                        modifier = Modifier
                            .size(40.dp)
                            .semantics { contentDescription = filesToggleDesc },
                        shape = AdeRadii.InnerControl,
                        thickness = if (showFileTree) GlassThickness.Thick else GlassThickness.UltraThin,
                        tone = if (showFileTree) GlassTone.Accent else GlassTone.Neutral,
                        refractedSheen = showFileTree,
                        onClick = { showFileTree = !showFileTree },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.FolderOpen,
                            contentDescription = null,
                            tint = if (showFileTree) colors.accent else colors.textSecondary,
                            modifier = Modifier.size(18.dp),
                        )
                    }

                    // Horizontally scrollable frosted Open File Tab Pills
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (state.openFiles.isNotEmpty()) {
                            for (tab in state.openFiles) {
                                val selected = tab.relativePath == state.activeFilePath
                                val displayName = tab.relativePath.substringAfterLast('/')
                                val isTabDirty = tab.dirty || (selected && state.editorDirty)
                                LiquidGlassSurface(
                                    shape = AdeRadii.Chip,
                                    thickness = if (selected) GlassThickness.Thick else GlassThickness.UltraThin,
                                    tone = if (selected) GlassTone.Accent else GlassTone.Neutral,
                                    refractedSheen = selected,
                                    onClick = { onOpenFile(tab.relativePath) },
                                ) {
                                    Row(
                                        modifier = Modifier
                                            .defaultMinSize(minHeight = 36.dp)
                                            .padding(start = 10.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    ) {
                                        Box(
                                            modifier = Modifier
                                                .size(7.dp)
                                                .clip(CircleShape)
                                                .background(languageAccentColor(tab.relativePath, colors)),
                                        )
                                        Text(
                                            text = displayName,
                                            style = AdeCodeTextStyles.TabularMetric,
                                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                            color = if (selected) colors.textPrimary else colors.textSecondary,
                                            maxLines = 1,
                                            softWrap = false,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.widthIn(max = 160.dp),
                                        )
                                        if (isTabDirty) {
                                            StatusDot(
                                                color = colors.amber,
                                                size = 5.5.dp,
                                                glow = true,
                                            )
                                        }
                                        Box(
                                            modifier = Modifier
                                                .size(28.dp)
                                                .clip(CircleShape)
                                                .clickable(role = Role.Button) {
                                                    onCloseTab(tab.relativePath)
                                                },
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            Icon(
                                                imageVector = Icons.Rounded.Close,
                                                contentDescription = closeTabDesc,
                                                tint = if (selected) colors.textSecondary else colors.textMuted,
                                                modifier = Modifier.size(13.dp),
                                            )
                                        }
                                    }
                                }
                            }
                        } else if (state.activeFilePath != null) {
                            val activeName = state.activeFilePath.substringAfterLast('/')
                            LiquidGlassSurface(
                                shape = AdeRadii.Chip,
                                thickness = GlassThickness.Thick,
                                tone = GlassTone.Accent,
                                refractedSheen = true,
                            ) {
                                Row(
                                    modifier = Modifier
                                        .defaultMinSize(minHeight = 36.dp)
                                        .padding(horizontal = 10.dp, vertical = 4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(7.dp)
                                            .clip(CircleShape)
                                            .background(languageAccentColor(state.activeFilePath, colors)),
                                    )
                                    Text(
                                        text = activeName,
                                        style = AdeCodeTextStyles.TabularMetric,
                                        fontWeight = FontWeight.SemiBold,
                                        color = colors.textPrimary,
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.widthIn(max = 180.dp),
                                    )
                                    if (state.editorDirty) {
                                        StatusDot(color = colors.amber, size = 5.5.dp, glow = true)
                                    }
                                }
                            }
                        } else {
                            Text(
                                text = stringResource(R.string.editor_file_tree_title),
                                style = MaterialTheme.typography.titleSmall,
                                color = colors.textMuted,
                                modifier = Modifier.padding(horizontal = 6.dp),
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }

                    // Compact New File + button
                    LiquidGlassSurface(
                        modifier = Modifier
                            .size(40.dp)
                            .semantics { contentDescription = newFileDesc },
                        shape = AdeRadii.InnerControl,
                        thickness = GlassThickness.UltraThin,
                        refractedSheen = false,
                        onClick = { showNewFileDialog = true },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Add,
                            contentDescription = null,
                            tint = colors.accent,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }

            // Row 2: Compact single-line glass action rail (weight(1f) on scrollable right strip -> ZERO overlap on 360dp)
            LiquidGlassSurface(
                modifier = Modifier.fillMaxWidth(),
                shape = AdeRadii.Chip,
                thickness = GlassThickness.Thin,
                refractedSheen = false,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    // Left: Compact status dot + cursor position
                    if (state.activeFilePath != null) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            StatusDot(
                                color = if (state.editorDirty) colors.amber else colors.emerald,
                                size = 6.dp,
                                glow = state.editorDirty,
                            )
                            Text(
                                text = stringResource(R.string.editor_cursor_position, cursorLine, cursorCol),
                                style = AdeCodeTextStyles.TabularMetric,
                                color = colors.textSecondary,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }

                    // Right: Horizontally scrollable icon pills (Undo, Redo, Find, Wrap, Git, Save)
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .horizontalScroll(rememberScrollState()),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp, Alignment.End),
                    ) {
                        EditorActionIconPill(
                            icon = Icons.AutoMirrored.Rounded.Undo,
                            contentDescription = stringResource(R.string.editor_undo),
                            enabled = state.activeFilePath != null,
                            onClick = { editorRef?.undo() },
                        )
                        EditorActionIconPill(
                            icon = Icons.AutoMirrored.Rounded.Redo,
                            contentDescription = stringResource(R.string.editor_redo),
                            enabled = state.activeFilePath != null,
                            onClick = { editorRef?.redo() },
                        )
                        EditorActionIconPill(
                            icon = Icons.Rounded.Search,
                            contentDescription = stringResource(R.string.editor_find),
                            active = showFindBar,
                            enabled = state.activeFilePath != null,
                            onClick = {
                                showFindBar = !showFindBar
                                if (!showFindBar) editorRef?.searcher?.stopSearch()
                            },
                        )
                        EditorActionIconPill(
                            icon = Icons.AutoMirrored.Rounded.WrapText,
                            contentDescription = stringResource(R.string.editor_word_wrap),
                            active = wordWrap,
                            enabled = state.activeFilePath != null,
                            onClick = {
                                wordWrap = !wordWrap
                                editorRef?.isWordwrap = wordWrap
                            },
                        )
                        LiquidGlassButton(
                            onClick = { onOpenGitSheet(true) },
                            style = if (state.gitStatus.changes.isNotEmpty()) {
                                GlassButtonStyle.Tinted
                            } else {
                                GlassButtonStyle.Glass
                            },
                            shape = AdeRadii.Chip,
                            minHeight = 36.dp,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.AccountTree,
                                contentDescription = null,
                                modifier = Modifier.size(14.dp),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = "${stringResource(R.string.editor_git_button)} (${state.gitStatus.changes.size})",
                                style = AdeCodeTextStyles.TabularMetric,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                        LiquidGlassButton(
                            onClick = onSaveFile,
                            enabled = state.activeFilePath != null,
                            style = if (state.editorDirty) {
                                GlassButtonStyle.Primary
                            } else {
                                GlassButtonStyle.Glass
                            },
                            shape = AdeRadii.Chip,
                            minHeight = 36.dp,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Save,
                                contentDescription = null,
                                modifier = Modifier.size(14.dp),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = stringResource(R.string.editor_save_button),
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            }
        }

        // Collapsible Glass Find & Replace Bar
        AnimatedVisibility(
            visible = showFindBar && state.activeFilePath != null,
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
            LiquidGlassSurface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 10.dp)
                    .padding(top = 6.dp),
                shape = AdeRadii.Card,
                thickness = GlassThickness.Thick,
                shadowElevation = 6.dp,
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        LiquidGlassTextField(
                            value = findQuery,
                            onValueChange = { q ->
                                findQuery = q
                                val searcher = editorRef?.searcher
                                if (q.isNotEmpty()) {
                                    searcher?.search(q, EditorSearcher.SearchOptions(true, false))
                                } else {
                                    searcher?.stopSearch()
                                }
                            },
                            placeholder = stringResource(R.string.editor_find_placeholder),
                            leadingIcon = {
                                Icon(
                                    imageVector = Icons.Rounded.Search,
                                    contentDescription = null,
                                    modifier = Modifier.size(16.dp),
                                )
                            },
                            singleLine = true,
                            textStyle = AdeCodeTextStyles.InlineCode,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                            modifier = Modifier.weight(1f),
                        )
                        EditorActionIconPill(
                            icon = Icons.Rounded.KeyboardArrowUp,
                            contentDescription = stringResource(R.string.editor_find_prev),
                            onClick = { editorRef?.searcher?.gotoPrevious() },
                        )
                        EditorActionIconPill(
                            icon = Icons.Rounded.KeyboardArrowDown,
                            contentDescription = stringResource(R.string.editor_find_next),
                            onClick = { editorRef?.searcher?.gotoNext() },
                        )
                        EditorActionIconPill(
                            icon = Icons.Rounded.Close,
                            contentDescription = stringResource(R.string.nav_close),
                            onClick = {
                                showFindBar = false
                                editorRef?.searcher?.stopSearch()
                            },
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        LiquidGlassTextField(
                            value = replaceQuery,
                            onValueChange = { replaceQuery = it },
                            placeholder = stringResource(R.string.editor_replace_placeholder),
                            leadingIcon = {
                                Icon(
                                    imageVector = Icons.Rounded.FindReplace,
                                    contentDescription = null,
                                    modifier = Modifier.size(16.dp),
                                )
                            },
                            singleLine = true,
                            textStyle = AdeCodeTextStyles.InlineCode,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                            modifier = Modifier.weight(1f),
                        )
                        LiquidGlassButton(
                            onClick = {
                                if (findQuery.isNotEmpty()) {
                                    editorRef?.searcher?.replaceCurrentMatch(replaceQuery)
                                }
                            },
                            enabled = findQuery.isNotEmpty(),
                            style = GlassButtonStyle.Glass,
                            minHeight = 40.dp,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.FindReplace,
                                contentDescription = null,
                                modifier = Modifier.size(14.dp),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = stringResource(R.string.editor_replace_one),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                        LiquidGlassButton(
                            onClick = {
                                if (findQuery.isNotEmpty()) {
                                    editorRef?.searcher?.replaceAll(replaceQuery)
                                }
                            },
                            enabled = findQuery.isNotEmpty(),
                            style = GlassButtonStyle.Tinted,
                            minHeight = 40.dp,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.DoneAll,
                                contentDescription = null,
                                modifier = Modifier.size(14.dp),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = stringResource(R.string.editor_replace_all),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            }
        }

        // Main Workspace Area: Sleek Translucent File Tree + Framed Sora Editor Canvas
        BoxWithConstraints(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 6.dp),
        ) {
            val isWideEditor = maxWidth >= 600.dp
            if (!fileTreeInitialized) {
                fileTreeInitialized = true
                showFileTree = isWideEditor || state.activeFilePath == null
            }
            val editorFrameBg = if (colors.isDark) EditorDarkBg else EditorLightBg
            val editorBorderBrush = Brush.verticalGradient(
                0.0f to colors.glassSpecularTop.copy(alpha = if (colors.isDark) 0.24f else 0.85f),
                0.25f to colors.hairlineBorder,
                1.0f to colors.hairlineBorder,
            )

            if (isWideEditor) {
                // Tablet / Foldable side-by-side glass sidebar + framed editor
                Row(
                    modifier = Modifier.fillMaxSize(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    AnimatedVisibility(
                        visible = showFileTree,
                        enter = expandHorizontally(AdeMotion.defaultSpatial()) + fadeIn(AdeMotion.effects()),
                        exit = shrinkHorizontally(AdeMotion.defaultSpatial()) + fadeOut(AdeMotion.effects()),
                    ) {
                        FileTreePanel(
                            files = state.fileTree,
                            activePath = state.activeFilePath,
                            onSelectFile = { path -> onOpenFile(path) },
                            onNewFile = { showNewFileDialog = true },
                            onRefresh = onRefreshTree,
                            onImportSaf = onImportSafFolder,
                            onExportSaf = onExportSafFolder,
                            modifier = Modifier
                                .width(228.dp)
                                .fillMaxHeight(),
                        )
                    }

                    EditorCanvasPane(
                        activeFilePath = state.activeFilePath,
                        editorContent = state.editorContent,
                        wordWrap = wordWrap,
                        soraScheme = soraScheme,
                        appliedLangPath = appliedLangPath,
                        onAppliedLangPathChanged = { appliedLangPath = it },
                        onEditorRefChanged = { editorRef = it },
                        onContentChanged = onContentChanged,
                        onSelectionChanged = { line, col ->
                            cursorLine = line
                            cursorCol = col
                        },
                        onCreateNewFileClick = { showNewFileDialog = true },
                        editorFrameBg = editorFrameBg,
                        editorBorderBrush = editorBorderBrush,
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight(),
                    )
                }
            } else {
                // Phone: Framed editor full-width with sleek overlaid glass file tree drawer
                val overlayTreeWidth = minOf(maxWidth - 40.dp, 252.dp).coerceAtLeast(196.dp)
                Box(modifier = Modifier.fillMaxSize()) {
                    if (state.activeFilePath == null && showFileTree) {
                        FileTreePanel(
                            files = state.fileTree,
                            activePath = state.activeFilePath,
                            onSelectFile = { path ->
                                onOpenFile(path)
                                showFileTree = false
                            },
                            onNewFile = { showNewFileDialog = true },
                            onRefresh = onRefreshTree,
                            onImportSaf = onImportSafFolder,
                            onExportSaf = onExportSafFolder,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        EditorCanvasPane(
                            activeFilePath = state.activeFilePath,
                            editorContent = state.editorContent,
                            wordWrap = wordWrap,
                            soraScheme = soraScheme,
                            appliedLangPath = appliedLangPath,
                            onAppliedLangPathChanged = { appliedLangPath = it },
                            onEditorRefChanged = { editorRef = it },
                            onContentChanged = onContentChanged,
                            onSelectionChanged = { line, col ->
                                cursorLine = line
                                cursorCol = col
                            },
                            onCreateNewFileClick = { showNewFileDialog = true },
                            editorFrameBg = editorFrameBg,
                            editorBorderBrush = editorBorderBrush,
                            modifier = Modifier.fillMaxSize(),
                        )

                        androidx.compose.animation.AnimatedVisibility(
                            visible = showFileTree,
                            enter = fadeIn(AdeMotion.effects()),
                            exit = fadeOut(AdeMotion.effects()),
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .clip(AdeRadii.Card)
                                    .background(Color.Black.copy(alpha = if (colors.isDark) 0.42f else 0.18f))
                                    .clickable(
                                        interactionSource = remember { MutableInteractionSource() },
                                        indication = null,
                                        onClick = { showFileTree = false },
                                    ),
                            )
                        }

                        androidx.compose.animation.AnimatedVisibility(
                            visible = showFileTree,
                            enter = expandHorizontally(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
                            exit = shrinkHorizontally(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
                        ) {
                            FileTreePanel(
                                files = state.fileTree,
                                activePath = state.activeFilePath,
                                onSelectFile = { path ->
                                    onOpenFile(path)
                                    showFileTree = false
                                },
                                onNewFile = { showNewFileDialog = true },
                                onRefresh = onRefreshTree,
                                onImportSaf = onImportSafFolder,
                                onExportSaf = onExportSafFolder,
                                thickness = GlassThickness.UltraThick,
                                modifier = Modifier
                                    .width(overlayTreeWidth)
                                    .fillMaxHeight(),
                            )
                        }
                    }
                }
            }
        }

        // Floating Liquid Glass Programming Symbol Dock
        LiquidGlassSurface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp)
                .padding(bottom = 6.dp),
            shape = AdeRadii.FloatingDock,
            thickness = GlassThickness.Thick,
            shadowElevation = 6.dp,
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 8.dp, vertical = 5.dp),
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                for (sym in PROGRAMMING_SYMBOLS) {
                    LiquidGlassSurface(
                        modifier = Modifier.defaultMinSize(minWidth = 44.dp, minHeight = 42.dp),
                        shape = AdeRadii.InnerControl,
                        thickness = GlassThickness.Thin,
                        refractedSheen = true,
                        onClick = {
                            val ed = editorRef ?: return@LiquidGlassSurface
                            if (sym.insert != null) {
                                ed.commitText(sym.insert)
                            } else {
                                when (sym.action) {
                                    "LEFT" -> ed.moveSelection(SelectionMovement.LEFT)
                                    "RIGHT" -> ed.moveSelection(SelectionMovement.RIGHT)
                                    "UP" -> ed.moveSelection(SelectionMovement.UP)
                                    "DOWN" -> ed.moveSelection(SelectionMovement.DOWN)
                                }
                            }
                        },
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = sym.label,
                            style = AdeCodeTextStyles.InlineCode,
                            fontWeight = FontWeight.Medium,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp),
                        )
                    }
                }
            }
        }
    }

    if (state.gitSheetOpen) {
        GitStatusSheet(
            gitStatus = state.gitStatus,
            activeDiff = state.activeGitDiff,
            onLoadDiff = onLoadGitDiff,
            onCommit = onCommitGit,
            onDismiss = { onOpenGitSheet(false) },
        )
    }

    if (showNewFileDialog) {
        var newPath by rememberSaveable { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { showNewFileDialog = false },
            shape = AdeRadii.Dialog,
            containerColor = colors.canvasElevated,
            titleContentColor = colors.textPrimary,
            textContentColor = colors.textSecondary,
            title = {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.Add,
                        tileColor = colors.tileEmerald,
                        size = 30.dp,
                        iconSize = 17.dp,
                    )
                    Text(
                        text = stringResource(R.string.editor_new_file),
                        style = MaterialTheme.typography.titleLarge,
                        color = colors.textPrimary,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                }
            },
            text = {
                LiquidGlassTextField(
                    value = newPath,
                    onValueChange = { newPath = it },
                    placeholder = stringResource(R.string.editor_new_file_placeholder),
                    leadingIcon = {
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.NoteAdd,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                    },
                    singleLine = true,
                    textStyle = AdeCodeTextStyles.InlineCode,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                LiquidGlassButton(
                    onClick = {
                        val cleaned = newPath.trim()
                        if (cleaned.isNotEmpty()) {
                            onCreateNewFile(cleaned)
                        }
                        showNewFileDialog = false
                    },
                    enabled = newPath.isNotBlank(),
                    style = GlassButtonStyle.Primary,
                    minHeight = 44.dp,
                ) {
                    Icon(
                        imageVector = Icons.AutoMirrored.Rounded.NoteAdd,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(5.dp))
                    Text(
                        text = stringResource(R.string.action_create),
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            },
            dismissButton = {
                LiquidGlassButton(
                    onClick = { showNewFileDialog = false },
                    style = GlassButtonStyle.Glass,
                    minHeight = 44.dp,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(5.dp))
                    Text(
                        text = stringResource(R.string.action_cancel),
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            },
        )
    }
}

@Composable
private fun EditorCanvasPane(
    activeFilePath: String?,
    editorContent: String,
    wordWrap: Boolean,
    soraScheme: EditorColorScheme,
    appliedLangPath: String?,
    onAppliedLangPathChanged: (String) -> Unit,
    onEditorRefChanged: (CodeEditor) -> Unit,
    onContentChanged: (String) -> Unit,
    onSelectionChanged: (Int, Int) -> Unit,
    onCreateNewFileClick: () -> Unit,
    editorFrameBg: Color,
    editorBorderBrush: Brush,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    if (activeFilePath == null) {
        Box(
            modifier = modifier
                .clip(AdeRadii.Card)
                .background(colors.canvasElevated.copy(alpha = if (colors.isDark) 0.55f else 0.72f))
                .border(1.dp, editorBorderBrush, AdeRadii.Card)
                .padding(24.dp),
            contentAlignment = Alignment.Center,
        ) {
            DoubleBezelCard(
                modifier = Modifier.widthIn(max = 380.dp),
                innerColor = colors.surface,
                shadowElevation = 8.dp,
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(22.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.Code,
                        tileColor = colors.tileEmerald,
                        size = 44.dp,
                        iconSize = 22.dp,
                    )
                    Text(
                        text = stringResource(R.string.editor_empty_title),
                        style = MaterialTheme.typography.titleMedium,
                        color = colors.textPrimary,
                        textAlign = TextAlign.Center,
                    )
                    Text(
                        text = stringResource(R.string.editor_empty_subtitle),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                        textAlign = TextAlign.Center,
                    )
                    Spacer(modifier = Modifier.height(2.dp))
                    LiquidGlassButton(
                        onClick = onCreateNewFileClick,
                        style = GlassButtonStyle.Tinted,
                        minHeight = 38.dp,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Add,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text(
                            text = stringResource(R.string.editor_new_file),
                            style = MaterialTheme.typography.labelLarge,
                        )
                    }
                }
            }
        }
    } else {
        val frameShadow = if (colors.isDark) 0.dp else 3.dp
        Box(
            modifier = modifier
                .then(
                    if (frameShadow > 0.dp) {
                        Modifier.shadow(
                            elevation = frameShadow,
                            shape = AdeRadii.Card,
                            ambientColor = colors.glassShadowSpot,
                            spotColor = colors.glassShadowSpot,
                        )
                    } else {
                        Modifier
                    },
                )
                .clip(AdeRadii.Card)
                .background(editorFrameBg, AdeRadii.Card)
                .border(1.dp, editorBorderBrush, AdeRadii.Card),
        ) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    CodeEditor(ctx).apply {
                        typefaceText = Typeface.MONOSPACE
                        typefaceLineNumber = Typeface.MONOSPACE
                        setTextSize(13.5f)
                        isHardwareAcceleratedDrawAllowed = false
                        isLineNumberEnabled = true
                        isWordwrap = wordWrap
                        applySoraThemeColors(this, soraScheme)
                        setEditorLanguage(AdeSyntaxLanguage(activeFilePath))
                        onAppliedLangPathChanged(activeFilePath)
                        setText(editorContent)
                        subscribeEvent(ContentChangeEvent::class.java) { _, _ ->
                            onContentChanged(text.toString())
                        }
                        subscribeEvent(SelectionChangeEvent::class.java) { ev, _ ->
                            onSelectionChanged(ev.left.line + 1, ev.left.column + 1)
                        }
                        onEditorRefChanged(this)
                    }
                },
                update = { editor ->
                    onEditorRefChanged(editor)
                    applySoraThemeColors(editor, soraScheme)
                    if (editor.isWordwrap != wordWrap) {
                        editor.isWordwrap = wordWrap
                    }
                    if (appliedLangPath != activeFilePath) {
                        editor.setEditorLanguage(AdeSyntaxLanguage(activeFilePath))
                        onAppliedLangPathChanged(activeFilePath)
                    }
                    if (editor.text.toString() != editorContent) {
                        editor.setText(editorContent)
                    }
                },
            )
        }
    }
}

@Composable
private fun EditorActionIconPill(
    icon: ImageVector,
    contentDescription: String,
    active: Boolean = false,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    val tint = when {
        !enabled -> colors.textMuted.copy(alpha = 0.4f)
        active -> colors.accent
        else -> colors.textSecondary
    }
    LiquidGlassSurface(
        modifier = Modifier
            .defaultMinSize(minWidth = 38.dp, minHeight = 36.dp)
            .semantics { this.contentDescription = contentDescription },
        shape = AdeRadii.Chip,
        thickness = if (active) GlassThickness.Regular else GlassThickness.UltraThin,
        tone = if (active) GlassTone.Accent else GlassTone.Neutral,
        refractedSheen = active,
        onClick = onClick,
        enabled = enabled,
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(16.dp),
        )
    }
}

private fun languageAccentColor(pathOrName: String, colors: AdeSemanticColors): Color {
    val ext = pathOrName.substringAfterLast('/', pathOrName)
        .substringAfterLast('.', "")
        .lowercase()
    return when (ext) {
        "ts", "tsx" -> colors.tileBlue
        "js", "jsx", "mjs", "cjs" -> colors.tileAmber
        "kt", "kts" -> colors.tileIndigo
        "rs" -> RustAccentColor
        "py" -> colors.tileAmber
        "json", "jsonc" -> colors.tileEmerald
        "xml", "html", "htm", "svg" -> colors.tileCoral
        "css", "scss", "go" -> colors.tileTeal
        "md", "yaml", "yml", "toml" -> colors.tileSlate
        else -> colors.textMuted
    }
}

private fun applySoraThemeColors(
    editor: CodeEditor,
    scheme: EditorColorScheme,
) {
    if (editor.colorScheme !== scheme) {
        editor.colorScheme = scheme
    }
}

private fun buildAdeSoraColorScheme(
    colors: AdeSemanticColors,
): EditorColorScheme {
    val isDark = colors.isDark
    return EditorColorScheme().apply {
        if (isDark) {
            // Studio Dark Obsidian (#0B0E14) + emerald cursor/selection + high-contrast syntax palette
            setColor(EditorColorScheme.WHOLE_BACKGROUND, 0xFF0B0E14.toInt())
            setColor(EditorColorScheme.LINE_NUMBER_BACKGROUND, 0xFF0E121A.toInt())
            setColor(EditorColorScheme.LINE_DIVIDER, 0xFF1F2736.toInt())
            setColor(EditorColorScheme.LINE_NUMBER, 0xFF5C677A.toInt())
            setColor(EditorColorScheme.LINE_NUMBER_CURRENT, 0xFF00D492.toInt())
            setColor(EditorColorScheme.CURRENT_LINE, 0xFF161B26.toInt())
            setColor(EditorColorScheme.TEXT_NORMAL, 0xFFEDF2F7.toInt())
            setColor(EditorColorScheme.SELECTION_INSERT, 0xFF00D492.toInt())
            setColor(EditorColorScheme.SELECTION_HANDLE, 0xFF00D492.toInt())
            setColor(EditorColorScheme.SELECTED_TEXT_BACKGROUND, 0x3A00D492)
            setColor(EditorColorScheme.BLOCK_LINE, 0xFF1F2736.toInt())
            setColor(EditorColorScheme.BLOCK_LINE_CURRENT, 0xFF00D492.toInt())
            setColor(EditorColorScheme.HIGHLIGHTED_DELIMITERS_BACKGROUND, 0x2E00D492)
            setColor(EditorColorScheme.HIGHLIGHTED_DELIMITERS_FOREGROUND, 0xFF34D399.toInt())
            setColor(EditorColorScheme.SCROLL_BAR_THUMB, 0x44838E9F)
            setColor(EditorColorScheme.SCROLL_BAR_THUMB_PRESSED, 0x8800D492.toInt())
            setColor(EditorColorScheme.SCROLL_BAR_TRACK, 0x00000000)
            setColor(EditorColorScheme.KEYWORD, 0xFFD29BFF.toInt())
            setColor(EditorColorScheme.IDENTIFIER_VAR, 0xFFF5C77E.toInt())
            setColor(EditorColorScheme.FUNCTION_NAME, 0xFF6CC4FF.toInt())
            setColor(EditorColorScheme.LITERAL, 0xFF7EE787.toInt())
            setColor(EditorColorScheme.HTML_TAG, 0xFFFFA657.toInt())
            setColor(EditorColorScheme.COMMENT, 0xFF6E7B91.toInt())
            setColor(EditorColorScheme.ANNOTATION, 0xFFFF7B72.toInt())
            setColor(EditorColorScheme.OPERATOR, 0xFF56D4DD.toInt())
            setColor(EditorColorScheme.ATTRIBUTE_NAME, 0xFF79C0FF.toInt())
            setColor(EditorColorScheme.MATCHED_TEXT_BACKGROUND, 0x55F5B73B)
        } else {
            // Studio Light Alabaster (#FFFFFF) + forest emerald selection + crisp Linear/GitHub Light syntax
            setColor(EditorColorScheme.WHOLE_BACKGROUND, 0xFFFFFFFF.toInt())
            setColor(EditorColorScheme.LINE_NUMBER_BACKGROUND, 0xFFF8FAFC.toInt())
            setColor(EditorColorScheme.LINE_DIVIDER, 0xFFE2E8F0.toInt())
            setColor(EditorColorScheme.LINE_NUMBER, 0xFF94A3B8.toInt())
            setColor(EditorColorScheme.LINE_NUMBER_CURRENT, 0xFF047857.toInt())
            setColor(EditorColorScheme.CURRENT_LINE, 0xFFF1F5F9.toInt())
            setColor(EditorColorScheme.TEXT_NORMAL, 0xFF0F172A.toInt())
            setColor(EditorColorScheme.SELECTION_INSERT, 0xFF047857.toInt())
            setColor(EditorColorScheme.SELECTION_HANDLE, 0xFF047857.toInt())
            setColor(EditorColorScheme.SELECTED_TEXT_BACKGROUND, 0x2E047857)
            setColor(EditorColorScheme.BLOCK_LINE, 0xFFE2E8F0.toInt())
            setColor(EditorColorScheme.BLOCK_LINE_CURRENT, 0xFF047857.toInt())
            setColor(EditorColorScheme.HIGHLIGHTED_DELIMITERS_BACKGROUND, 0x24047857)
            setColor(EditorColorScheme.HIGHLIGHTED_DELIMITERS_FOREGROUND, 0xFF065F46.toInt())
            setColor(EditorColorScheme.SCROLL_BAR_THUMB, 0x44475569)
            setColor(EditorColorScheme.SCROLL_BAR_THUMB_PRESSED, 0x88047857.toInt())
            setColor(EditorColorScheme.SCROLL_BAR_TRACK, 0x00000000)
            setColor(EditorColorScheme.KEYWORD, 0xFF7C3AED.toInt())
            setColor(EditorColorScheme.IDENTIFIER_VAR, 0xFFB45309.toInt())
            setColor(EditorColorScheme.FUNCTION_NAME, 0xFF1D4ED8.toInt())
            setColor(EditorColorScheme.LITERAL, 0xFF047857.toInt())
            setColor(EditorColorScheme.HTML_TAG, 0xFFC2410C.toInt())
            setColor(EditorColorScheme.COMMENT, 0xFF64748B.toInt())
            setColor(EditorColorScheme.ANNOTATION, 0xFFBE123C.toInt())
            setColor(EditorColorScheme.OPERATOR, 0xFF0E7490.toInt())
            setColor(EditorColorScheme.ATTRIBUTE_NAME, 0xFF0369A1.toInt())
            setColor(EditorColorScheme.MATCHED_TEXT_BACKGROUND, 0x4DF59E0B)
        }
    }
}

@Composable
private fun FileTreePanel(
    files: List<FileNodeItem>,
    activePath: String?,
    onSelectFile: (String) -> Unit,
    onNewFile: () -> Unit,
    onRefresh: () -> Unit,
    onImportSaf: () -> Unit,
    onExportSaf: () -> Unit,
    thickness: GlassThickness = GlassThickness.Thick,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    LiquidGlassSurface(
        modifier = modifier,
        shape = AdeRadii.Card,
        thickness = thickness,
        shadowElevation = 8.dp,
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 12.dp, end = 6.dp, top = 8.dp, bottom = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.editor_file_tree_title),
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textSecondary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    EditorActionIconPill(
                        icon = Icons.Rounded.Add,
                        contentDescription = stringResource(R.string.editor_new_file),
                        active = true,
                        onClick = onNewFile,
                    )
                    EditorActionIconPill(
                        icon = Icons.Rounded.Refresh,
                        contentDescription = stringResource(R.string.editor_refresh_tree),
                        onClick = onRefresh,
                    )
                }
            }
            GlassHairlineDivider()

            LazyColumn(
                modifier = Modifier.weight(1f),
                contentPadding = PaddingValues(horizontal = 6.dp, vertical = 6.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                items(files, key = { it.relativePath }) { node ->
                    val depth = node.relativePath.count { it == '/' }
                    val selected = node.relativePath == activePath
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .defaultMinSize(minHeight = 38.dp)
                            .clip(AdeRadii.InnerControl)
                            .background(
                                if (selected) colors.accentSubtle else Color.Transparent,
                                AdeRadii.InnerControl,
                            )
                            .then(
                                if (selected) {
                                    Modifier.border(
                                        width = 0.75.dp,
                                        color = colors.accent.copy(alpha = 0.35f),
                                        shape = AdeRadii.InnerControl,
                                    )
                                } else {
                                    Modifier
                                },
                            )
                            .clickable(enabled = !node.isDir) { onSelectFile(node.relativePath) }
                            .padding(start = (10 + depth * 12).dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (node.isDir) {
                            Icon(
                                imageVector = Icons.Rounded.Folder,
                                contentDescription = null,
                                tint = colors.amber,
                                modifier = Modifier.size(15.dp),
                            )
                        } else {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(languageAccentColor(node.name, colors)),
                            )
                        }
                        Text(
                            text = node.name,
                            style = MaterialTheme.typography.bodySmall,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (selected) colors.textPrimary else colors.textSecondary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        if (node.gitStatus.isNotBlank()) {
                            val badgeColor = when (node.gitStatus) {
                                "M" -> colors.amber
                                "A", "??" -> colors.emerald
                                "D" -> colors.coral
                                else -> colors.textMuted
                            }
                            Text(
                                text = node.gitStatus,
                                style = AdeCodeTextStyles.TabularMetric,
                                fontWeight = FontWeight.SemiBold,
                                color = badgeColor,
                            )
                        }
                    }
                }
            }

            GlassHairlineDivider()
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(8.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                LiquidGlassButton(
                    onClick = onImportSaf,
                    style = GlassButtonStyle.Glass,
                    shape = AdeRadii.InnerControl,
                    minHeight = 44.dp,
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 6.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.FileDownload,
                        contentDescription = null,
                        modifier = Modifier.size(14.dp),
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = stringResource(R.string.drawer_import_saf),
                        style = MaterialTheme.typography.labelSmall,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                LiquidGlassButton(
                    onClick = onExportSaf,
                    style = GlassButtonStyle.Glass,
                    shape = AdeRadii.InnerControl,
                    minHeight = 44.dp,
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 6.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.FileUpload,
                        contentDescription = null,
                        modifier = Modifier.size(14.dp),
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = stringResource(R.string.drawer_export_saf),
                        style = MaterialTheme.typography.labelSmall,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun GitStatusSheet(
    gitStatus: GitStatusData,
    activeDiff: String,
    onLoadDiff: (String) -> Unit,
    onCommit: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val colors = AdeTheme.colors
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var commitMessage by rememberSaveable { mutableStateOf("") }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = AdeRadii.Sheet,
        containerColor = colors.canvasElevated,
        contentColor = colors.textPrimary,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .imePadding()
                .padding(horizontal = 16.dp)
                .padding(bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.AccountTree,
                        tileColor = colors.tileEmerald,
                        size = 32.dp,
                        iconSize = 17.dp,
                    )
                    Text(
                        text = stringResource(R.string.git_sheet_title),
                        style = MaterialTheme.typography.titleLarge,
                        color = colors.textPrimary,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                }
                CapabilityBadge(
                    label = stringResource(R.string.git_branch_label, gitStatus.branch.ifBlank { "main" }),
                    containerColor = colors.accentSubtle,
                    contentColor = colors.accent,
                    borderColor = colors.accent.copy(alpha = 0.30f),
                    icon = Icons.Rounded.AccountTree,
                )
            }

            if (!gitStatus.isGitRepo) {
                HairlineCard(modifier = Modifier.fillMaxWidth()) {
                    Text(
                        text = stringResource(R.string.git_not_repo),
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.textSecondary,
                        modifier = Modifier.padding(14.dp),
                    )
                }
            } else if (gitStatus.changes.isEmpty()) {
                LiquidGlassSurface(
                    modifier = Modifier.fillMaxWidth(),
                    shape = AdeRadii.Card,
                    thickness = GlassThickness.Thin,
                    tone = GlassTone.Accent,
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        StatusDot(color = colors.emerald, size = 7.dp)
                        Text(
                            text = stringResource(R.string.git_clean_tree),
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.okText,
                        )
                    }
                }
            } else {
                HairlineCard(modifier = Modifier.fillMaxWidth()) {
                    LazyColumn(
                        modifier = Modifier.heightIn(max = 180.dp),
                        contentPadding = PaddingValues(6.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        items(gitStatus.changes, key = { it.relativePath }) { change ->
                            val statusCode = "${change.indexStatus}${change.worktreeStatus}".trim().ifBlank { "M" }
                            val statusColor = when {
                                "D" in statusCode -> colors.dangerText
                                "A" in statusCode || "?" in statusCode -> colors.okText
                                else -> colors.warnText
                            }
                            val statusBg = when {
                                "D" in statusCode -> colors.coralContainer
                                "A" in statusCode || "?" in statusCode -> colors.emeraldContainer
                                else -> colors.amberContainer
                            }
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(AdeRadii.InnerControl)
                                    .background(colors.elevated)
                                    .clickable { onLoadDiff(change.relativePath) }
                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = change.relativePath,
                                    style = AdeCodeTextStyles.InlineCode,
                                    color = colors.textPrimary,
                                    modifier = Modifier.weight(1f),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Spacer(modifier = Modifier.width(8.dp))
                                CapabilityBadge(
                                    label = statusCode,
                                    containerColor = statusBg,
                                    contentColor = statusColor,
                                    borderColor = statusColor.copy(alpha = 0.28f),
                                    style = AdeCodeTextStyles.TabularMetric,
                                )
                            }
                        }
                    }
                }
            }

            if (activeDiff.isNotBlank()) {
                Text(
                    text = stringResource(R.string.git_diff_title),
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textSecondary,
                )
                DoubleBezelCard(
                    modifier = Modifier.fillMaxWidth(),
                    innerColor = colors.codeBackground,
                    shadowElevation = 4.dp,
                ) {
                    val diffLines = remember(activeDiff) {
                        activeDiff.take(4000).lines()
                    }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 176.dp)
                            .verticalScroll(rememberScrollState())
                            .horizontalScroll(rememberScrollState())
                            .padding(vertical = 8.dp),
                    ) {
                        for (line in diffLines) {
                            val (lineBg, lineFg) = when {
                                line.startsWith("+") && !line.startsWith("+++") ->
                                    colors.diffAddedBg to colors.okText
                                line.startsWith("-") && !line.startsWith("---") ->
                                    colors.diffRemovedBg to colors.dangerText
                                line.startsWith("@@") ->
                                    colors.accentBlueContainer.copy(alpha = 0.55f) to colors.accentBlue
                                else ->
                                    Color.Transparent to colors.textSecondary
                            }
                            Text(
                                text = line.ifEmpty { " " },
                                style = AdeCodeTextStyles.CodeBlock,
                                color = lineFg,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(lineBg)
                                    .padding(horizontal = 10.dp, vertical = 1.dp),
                            )
                        }
                    }
                }
            }

            if (gitStatus.isGitRepo) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    LiquidGlassTextField(
                        value = commitMessage,
                        onValueChange = { commitMessage = it },
                        placeholder = stringResource(R.string.git_commit_placeholder),
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.EditNote,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    LiquidGlassButton(
                        onClick = {
                            onCommit(commitMessage)
                            commitMessage = ""
                        },
                        enabled = commitMessage.isNotBlank(),
                        style = GlassButtonStyle.Primary,
                        minHeight = 44.dp,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Check,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(5.dp))
                        Text(
                            text = stringResource(R.string.git_commit_action),
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
            Spacer(modifier = Modifier.height(4.dp))
        }
    }
}
