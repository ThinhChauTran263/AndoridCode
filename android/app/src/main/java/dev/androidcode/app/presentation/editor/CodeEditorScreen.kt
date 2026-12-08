package dev.androidcode.app.presentation.editor

import android.graphics.Typeface
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Save
import androidx.compose.material.icons.rounded.UploadFile
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitStatusData
import dev.androidcode.app.presentation.AdeUiState
import io.github.rosemoe.sora.event.ContentChangeEvent
import io.github.rosemoe.sora.event.SelectionChangeEvent
import io.github.rosemoe.sora.widget.CodeEditor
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
    modifier: Modifier = Modifier,
) {
    var showFileTree by rememberSaveable { mutableStateOf(true) }
    var cursorLine by remember { mutableIntStateOf(1) }
    var cursorCol by remember { mutableIntStateOf(1) }
    var editorRef by remember { mutableStateOf<CodeEditor?>(null) }

    val canvasArgb = AdeTheme.colors.canvas.toArgb()
    val surfaceArgb = AdeTheme.colors.surface.toArgb()
    val elevatedArgb = AdeTheme.colors.elevated.toArgb()
    val borderArgb = AdeTheme.colors.hairlineBorder.toArgb()
    val textArgb = MaterialTheme.colorScheme.onSurface.toArgb()
    val mutedArgb = AdeTheme.colors.textMuted.toArgb()
    val accentArgb = AdeTheme.colors.accentBlue.toArgb()

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(AdeTheme.colors.canvas)
            .imePadding(),
    ) {
        // Editor Header Bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(AdeTheme.colors.surface)
                .padding(horizontal = 6.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.weight(1f),
            ) {
                TactileIconButton(
                    icon = Icons.Rounded.FolderOpen,
                    contentDescription = stringResource(R.string.editor_files_toggle),
                    tint = if (showFileTree) AdeTheme.colors.accentBlue else AdeTheme.colors.textMuted,
                    onClick = { showFileTree = !showFileTree },
                )
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = state.activeFilePath ?: stringResource(R.string.editor_file_tree_title),
                        style = AdeCodeTextStyles.InlineCode,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (state.activeFilePath != null) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(
                                text = stringResource(R.string.editor_cursor_position, cursorLine, cursorCol),
                                style = AdeCodeTextStyles.TabularMetric,
                                color = AdeTheme.colors.textMuted,
                            )
                            Text(
                                text = if (state.editorDirty) {
                                    stringResource(R.string.editor_unsaved_status)
                                } else {
                                    stringResource(R.string.editor_saved_status)
                                },
                                style = MaterialTheme.typography.labelSmall,
                                color = if (state.editorDirty) AdeTheme.colors.amber else AdeTheme.colors.emerald,
                            )
                        }
                    }
                }
            }

            Row(verticalAlignment = Alignment.CenterVertically) {
                TactileIconButton(
                    icon = Icons.Rounded.UploadFile,
                    contentDescription = stringResource(R.string.drawer_import_saf),
                    tint = AdeTheme.colors.textMuted,
                    onClick = onImportSafFolder,
                )
                OutlinedButton(
                    onClick = { onOpenGitSheet(true) },
                    shape = AdeRadii.InnerControl,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                ) {
                    Text(
                        text = "${stringResource(R.string.editor_git_button)} (${state.gitStatus.changes.size})",
                        style = AdeCodeTextStyles.TabularMetric,
                    )
                }
                TactileIconButton(
                    icon = Icons.Rounded.Save,
                    contentDescription = stringResource(R.string.editor_save_button),
                    tint = if (state.editorDirty) AdeTheme.colors.accentBlue else AdeTheme.colors.textMuted,
                    enabled = state.activeFilePath != null,
                    onClick = onSaveFile,
                )
            }
        }
        HorizontalDivider(color = AdeTheme.colors.hairlineBorder)

        // Main Split: Collapsible File Tree + Sora Editor
        Row(modifier = Modifier.weight(1f).fillMaxWidth()) {
            AnimatedVisibility(visible = showFileTree) {
                FileTreePanel(
                    files = state.fileTree,
                    activePath = state.activeFilePath,
                    onSelectFile = { path -> onOpenFile(path) },
                    onRefresh = onRefreshTree,
                    onImportSaf = onImportSafFolder,
                    onExportSaf = onExportSafFolder,
                    modifier = Modifier
                        .width(210.dp)
                        .fillMaxHeight()
                        .background(AdeTheme.colors.surface),
                )
            }

            if (showFileTree) {
                Box(
                    modifier = Modifier
                        .width(1.dp)
                        .fillMaxHeight()
                        .background(AdeTheme.colors.hairlineBorder),
                )
            }

            if (state.activeFilePath == null) {
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .padding(20.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    HairlineCard(containerColor = AdeTheme.colors.surface) {
                        Column(
                            modifier = Modifier.padding(20.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Code,
                                contentDescription = null,
                                tint = AdeTheme.colors.accentBlue,
                                modifier = Modifier.size(28.dp),
                            )
                            Text(
                                text = stringResource(R.string.editor_empty_title),
                                style = MaterialTheme.typography.titleMedium,
                            )
                            Text(
                                text = stringResource(R.string.editor_empty_subtitle),
                                style = MaterialTheme.typography.bodySmall,
                                color = AdeTheme.colors.textMuted,
                            )
                        }
                    }
                }
            } else {
                AndroidView(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight(),
                    factory = { ctx ->
                        CodeEditor(ctx).apply {
                            typefaceText = Typeface.MONOSPACE
                            typefaceLineNumber = Typeface.MONOSPACE
                            setTextSize(13.5f)
                            isLineNumberEnabled = true
                            isWordwrap = false
                            colorScheme = buildAdeSoraColorScheme(
                                canvasArgb,
                                surfaceArgb,
                                elevatedArgb,
                                borderArgb,
                                textArgb,
                                mutedArgb,
                                accentArgb,
                            )
                            setText(state.editorContent)
                            subscribeEvent(ContentChangeEvent::class.java) { _, _ ->
                                onContentChanged(text.toString())
                            }
                            subscribeEvent(SelectionChangeEvent::class.java) { ev, _ ->
                                cursorLine = ev.left.line + 1
                                cursorCol = ev.left.column + 1
                            }
                            editorRef = this
                        }
                    },
                    update = { editor ->
                        editorRef = editor
                        editor.colorScheme = buildAdeSoraColorScheme(
                            canvasArgb,
                            surfaceArgb,
                            elevatedArgb,
                            borderArgb,
                            textArgb,
                            mutedArgb,
                            accentArgb,
                        )
                        if (editor.text.toString() != state.editorContent) {
                            editor.setText(state.editorContent)
                        }
                    },
                )
            }
        }

        // Fixed IME-aware Programming Symbol Toolbar
        HorizontalDivider(color = AdeTheme.colors.hairlineBorder)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(AdeTheme.colors.surface)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 6.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            for (sym in PROGRAMMING_SYMBOLS) {
                Box(
                    modifier = Modifier
                        .defaultMinSize(minWidth = 40.dp, minHeight = 40.dp)
                        .clip(AdeRadii.InnerControl)
                        .background(AdeTheme.colors.elevated)
                        .border(1.dp, AdeTheme.colors.hairlineBorder, AdeRadii.InnerControl)
                        .clickable {
                            val ed = editorRef ?: return@clickable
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
                        }
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = sym.label,
                        style = AdeCodeTextStyles.InlineCode,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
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
}

private fun buildAdeSoraColorScheme(
    canvasArgb: Int,
    surfaceArgb: Int,
    elevatedArgb: Int,
    borderArgb: Int,
    textArgb: Int,
    mutedArgb: Int,
    accentArgb: Int,
): EditorColorScheme = EditorColorScheme().apply {
    setColor(EditorColorScheme.WHOLE_BACKGROUND, canvasArgb)
    setColor(EditorColorScheme.LINE_NUMBER_BACKGROUND, surfaceArgb)
    setColor(EditorColorScheme.LINE_DIVIDER, borderArgb)
    setColor(EditorColorScheme.LINE_NUMBER, mutedArgb)
    setColor(EditorColorScheme.LINE_NUMBER_CURRENT, accentArgb)
    setColor(EditorColorScheme.CURRENT_LINE, elevatedArgb)
    setColor(EditorColorScheme.TEXT_NORMAL, textArgb)
    setColor(EditorColorScheme.SELECTION_INSERT, accentArgb)
    setColor(EditorColorScheme.SELECTION_HANDLE, accentArgb)
}

@Composable
private fun FileTreePanel(
    files: List<FileNodeItem>,
    activePath: String?,
    onSelectFile: (String) -> Unit,
    onRefresh: () -> Unit,
    onImportSaf: () -> Unit,
    onExportSaf: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier = modifier) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.editor_file_tree_title),
                style = MaterialTheme.typography.labelLarge,
                color = AdeTheme.colors.textMuted,
            )
            TactileIconButton(
                icon = Icons.Rounded.Refresh,
                contentDescription = stringResource(R.string.editor_refresh_tree),
                tint = AdeTheme.colors.textMuted,
                onClick = onRefresh,
            )
        }
        HorizontalDivider(color = AdeTheme.colors.subtleBorder)

        LazyColumn(
            modifier = Modifier.weight(1f),
            contentPadding = PaddingValues(6.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            items(files, key = { it.relativePath }) { node ->
                val depth = node.relativePath.count { it == '/' }
                val selected = node.relativePath == activePath
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .defaultMinSize(minHeight = 40.dp)
                        .clip(AdeRadii.InnerControl)
                        .background(if (selected) AdeTheme.colors.accentBlueContainer.copy(alpha = 0.5f) else AdeTheme.colors.surface)
                        .clickable(enabled = !node.isDir) { onSelectFile(node.relativePath) }
                        .padding(start = (8 + depth * 12).dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = if (node.isDir) Icons.Rounded.Folder else Icons.Rounded.Description,
                        contentDescription = null,
                        tint = if (node.isDir) AdeTheme.colors.amber else AdeTheme.colors.textMuted,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = node.name,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    if (node.gitStatus.isNotBlank()) {
                        val badgeColor = when (node.gitStatus) {
                            "M" -> AdeTheme.colors.amber
                            "A", "??" -> AdeTheme.colors.emerald
                            "D" -> AdeTheme.colors.coral
                            else -> AdeTheme.colors.textMuted
                        }
                        Text(
                            text = node.gitStatus,
                            style = AdeCodeTextStyles.TabularMetric,
                            color = badgeColor,
                        )
                    }
                }
            }
        }

        HorizontalDivider(color = AdeTheme.colors.subtleBorder)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(8.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            OutlinedButton(
                onClick = onImportSaf,
                shape = AdeRadii.InnerControl,
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                modifier = Modifier.weight(1f),
            ) {
                Text(
                    text = stringResource(R.string.drawer_import_saf),
                    style = MaterialTheme.typography.labelSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            OutlinedButton(
                onClick = onExportSaf,
                shape = AdeRadii.InnerControl,
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                modifier = Modifier.weight(1f),
            ) {
                Text(
                    text = stringResource(R.string.drawer_export_saf),
                    style = MaterialTheme.typography.labelSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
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
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var commitMessage by rememberSaveable { mutableStateOf("") }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = AdeRadii.Sheet,
        containerColor = AdeTheme.colors.surface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.git_sheet_title),
                    style = MaterialTheme.typography.titleLarge,
                )
                CapabilityBadge(
                    label = stringResource(R.string.git_branch_label, gitStatus.branch.ifBlank { "main" }),
                    containerColor = AdeTheme.colors.accentBlueContainer,
                    contentColor = AdeTheme.colors.accentBlue,
                )
            }

            if (!gitStatus.isGitRepo) {
                Text(
                    text = stringResource(R.string.git_not_repo),
                    style = MaterialTheme.typography.bodyMedium,
                    color = AdeTheme.colors.textMuted,
                )
            } else if (gitStatus.changes.isEmpty()) {
                Text(
                    text = stringResource(R.string.git_clean_tree),
                    style = MaterialTheme.typography.bodyMedium,
                    color = AdeTheme.colors.emerald,
                )
            } else {
                LazyColumn(
                    modifier = Modifier.heightIn(max = 180.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    items(gitStatus.changes, key = { it.relativePath }) { change ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(AdeRadii.InnerControl)
                                .background(AdeTheme.colors.elevated)
                                .clickable { onLoadDiff(change.relativePath) }
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = change.relativePath,
                                style = AdeCodeTextStyles.InlineCode,
                                modifier = Modifier.weight(1f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            CapabilityBadge(
                                label = "${change.indexStatus}${change.worktreeStatus}".trim().ifBlank { "M" },
                                style = AdeCodeTextStyles.TabularMetric,
                            )
                        }
                    }
                }
            }

            if (activeDiff.isNotBlank()) {
                Text(
                    text = stringResource(R.string.git_diff_title),
                    style = MaterialTheme.typography.labelLarge,
                    color = AdeTheme.colors.textMuted,
                )
                Text(
                    text = activeDiff.take(4000),
                    style = AdeCodeTextStyles.CodeBlock,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 160.dp)
                        .clip(AdeRadii.CodeBlock)
                        .background(AdeTheme.colors.codeBackground)
                        .horizontalScroll(rememberScrollState())
                        .padding(10.dp),
                )
            }

            if (gitStatus.isGitRepo) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = commitMessage,
                        onValueChange = { commitMessage = it },
                        placeholder = { Text(stringResource(R.string.git_commit_placeholder)) },
                        singleLine = true,
                        shape = AdeRadii.Card,
                        modifier = Modifier.weight(1f),
                    )
                    Button(
                        onClick = {
                            onCommit(commitMessage)
                            commitMessage = ""
                        },
                        enabled = commitMessage.isNotBlank(),
                        shape = AdeRadii.InnerControl,
                    ) {
                        Text(stringResource(R.string.git_commit_action))
                    }
                }
            }
            Spacer(modifier = Modifier.height(4.dp))
        }
    }
}
