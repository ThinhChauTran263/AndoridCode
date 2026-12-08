package dev.androidcode.app.presentation.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Code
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
import androidx.compose.ui.unit.sp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.DoubleBezelCard
import dev.androidcode.app.designsystem.GlassHairlineDivider
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.presentation.editor.CodeSyntaxHighlighter

private sealed interface MarkdownBlock {
    data class Heading(val level: Int, val text: String) : MarkdownBlock
    data class Paragraph(val text: String) : MarkdownBlock
    data class Blockquote(val text: String) : MarkdownBlock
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
    val quoteBuf = StringBuilder()

    fun flushParagraph() {
        if (paraBuf.isNotEmpty()) {
            blocks.add(MarkdownBlock.Paragraph(paraBuf.toString().trimEnd()))
            paraBuf.setLength(0)
        }
    }

    fun flushQuote() {
        if (quoteBuf.isNotEmpty()) {
            blocks.add(MarkdownBlock.Blockquote(quoteBuf.toString().trimEnd()))
            quoteBuf.setLength(0)
        }
    }

    fun flushTextBuffers() {
        flushParagraph()
        flushQuote()
    }

    for (line in lines) {
        val trimmed = line.trimStart()
        if (trimmed.startsWith("```")) {
            if (!inCode) {
                flushTextBuffers()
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
            trimmed.isEmpty() -> flushTextBuffers()
            trimmed.startsWith(">") -> {
                flushParagraph()
                val quotedLine = trimmed.removePrefix(">").trimStart()
                if (quoteBuf.isNotEmpty()) quoteBuf.append('\n')
                quoteBuf.append(quotedLine)
            }
            trimmed.startsWith("### ") -> {
                flushTextBuffers()
                blocks.add(MarkdownBlock.Heading(3, trimmed.removePrefix("### ").trim()))
            }
            trimmed.startsWith("## ") -> {
                flushTextBuffers()
                blocks.add(MarkdownBlock.Heading(2, trimmed.removePrefix("## ").trim()))
            }
            trimmed.startsWith("# ") -> {
                flushTextBuffers()
                blocks.add(MarkdownBlock.Heading(1, trimmed.removePrefix("# ").trim()))
            }
            trimmed.startsWith("- ") || trimmed.startsWith("* ") -> {
                flushTextBuffers()
                blocks.add(MarkdownBlock.ListLine("•", trimmed.substring(2).trim()))
            }
            trimmed.length > 2 && trimmed[0].isDigit() && trimmed.indexOf(". ") in 1..3 -> {
                flushTextBuffers()
                val dot = trimmed.indexOf(". ")
                blocks.add(
                    MarkdownBlock.ListLine(
                        marker = trimmed.substring(0, dot + 1),
                        text = trimmed.substring(dot + 2).trim(),
                    ),
                )
            }
            else -> {
                flushQuote()
                if (paraBuf.isNotEmpty()) paraBuf.append('\n')
                paraBuf.append(line)
            }
        }
    }

    if (inCode) {
        blocks.add(MarkdownBlock.CodeFence(codeLang, codeBuf.toString().trimEnd('\n')))
    } else {
        flushTextBuffers()
    }
    return blocks
}

@Composable
private fun buildInlineStyledText(raw: String): AnnotatedString {
    val colors = AdeTheme.colors
    val inlineCodeBg = colors.elevated
    val inlineCodeFg = colors.accent
    val strongColor = colors.textPrimary
    return remember(raw, inlineCodeBg, inlineCodeFg, strongColor) {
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
                                    fontSize = 12.5.sp,
                                    fontWeight = FontWeight.Medium,
                                    background = inlineCodeBg,
                                    color = inlineCodeFg,
                                ),
                            )
                            append("\u00A0")
                            append(raw.substring(i + 1, end))
                            append("\u00A0")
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
                            pushStyle(
                                SpanStyle(
                                    fontWeight = FontWeight.SemiBold,
                                    color = strongColor,
                                ),
                            )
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
    val colors = AdeTheme.colors
    val blocks = remember(markdown) { parseStreamingMarkdown(markdown) }
    val clipboard = LocalClipboardManager.current

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(9.dp),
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
                        color = colors.textPrimary,
                        modifier = Modifier.padding(top = if (block.level == 1) 6.dp else 3.dp),
                    )
                }

                is MarkdownBlock.Paragraph -> {
                    Text(
                        text = buildInlineStyledText(block.text),
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.textPrimary,
                    )
                }

                is MarkdownBlock.Blockquote -> {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(IntrinsicSize.Min)
                            .clip(AdeRadii.InnerControl)
                            .background(colors.elevated.copy(alpha = if (colors.isDark) 0.65f else 0.85f))
                            .border(0.75.dp, colors.subtleBorder, AdeRadii.InnerControl)
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .width(3.dp)
                                .fillMaxHeight()
                                .clip(RoundedCornerShape(2.dp))
                                .background(colors.accent),
                        )
                        Text(
                            text = buildInlineStyledText(block.text),
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.textSecondary,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }

                is MarkdownBlock.ListLine -> {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 4.dp),
                        horizontalArrangement = Arrangement.spacedBy(9.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        Text(
                            text = block.marker,
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.SemiBold,
                            color = colors.accent,
                        )
                        Text(
                            text = buildInlineStyledText(block.text),
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.textPrimary,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }

                is MarkdownBlock.CodeFence -> {
                    val isDarkCode = colors.isDark
                    val highlighted = remember(block.code, block.language, isDarkCode) {
                        CodeSyntaxHighlighter.highlightToAnnotatedString(
                            code = block.code,
                            languageHint = block.language,
                            isDark = isDarkCode,
                        )
                    }
                    DoubleBezelCard(
                        innerColor = colors.codeBackground,
                        shadowElevation = 4.dp,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(colors.elevated)
                                .padding(start = 12.dp, end = 4.dp, top = 2.dp, bottom = 2.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            CapabilityBadge(
                                label = block.language.ifBlank { "code" },
                                containerColor = colors.surface,
                                contentColor = colors.textSecondary,
                                style = AdeCodeTextStyles.TabularMetric,
                                icon = Icons.Rounded.Code,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            Box(modifier = Modifier.weight(1f))
                            TactileIconButton(
                                icon = Icons.Rounded.ContentCopy,
                                contentDescription = stringResource(R.string.chat_copy_code),
                                tint = colors.textSecondary,
                                iconSize = 16.dp,
                                onClick = {
                                    clipboard.setText(AnnotatedString(block.code))
                                    onCodeCopied?.invoke(block.code)
                                },
                            )
                        }
                        GlassHairlineDivider()
                        Text(
                            text = highlighted,
                            style = AdeCodeTextStyles.CodeBlock,
                            color = colors.textPrimary,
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
