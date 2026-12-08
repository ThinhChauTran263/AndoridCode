package dev.androidcode.app.presentation.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.presentation.editor.CodeSyntaxHighlighter

private sealed interface MarkdownBlock {
    data class Heading(val level: Int, val text: String) : MarkdownBlock
    data class Paragraph(val text: String) : MarkdownBlock
    data class ListLine(val marker: String, val text: String) : MarkdownBlock
    data class CodeFence(val language: String, val code: String) : MarkdownBlock
}

private fun parseStreamingMarkdown(source: String): List<MarkdownBlock> {
    if (source.isBlank()) return emptyList()
    val blocks = mutableListOf<MarkdownBlock>()
    val lines = source.split('\n')
    var inCode = false
    var codeLang = ""
    val codeBuf = StringBuilder()
    val paraBuf = StringBuilder()

    fun flushParagraph() {
        if (paraBuf.isNotEmpty()) {
            blocks.add(MarkdownBlock.Paragraph(paraBuf.toString().trimEnd()))
            paraBuf.setLength(0)
        }
    }

    for (line in lines) {
        val trimmed = line.trimStart()
        if (trimmed.startsWith("```")) {
            if (!inCode) {
                flushParagraph()
                inCode = true
                codeLang = trimmed.removePrefix("```").trim()
                codeBuf.setLength(0)
            } else {
                blocks.add(MarkdownBlock.CodeFence(codeLang, codeBuf.toString().trimEnd('\n')))
                inCode = false
                codeLang = ""
                codeBuf.setLength(0)
            }
            continue
        }
        if (inCode) {
            codeBuf.append(line).append('\n')
            continue
        }
        when {
            trimmed.isEmpty() -> flushParagraph()
            trimmed.startsWith("### ") -> {
                flushParagraph()
                blocks.add(MarkdownBlock.Heading(3, trimmed.removePrefix("### ").trim()))
            }
            trimmed.startsWith("## ") -> {
                flushParagraph()
                blocks.add(MarkdownBlock.Heading(2, trimmed.removePrefix("## ").trim()))
            }
            trimmed.startsWith("# ") -> {
                flushParagraph()
                blocks.add(MarkdownBlock.Heading(1, trimmed.removePrefix("# ").trim()))
            }
            trimmed.startsWith("- ") || trimmed.startsWith("* ") -> {
                flushParagraph()
                blocks.add(MarkdownBlock.ListLine("•", trimmed.substring(2).trim()))
            }
            trimmed.length > 2 && trimmed[0].isDigit() && trimmed.indexOf(". ") in 1..3 -> {
                flushParagraph()
                val dot = trimmed.indexOf(". ")
                blocks.add(
                    MarkdownBlock.ListLine(
                        marker = trimmed.substring(0, dot + 1),
                        text = trimmed.substring(dot + 2).trim(),
                    ),
                )
            }
            else -> {
                if (paraBuf.isNotEmpty()) paraBuf.append('\n')
                paraBuf.append(line)
            }
        }
    }

    if (inCode) {
        blocks.add(MarkdownBlock.CodeFence(codeLang, codeBuf.toString().trimEnd('\n')))
    } else {
        flushParagraph()
    }
    return blocks
}

@Composable
private fun buildInlineStyledText(raw: String): AnnotatedString {
    val inlineCodeBg = AdeTheme.colors.elevated
    val accent = AdeTheme.colors.accentBlue
    return remember(raw, inlineCodeBg, accent) {
        buildAnnotatedString {
            var i = 0
            val n = raw.length
            while (i < n) {
                when {
                    raw[i] == '`' -> {
                        val end = raw.indexOf('`', i + 1)
                        if (end > i + 1) {
                            pushStyle(
                                SpanStyle(
                                    fontFamily = FontFamily.Monospace,
                                    background = inlineCodeBg,
                                    color = accent,
                                ),
                            )
                            append(raw.substring(i + 1, end))
                            pop()
                            i = end + 1
                        } else {
                            append(raw[i])
                            i++
                        }
                    }
                    raw.startsWith("**", i) -> {
                        val end = raw.indexOf("**", i + 2)
                        if (end > i + 2) {
                            pushStyle(SpanStyle(fontWeight = FontWeight.SemiBold))
                            append(raw.substring(i + 2, end))
                            pop()
                            i = end + 2
                        } else {
                            append(raw[i])
                            i++
                        }
                    }
                    raw[i] == '*' && (i + 1 < n && raw[i + 1] != ' ') -> {
                        val end = raw.indexOf('*', i + 1)
                        if (end > i + 1) {
                            pushStyle(SpanStyle(fontStyle = FontStyle.Italic))
                            append(raw.substring(i + 1, end))
                            pop()
                            i = end + 1
                        } else {
                            append(raw[i])
                            i++
                        }
                    }
                    else -> {
                        append(raw[i])
                        i++
                    }
                }
            }
        }
    }
}

@Composable
fun StreamingMarkdownBody(
    markdown: String,
    modifier: Modifier = Modifier,
    onCodeCopied: ((String) -> Unit)? = null,
) {
    val blocks = remember(markdown) { parseStreamingMarkdown(markdown) }
    val clipboard = LocalClipboardManager.current

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        for (block in blocks) {
            when (block) {
                is MarkdownBlock.Heading -> {
                    val style = when (block.level) {
                        1 -> MaterialTheme.typography.titleLarge
                        2 -> MaterialTheme.typography.titleMedium
                        else -> MaterialTheme.typography.titleSmall
                    }
                    Text(
                        text = buildInlineStyledText(block.text),
                        style = style,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                }

                is MarkdownBlock.Paragraph -> {
                    Text(
                        text = buildInlineStyledText(block.text),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                }

                is MarkdownBlock.ListLine -> {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        Text(
                            text = block.marker,
                            style = MaterialTheme.typography.bodyMedium,
                            color = AdeTheme.colors.accentBlue,
                        )
                        Text(
                            text = buildInlineStyledText(block.text),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }

                is MarkdownBlock.CodeFence -> {
                    val isDarkCode = AdeTheme.colors.isDark
                    val highlighted = remember(block.code, block.language, isDarkCode) {
                        CodeSyntaxHighlighter.highlightToAnnotatedString(
                            code = block.code,
                            languageHint = block.language,
                            isDark = isDarkCode,
                        )
                    }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(AdeRadii.CodeBlock)
                            .background(AdeTheme.colors.codeBackground)
                            .border(1.dp, AdeTheme.colors.hairlineBorder, AdeRadii.CodeBlock),
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(AdeTheme.colors.elevated)
                                .padding(start = 12.dp, end = 4.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = block.language.ifBlank { "code" },
                                style = AdeCodeTextStyles.TabularMetric,
                                color = AdeTheme.colors.textMuted,
                            )
                            TactileIconButton(
                                icon = Icons.Rounded.ContentCopy,
                                contentDescription = stringResource(R.string.chat_copy_code),
                                tint = AdeTheme.colors.textMuted,
                                onClick = {
                                    clipboard.setText(AnnotatedString(block.code))
                                    onCodeCopied?.invoke(block.code)
                                },
                            )
                        }
                        Text(
                            text = highlighted,
                            style = AdeCodeTextStyles.CodeBlock,
                            color = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState())
                                .padding(12.dp),
                        )
                    }
                }
            }
        }
    }
}
