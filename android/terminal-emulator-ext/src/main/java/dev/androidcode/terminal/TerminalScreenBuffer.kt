/*
 * Copyright 2026 AndroidCode Contributors
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 */
package dev.androidcode.terminal

/**
 * Style bitflags packed per cell in [TerminalScreenBuffer].
 */
object CellStyle {
    const val NONE: Int = 0
    const val BOLD: Int = 1 shl 0
    const val DIM: Int = 1 shl 1
    const val ITALIC: Int = 1 shl 2
    const val UNDERLINE: Int = 1 shl 3
    const val INVERSE: Int = 1 shl 4
    const val STRIKETHROUGH: Int = 1 shl 5
    const val HIDDEN: Int = 1 shl 6
    const val BLINK: Int = 1 shl 7
    const val WIDE_LEAD: Int = 1 shl 8
    const val WIDE_CONTINUATION: Int = 1 shl 9
}

/**
 * Immutable selection bounds expressed in absolute line coordinates
 * (`0` is the oldest line currently in scrollback; `scrollbackSize` is screen row `0`).
 */
data class TerminalSelection(
    val startLine: Int,
    val startCol: Int,
    val endLine: Int,
    val endCol: Int,
) {
    fun normalized(): TerminalSelection {
        return if (startLine < endLine || (startLine == endLine && startCol <= endCol)) {
            this
        } else {
            TerminalSelection(endLine, endCol, startLine, startCol)
        }
    }
}

/**
 * Search match located inside [TerminalScreenBuffer] in absolute line coordinates
 * (`0` is oldest scrollback line, `scrollbackSize` is top screen row).
 */
data class TerminalSearchMatch(
    val lineIndex: Int,
    val startCol: Int,
    val endCol: Int,
    val lineText: String,
)

/**
 * Row storage for a single terminal line (codepoints + parallel style/color arrays + lazy
 * combining-mark map for NFD Vietnamese diacritics and Unicode grapheme clusters).
 */
class TerminalRow(val cols: Int) {
    val chars: IntArray = IntArray(cols) { ' '.code }
    val fg: IntArray = IntArray(cols) { TerminalColors.DEFAULT_FG }
    val bg: IntArray = IntArray(cols) { TerminalColors.DEFAULT_BG }
    val style: IntArray = IntArray(cols) { CellStyle.NONE }
    private var combiningMarks: HashMap<Int, String>? = null

    fun setCell(col: Int, codePoint: Int, fgColor: Int, bgColor: Int, cellStyle: Int) {
        if (col !in 0 until cols) return
        chars[col] = codePoint
        fg[col] = fgColor
        bg[col] = bgColor
        style[col] = cellStyle
        combiningMarks?.remove(col)
    }

    fun appendCombining(col: Int, codePoint: Int) {
        if (col !in 0 until cols) return
        val map = combiningMarks ?: HashMap<Int, String>(4).also { combiningMarks = it }
        val existing = map[col].orEmpty()
        if (existing.length >= MAX_COMBINING_UTF16_LEN) return
        val sb = StringBuilder(existing.length + 2)
        sb.append(existing)
        sb.appendCodePoint(codePoint)
        map[col] = sb.toString()
    }

    fun getCombining(col: Int): String? = combiningMarks?.get(col)

    fun clearWidePairIfSplit(col: Int, bgColor: Int = TerminalColors.DEFAULT_BG) {
        if (col !in 0 until cols) return
        val st = style[col]
        if ((st and CellStyle.WIDE_LEAD) != 0 && col + 1 < cols &&
            (style[col + 1] and CellStyle.WIDE_CONTINUATION) != 0
        ) {
            clearRange(col + 1, col + 2, bgColor)
        } else if ((st and CellStyle.WIDE_CONTINUATION) != 0 && col - 1 >= 0 &&
            (style[col - 1] and CellStyle.WIDE_LEAD) != 0
        ) {
            clearRange(col - 1, col, bgColor)
        }
    }

    fun clearRange(fromCol: Int, toColExclusive: Int, bgColor: Int = TerminalColors.DEFAULT_BG) {
        val start = fromCol.coerceIn(0, cols)
        val end = toColExclusive.coerceIn(start, cols)
        for (c in start until end) {
            chars[c] = ' '.code
            fg[c] = TerminalColors.DEFAULT_FG
            bg[c] = bgColor
            style[c] = CellStyle.NONE
            combiningMarks?.remove(c)
        }
    }

    fun shiftRight(fromCol: Int, count: Int, bgColor: Int = TerminalColors.DEFAULT_BG) {
        if (fromCol !in 0 until cols) return
        val n = count.coerceIn(1, (cols - fromCol).coerceAtLeast(1))
        clearWidePairIfSplit(fromCol, bgColor)
        val oldMarks = combiningMarks
        val newMarks = if (oldMarks != null) HashMap<Int, String>(oldMarks.size) else null
        if (oldMarks != null && newMarks != null) {
            for ((k, v) in oldMarks) {
                when {
                    k < fromCol -> newMarks[k] = v
                    k + n < cols -> newMarks[k + n] = v
                }
            }
        }
        for (c in (cols - 1) downTo (fromCol + n)) {
            chars[c] = chars[c - n]
            fg[c] = fg[c - n]
            bg[c] = bg[c - n]
            style[c] = style[c - n]
        }
        combiningMarks = newMarks
        clearRange(fromCol, (fromCol + n).coerceAtMost(cols), bgColor)
        // If a wide lead ended up orphaned on the last column, clear it cleanly.
        if (cols > 0 && (style[cols - 1] and CellStyle.WIDE_LEAD) != 0) {
            clearRange(cols - 1, cols, bgColor)
        }
    }

    fun shiftLeft(fromCol: Int, count: Int, bgColor: Int = TerminalColors.DEFAULT_BG) {
        if (fromCol !in 0 until cols) return
        val n = count.coerceIn(1, (cols - fromCol).coerceAtLeast(1))
        clearWidePairIfSplit(fromCol, bgColor)
        if (fromCol + n < cols) {
            clearWidePairIfSplit(fromCol + n, bgColor)
        }
        val oldMarks = combiningMarks
        val newMarks = if (oldMarks != null) HashMap<Int, String>(oldMarks.size) else null
        if (oldMarks != null && newMarks != null) {
            for ((k, v) in oldMarks) {
                when {
                    k < fromCol -> newMarks[k] = v
                    k >= fromCol + n -> newMarks[k - n] = v
                }
            }
        }
        for (c in fromCol until (cols - n)) {
            chars[c] = chars[c + n]
            fg[c] = fg[c + n]
            bg[c] = bg[c + n]
            style[c] = style[c + n]
        }
        combiningMarks = newMarks
        clearRange((cols - n).coerceAtLeast(0), cols, bgColor)
    }

    fun copyFrom(other: TerminalRow) {
        val count = minOf(cols, other.cols)
        System.arraycopy(other.chars, 0, chars, 0, count)
        System.arraycopy(other.fg, 0, fg, 0, count)
        System.arraycopy(other.bg, 0, bg, 0, count)
        System.arraycopy(other.style, 0, style, 0, count)
        combiningMarks = other.combiningMarks?.let { src ->
            val filtered = HashMap<Int, String>()
            for ((k, v) in src) {
                if (k in 0 until count) {
                    filtered[k] = v
                }
            }
            if (filtered.isEmpty()) null else filtered
        }
        if (count < cols) {
            clearRange(count, cols)
        }
        // Sanitize an orphaned wide-lead glyph cut off at the new right edge
        if (count > 0 && count < other.cols && (style[count - 1] and CellStyle.WIDE_LEAD) != 0) {
            clearRange(count - 1, count)
        }
    }

    fun cloneRow(targetCols: Int = cols): TerminalRow {
        val copy = TerminalRow(targetCols)
        copy.copyFrom(this)
        return copy
    }

    fun toPlainText(fromCol: Int = 0, toColExclusive: Int = cols): String {
        val start = fromCol.coerceIn(0, cols)
        val end = toColExclusive.coerceIn(start, cols)
        val sb = StringBuilder(end - start)
        for (c in start until end) {
            val cp = chars[c]
            if (cp > 0) {
                sb.appendCodePoint(cp)
                combiningMarks?.get(c)?.let { sb.append(it) }
            }
        }
        return sb.toString().trimEnd()
    }

    /**
     * Maps a plain-text character index from [toPlainText] back to its terminal cell column.
     */
    internal fun textIndexToColumn(textIndex: Int): Int {
        if (textIndex <= 0) return 0
        var charPos = 0
        for (c in 0 until cols) {
            val cp = chars[c]
            if (cp <= 0) continue
            val cellLen = Character.charCount(cp) + (combiningMarks?.get(c)?.length ?: 0)
            if (textIndex < charPos + cellLen) {
                return c
            }
            charPos += cellLen
        }
        return (cols - 1).coerceAtLeast(0)
    }

    companion object {
        private const val MAX_COMBINING_UTF16_LEN: Int = 16
    }
}

/**
 * Immutable snapshot taken under lock for tear-free UI rendering at 60 fps.
 */
data class TerminalSnapshot(
    val cols: Int,
    val rows: Int,
    val scrollbackSize: Int,
    val lines: List<TerminalRow>,
    val cursorRow: Int,
    val cursorCol: Int,
    val cursorVisible: Boolean,
    val isAlternateScreen: Boolean,
    val title: String,
    val revision: Long,
    val bracketedPasteMode: Boolean = false,
    val autoWrapMode: Boolean = true,
) {
    val totalLines: Int get() = lines.size
}

private data class SavedCursorState(
    var row: Int = 0,
    var col: Int = 0,
    var fg: Int = TerminalColors.DEFAULT_FG,
    var bg: Int = TerminalColors.DEFAULT_BG,
    var style: Int = CellStyle.NONE,
    var pendingWrap: Boolean = false,
)

/**
 * Thread-safe VT100/xterm/ANSI-256/TrueColor screen grid with deep bounded scrollback ring buffer,
 * full alternate screen isolation, wide CJK/Emoji cell tracking, and combining-mark support.
 */
class TerminalScreenBuffer(
    initialCols: Int = 80,
    initialRows: Int = 24,
    private val maxScrollbackLines: Int = DEFAULT_MAX_SCROLLBACK,
) {
    private val lock = Any()

    var cols: Int = initialCols.coerceAtLeast(MIN_COLS)
        private set
    var rows: Int = initialRows.coerceAtLeast(MIN_ROWS)
        private set

    private var primaryGrid: Array<TerminalRow> = Array(rows) { TerminalRow(cols) }
    private var altGrid: Array<TerminalRow> = Array(rows) { TerminalRow(cols) }
    private var useAltGrid: Boolean = false

    private val scrollback: ArrayDeque<TerminalRow> = ArrayDeque(minOf(maxScrollbackLines, 512))

    var cursorRow: Int = 0
        private set
    var cursorCol: Int = 0
        private set
    var cursorVisible: Boolean = true
        private set
    var applicationCursorKeys: Boolean = false
        private set
    var autoWrapMode: Boolean = true
        private set
    var bracketedPasteMode: Boolean = false
        private set
    var mouseTrackingMode: Int = 0
        private set
    var sgrMouseMode: Boolean = false
        private set
    var title: String = ""
        private set

    private var pendingWrap: Boolean = false
    private var scrollTop: Int = 0
    private var scrollBottom: Int = rows - 1
    private var lastPrintedCodePoint: Int = ' '.code

    // Separate saved cursors so TUI ESC 7 / CSI s inside ?1049h never clobbers primary shell cursor.
    private val primarySavedCursor = SavedCursorState()
    private val altSavedCursor = SavedCursorState()
    private val altEntrySavedCursor = SavedCursorState()

    var currentFg: Int = TerminalColors.DEFAULT_FG
    var currentBg: Int = TerminalColors.DEFAULT_BG
    var currentStyle: Int = CellStyle.NONE

    private var revision: Long = 0L

    private fun activeGrid(): Array<TerminalRow> = if (useAltGrid) altGrid else primaryGrid

    private fun activeSavedCursor(): SavedCursorState =
        if (useAltGrid) altSavedCursor else primarySavedCursor

    fun <T> withLock(block: () -> T): T = synchronized(lock) { block() }

    fun markDirty() {
        revision++
    }

    fun getRevision(): Long = synchronized(lock) { revision }

    fun isAlternateScreenActive(): Boolean = synchronized(lock) { useAltGrid }

    fun putChar(codePoint: Int) = synchronized(lock) {
        val width = displayWidth(codePoint)
        val grid = activeGrid()

        // Zero-width combining marks (e.g., NFD Vietnamese diacritics, variation selectors)
        if (width == 0) {
            if (cursorRow in 0 until rows) {
                val targetCol = when {
                    pendingWrap -> (cols - 1).coerceAtLeast(0)
                    cursorCol > 0 -> cursorCol - 1
                    else -> 0
                }
                val row = grid[cursorRow]
                val attachCol = if (targetCol > 0 &&
                    (row.style[targetCol] and CellStyle.WIDE_CONTINUATION) != 0
                ) {
                    targetCol - 1
                } else {
                    targetCol
                }
                row.appendCombining(attachCol, codePoint)
                revision++
            }
            return@synchronized
        }

        if (pendingWrap) {
            if (autoWrapMode) {
                cursorCol = 0
                lineFeedInternal()
            }
            pendingWrap = false
        }

        val safeRow = cursorRow.coerceIn(0, rows - 1)
        cursorRow = safeRow

        if (width == 2 && cols >= 2) {
            if (cursorCol >= cols - 1) {
                if (autoWrapMode) {
                    grid[cursorRow].clearWidePairIfSplit(cols - 1, currentBg)
                    grid[cursorRow].clearRange(cols - 1, cols, currentBg)
                    cursorCol = 0
                    lineFeedInternal()
                } else {
                    cursorCol = (cols - 2).coerceAtLeast(0)
                }
            }
            val row = activeGrid()[cursorRow]
            row.clearWidePairIfSplit(cursorCol, currentBg)
            row.clearWidePairIfSplit(cursorCol + 1, currentBg)
            val baseStyle = currentStyle and (CellStyle.WIDE_LEAD or CellStyle.WIDE_CONTINUATION).inv()
            row.setCell(cursorCol, codePoint, currentFg, currentBg, baseStyle or CellStyle.WIDE_LEAD)
            row.setCell(
                cursorCol + 1,
                WIDE_CHAR_CONTINUATION,
                currentFg,
                currentBg,
                baseStyle or CellStyle.WIDE_CONTINUATION,
            )
            if (cursorCol + 2 >= cols) {
                cursorCol = cols - 1
                pendingWrap = autoWrapMode
            } else {
                cursorCol += 2
            }
        } else {
            val safeCol = cursorCol.coerceIn(0, cols - 1)
            cursorCol = safeCol
            val row = grid[cursorRow]
            row.clearWidePairIfSplit(cursorCol, currentBg)
            val cleanStyle = currentStyle and (CellStyle.WIDE_LEAD or CellStyle.WIDE_CONTINUATION).inv()
            row.setCell(cursorCol, codePoint, currentFg, currentBg, cleanStyle)
            if (cursorCol >= cols - 1) {
                pendingWrap = autoWrapMode
            } else {
                cursorCol++
            }
        }

        lastPrintedCodePoint = codePoint
        revision++
    }

    fun repeatLastChar(count: Int) {
        val cp = synchronized(lock) { lastPrintedCodePoint }
        val safeCount = count.coerceIn(1, cols * rows)
        repeat(safeCount) {
            putChar(cp)
        }
    }

    fun carriageReturn() = synchronized(lock) {
        cursorCol = 0
        pendingWrap = false
        revision++
    }

    fun backspace() = synchronized(lock) {
        pendingWrap = false
        if (cursorCol > 0) {
            cursorCol--
        }
        revision++
    }

    fun tab() = forwardTab(1)

    fun forwardTab(count: Int) = synchronized(lock) {
        pendingWrap = false
        val steps = count.coerceAtLeast(1)
        var col = cursorCol
        repeat(steps) {
            col = ((col / TAB_STOP) + 1) * TAB_STOP
        }
        cursorCol = col.coerceAtMost(cols - 1)
        revision++
    }

    fun backTab(count: Int) = synchronized(lock) {
        pendingWrap = false
        val steps = count.coerceAtLeast(1)
        var col = cursorCol
        repeat(steps) {
            col = if (col > 0) ((col - 1) / TAB_STOP) * TAB_STOP else 0
        }
        cursorCol = col.coerceIn(0, cols - 1)
        revision++
    }

    fun lineFeed() = synchronized(lock) {
        lineFeedInternal()
        revision++
    }

    private fun lineFeedInternal() {
        pendingWrap = false
        if (cursorRow == scrollBottom) {
            scrollUpInternal(1)
        } else if (cursorRow < rows - 1) {
            cursorRow++
        }
    }

    fun reverseIndex() = synchronized(lock) {
        pendingWrap = false
        if (cursorRow == scrollTop) {
            scrollDownInternal(1)
        } else if (cursorRow > 0) {
            cursorRow--
        }
        revision++
    }

    fun moveCursorRelative(dRow: Int, dCol: Int) = synchronized(lock) {
        pendingWrap = false
        cursorRow = (cursorRow + dRow).coerceIn(0, rows - 1)
        cursorCol = (cursorCol + dCol).coerceIn(0, cols - 1)
        revision++
    }

    fun setCursorPosition(rowZeroBased: Int, colZeroBased: Int) = synchronized(lock) {
        pendingWrap = false
        cursorRow = rowZeroBased.coerceIn(0, rows - 1)
        cursorCol = colZeroBased.coerceIn(0, cols - 1)
        revision++
    }

    fun setCursorColumn(colZeroBased: Int) = synchronized(lock) {
        pendingWrap = false
        cursorCol = colZeroBased.coerceIn(0, cols - 1)
        revision++
    }

    fun setCursorRow(rowZeroBased: Int) = synchronized(lock) {
        pendingWrap = false
        cursorRow = rowZeroBased.coerceIn(0, rows - 1)
        revision++
    }

    fun setCursorVisible(visible: Boolean) = synchronized(lock) {
        cursorVisible = visible
        revision++
    }

    fun setApplicationCursorKeys(enabled: Boolean) = synchronized(lock) {
        applicationCursorKeys = enabled
    }

    fun setAutoWrapMode(enabled: Boolean) = synchronized(lock) {
        autoWrapMode = enabled
        if (!enabled) pendingWrap = false
        revision++
    }

    fun setBracketedPasteMode(enabled: Boolean) = synchronized(lock) {
        bracketedPasteMode = enabled
        revision++
    }

    fun setMouseTrackingMode(mode: Int, enabled: Boolean) = synchronized(lock) {
        mouseTrackingMode = if (enabled) mode else if (mouseTrackingMode == mode) 0 else mouseTrackingMode
    }

    fun setSgrMouseMode(enabled: Boolean) = synchronized(lock) {
        sgrMouseMode = enabled
    }

    fun setTitle(newTitle: String) = synchronized(lock) {
        title = newTitle
        revision++
    }

    fun setScrollRegion(topZeroBased: Int, bottomZeroBased: Int) = synchronized(lock) {
        val top = topZeroBased.coerceIn(0, rows - 1)
        val bottom = bottomZeroBased.coerceIn(0, rows - 1)
        if (top < bottom) {
            scrollTop = top
            scrollBottom = bottom
            cursorRow = 0
            cursorCol = 0
            pendingWrap = false
            revision++
        }
    }

    private fun saveInto(target: SavedCursorState) {
        target.row = cursorRow
        target.col = cursorCol
        target.fg = currentFg
        target.bg = currentBg
        target.style = currentStyle
        target.pendingWrap = pendingWrap
    }

    private fun restoreFrom(source: SavedCursorState) {
        cursorRow = source.row.coerceIn(0, rows - 1)
        cursorCol = source.col.coerceIn(0, cols - 1)
        currentFg = source.fg
        currentBg = source.bg
        currentStyle = source.style
        pendingWrap = false
    }

    fun saveCursor() = synchronized(lock) {
        saveInto(activeSavedCursor())
    }

    fun restoreCursor() = synchronized(lock) {
        restoreFrom(activeSavedCursor())
        revision++
    }

    fun eraseInDisplay(mode: Int) = synchronized(lock) {
        val grid = activeGrid()
        val safeRow = cursorRow.coerceIn(0, rows - 1)
        val safeCol = cursorCol.coerceIn(0, cols - 1)
        when (mode) {
            0 -> {
                grid[safeRow].clearWidePairIfSplit(safeCol, currentBg)
                grid[safeRow].clearRange(safeCol, cols, currentBg)
                for (r in (safeRow + 1) until rows) {
                    grid[r].clearRange(0, cols, currentBg)
                }
            }
            1 -> {
                for (r in 0 until safeRow) {
                    grid[r].clearRange(0, cols, currentBg)
                }
                grid[safeRow].clearWidePairIfSplit(safeCol, currentBg)
                grid[safeRow].clearRange(0, (safeCol + 1).coerceAtMost(cols), currentBg)
            }
            2 -> {
                for (r in 0 until rows) {
                    grid[r].clearRange(0, cols, currentBg)
                }
            }
            3 -> {
                scrollback.clear()
                for (r in 0 until rows) {
                    grid[r].clearRange(0, cols, currentBg)
                }
            }
        }
        revision++
    }

    fun eraseInLine(mode: Int) = synchronized(lock) {
        val safeRow = cursorRow.coerceIn(0, rows - 1)
        val safeCol = cursorCol.coerceIn(0, cols - 1)
        val row = activeGrid()[safeRow]
        when (mode) {
            0 -> {
                row.clearWidePairIfSplit(safeCol, currentBg)
                row.clearRange(safeCol, cols, currentBg)
            }
            1 -> {
                row.clearWidePairIfSplit(safeCol, currentBg)
                row.clearRange(0, (safeCol + 1).coerceAtMost(cols), currentBg)
            }
            2 -> row.clearRange(0, cols, currentBg)
        }
        revision++
    }

    fun eraseChars(count: Int) = synchronized(lock) {
        val safeRow = cursorRow.coerceIn(0, rows - 1)
        val safeCol = cursorCol.coerceIn(0, cols - 1)
        val n = count.coerceAtLeast(1)
        val end = (safeCol + n).coerceAtMost(cols)
        val row = activeGrid()[safeRow]
        row.clearWidePairIfSplit(safeCol, currentBg)
        if (end - 1 in 0 until cols) {
            row.clearWidePairIfSplit(end - 1, currentBg)
        }
        row.clearRange(safeCol, end, currentBg)
        revision++
    }

    fun insertChars(count: Int) = synchronized(lock) {
        if (cursorRow !in 0 until rows || cursorCol !in 0 until cols) return@synchronized
        activeGrid()[cursorRow].shiftRight(cursorCol, count, currentBg)
        revision++
    }

    fun deleteChars(count: Int) = synchronized(lock) {
        if (cursorRow !in 0 until rows || cursorCol !in 0 until cols) return@synchronized
        activeGrid()[cursorRow].shiftLeft(cursorCol, count, currentBg)
        revision++
    }

    fun insertLines(count: Int) = synchronized(lock) {
        if (cursorRow !in scrollTop..scrollBottom) return@synchronized
        val grid = activeGrid()
        val maxSpan = (scrollBottom - cursorRow + 1).coerceAtLeast(1)
        val n = count.coerceIn(1, maxSpan)
        for (r in scrollBottom downTo (cursorRow + n)) {
            grid[r] = grid[r - n]
        }
        for (r in cursorRow until (cursorRow + n).coerceAtMost(rows)) {
            grid[r] = TerminalRow(cols).apply { clearRange(0, cols, currentBg) }
        }
        revision++
    }

    fun deleteLines(count: Int) = synchronized(lock) {
        if (cursorRow !in scrollTop..scrollBottom) return@synchronized
        val grid = activeGrid()
        val maxSpan = (scrollBottom - cursorRow + 1).coerceAtLeast(1)
        val n = count.coerceIn(1, maxSpan)
        for (r in cursorRow..(scrollBottom - n)) {
            grid[r] = grid[r + n]
        }
        for (r in (scrollBottom - n + 1)..scrollBottom) {
            if (r in 0 until rows) {
                grid[r] = TerminalRow(cols).apply { clearRange(0, cols, currentBg) }
            }
        }
        revision++
    }

    fun scrollUp(lines: Int) = synchronized(lock) {
        scrollUpInternal(lines.coerceAtLeast(1))
        revision++
    }

    fun scrollDown(lines: Int) = synchronized(lock) {
        scrollDownInternal(lines.coerceAtLeast(1))
        revision++
    }

    private fun pushScrollbackRow(row: TerminalRow) {
        if (maxScrollbackLines <= 0) return
        if (scrollback.size >= maxScrollbackLines) {
            scrollback.removeFirst()
        }
        scrollback.addLast(row)
    }

    private fun scrollUpInternal(lines: Int) {
        val grid = activeGrid()
        val regionHeight = (scrollBottom - scrollTop + 1).coerceAtLeast(1)
        val count = lines.coerceIn(1, regionHeight)
        if (!useAltGrid && scrollTop == 0 && scrollBottom == rows - 1) {
            for (i in 0 until count) {
                pushScrollbackRow(grid[i])
            }
        }
        for (r in scrollTop..(scrollBottom - count)) {
            grid[r] = grid[r + count]
        }
        for (r in (scrollBottom - count + 1)..scrollBottom) {
            grid[r] = TerminalRow(cols).apply { clearRange(0, cols, currentBg) }
        }
    }

    private fun scrollDownInternal(lines: Int) {
        val grid = activeGrid()
        val regionHeight = (scrollBottom - scrollTop + 1).coerceAtLeast(1)
        val count = lines.coerceIn(1, regionHeight)
        for (r in scrollBottom downTo (scrollTop + count)) {
            grid[r] = grid[r - count]
        }
        for (r in scrollTop until (scrollTop + count).coerceAtMost(rows)) {
            grid[r] = TerminalRow(cols).apply { clearRange(0, cols, currentBg) }
        }
    }

    @JvmOverloads
    fun setAlternateScreen(
        enabled: Boolean,
        saveRestoreCursor: Boolean = true,
        clearAltOnSwitch: Boolean = true,
    ) = synchronized(lock) {
        if (useAltGrid == enabled) return@synchronized
        if (enabled) {
            if (saveRestoreCursor) {
                saveInto(altEntrySavedCursor)
            }
            useAltGrid = true
            if (clearAltOnSwitch) {
                altGrid = Array(rows) { TerminalRow(cols) }
            }
            cursorRow = 0
            cursorCol = 0
            scrollTop = 0
            scrollBottom = rows - 1
            pendingWrap = false
        } else {
            if (clearAltOnSwitch) {
                altGrid = Array(rows) { TerminalRow(cols) }
            }
            useAltGrid = false
            scrollTop = 0
            scrollBottom = rows - 1
            if (saveRestoreCursor) {
                restoreFrom(altEntrySavedCursor)
            } else {
                cursorRow = cursorRow.coerceIn(0, rows - 1)
                cursorCol = cursorCol.coerceIn(0, cols - 1)
                pendingWrap = false
            }
        }
        revision++
    }

    fun resetAttributes() = synchronized(lock) {
        currentFg = TerminalColors.DEFAULT_FG
        currentBg = TerminalColors.DEFAULT_BG
        currentStyle = CellStyle.NONE
    }

    fun clearScrollback() = synchronized(lock) {
        scrollback.clear()
        revision++
    }

    fun fullReset() = synchronized(lock) {
        useAltGrid = false
        primaryGrid = Array(rows) { TerminalRow(cols) }
        altGrid = Array(rows) { TerminalRow(cols) }
        cursorRow = 0
        cursorCol = 0
        cursorVisible = true
        applicationCursorKeys = false
        autoWrapMode = true
        bracketedPasteMode = false
        mouseTrackingMode = 0
        sgrMouseMode = false
        pendingWrap = false
        scrollTop = 0
        scrollBottom = rows - 1
        lastPrintedCodePoint = ' '.code
        resetAttributes()
        saveInto(primarySavedCursor)
        saveInto(altSavedCursor)
        saveInto(altEntrySavedCursor)
        revision++
    }

    fun resize(newCols: Int, newRows: Int) = synchronized(lock) {
        val targetCols = newCols.coerceAtLeast(MIN_COLS)
        val targetRows = newRows.coerceAtLeast(MIN_ROWS)
        if (targetCols == cols && targetRows == rows) return@synchronized

        // When shrinking primary screen vertically (e.g. IME keyboard opening), preserve
        // lines above the active prompt in scrollback so the prompt stays visible.
        if (!useAltGrid && targetRows < rows && cursorRow >= targetRows) {
            val shift = (cursorRow - (targetRows - 1)).coerceIn(0, rows - targetRows)
            for (r in 0 until shift) {
                pushScrollbackRow(primaryGrid[r].cloneRow(targetCols))
            }
            val newPrimary = Array(targetRows) { TerminalRow(targetCols) }
            for (r in 0 until targetRows) {
                val srcIdx = r + shift
                if (srcIdx in primaryGrid.indices) {
                    newPrimary[r].copyFrom(primaryGrid[srcIdx])
                }
            }
            primaryGrid = newPrimary
            cursorRow = (cursorRow - shift).coerceIn(0, targetRows - 1)
        } else {
            primaryGrid = resizeGrid(primaryGrid, targetCols, targetRows)
        }

        altGrid = resizeGrid(altGrid, targetCols, targetRows)
        cols = targetCols
        rows = targetRows
        scrollTop = 0
        scrollBottom = rows - 1
        cursorRow = cursorRow.coerceIn(0, rows - 1)
        cursorCol = cursorCol.coerceIn(0, cols - 1)
        pendingWrap = false
        revision++
    }

    private fun resizeGrid(
        oldGrid: Array<TerminalRow>,
        targetCols: Int,
        targetRows: Int,
    ): Array<TerminalRow> {
        val newGrid = Array(targetRows) { TerminalRow(targetCols) }
        val copyRows = minOf(oldGrid.size, targetRows)
        for (r in 0 until copyRows) {
            newGrid[r].copyFrom(oldGrid[r])
        }
        return newGrid
    }

    fun snapshot(): TerminalSnapshot = synchronized(lock) {
        val active = activeGrid()
        val sbList = if (useAltGrid) emptyList() else scrollback.map { it.cloneRow(cols) }
        val allLines = ArrayList<TerminalRow>(sbList.size + rows)
        allLines.addAll(sbList)
        for (r in 0 until rows) {
            allLines.add(active[r].cloneRow(cols))
        }
        TerminalSnapshot(
            cols = cols,
            rows = rows,
            scrollbackSize = sbList.size,
            lines = allLines,
            cursorRow = cursorRow,
            cursorCol = cursorCol,
            cursorVisible = cursorVisible,
            isAlternateScreen = useAltGrid,
            title = title,
            revision = revision,
            bracketedPasteMode = bracketedPasteMode,
            autoWrapMode = autoWrapMode,
        )
    }

    /**
     * Extracts plain text across scrollback + screen (or screen only), trimming trailing blank rows.
     */
    @JvmOverloads
    fun extractPlainText(includeScrollback: Boolean = true): String = synchronized(lock) {
        val snap = snapshot()
        val startIdx = if (includeScrollback && !snap.isAlternateScreen) 0 else snap.scrollbackSize
        if (startIdx >= snap.lines.size) return@synchronized ""
        var lastNonEmpty = startIdx - 1
        for (i in snap.lines.lastIndex downTo startIdx) {
            if (snap.lines[i].toPlainText().isNotEmpty()) {
                lastNonEmpty = i
                break
            }
        }
        if (lastNonEmpty < startIdx) return@synchronized ""
        val sb = StringBuilder()
        for (i in startIdx..lastNonEmpty) {
            sb.append(snap.lines[i].toPlainText())
            if (i < lastNonEmpty) {
                sb.append('\n')
            }
        }
        sb.toString()
    }

    /**
     * Finds all occurrences of [query] across scrollback + active screen in line order.
     */
    @JvmOverloads
    fun findMatches(query: String, ignoreCase: Boolean = true): List<TerminalSearchMatch> =
        synchronized(lock) {
            if (query.isEmpty()) return@synchronized emptyList()
            val snap = snapshot()
            val matches = ArrayList<TerminalSearchMatch>()
            for (lineIdx in snap.lines.indices) {
                val row = snap.lines[lineIdx]
                val text = row.toPlainText()
                if (text.isEmpty()) continue
                var fromIdx = 0
                while (fromIdx <= text.length - query.length) {
                    val found = text.indexOf(query, startIndex = fromIdx, ignoreCase = ignoreCase)
                    if (found < 0) break
                    val startCol = row.textIndexToColumn(found)
                    val endTextIdx = (found + query.length - 1).coerceAtLeast(found)
                    var endCol = row.textIndexToColumn(endTextIdx)
                    if (endCol + 1 < row.cols &&
                        (row.style[endCol] and CellStyle.WIDE_LEAD) != 0
                    ) {
                        endCol += 1
                    }
                    matches.add(
                        TerminalSearchMatch(
                            lineIndex = lineIdx,
                            startCol = startCol,
                            endCol = endCol,
                            lineText = text,
                        ),
                    )
                    fromIdx = found + query.length.coerceAtLeast(1)
                }
            }
            matches
        }

    fun extractSelectedText(selection: TerminalSelection): String = synchronized(lock) {
        val norm = selection.normalized()
        val snap = snapshot()
        if (snap.lines.isEmpty()) return@synchronized ""
        val first = norm.startLine.coerceIn(0, snap.lines.lastIndex)
        val last = norm.endLine.coerceIn(first, snap.lines.lastIndex)
        val sb = StringBuilder()
        for (lineIdx in first..last) {
            val row = snap.lines[lineIdx]
            val fromCol = if (lineIdx == first) norm.startCol else 0
            val toCol = if (lineIdx == last) norm.endCol + 1 else row.cols
            sb.append(row.toPlainText(fromCol, toCol))
            if (lineIdx < last) {
                sb.append('\n')
            }
        }
        sb.toString()
    }

    fun getScreenLineText(rowIndex: Int): String = synchronized(lock) {
        val grid = activeGrid()
        if (rowIndex !in 0 until rows) return@synchronized ""
        grid[rowIndex].toPlainText()
    }

    fun getScrollbackCount(): Int = synchronized(lock) { scrollback.size }

    companion object {
        const val DEFAULT_MAX_SCROLLBACK: Int = 4000
        const val MIN_COLS: Int = 10
        const val MIN_ROWS: Int = 4
        const val WIDE_CHAR_CONTINUATION: Int = 0
        private const val TAB_STOP: Int = 8

        /**
         * Computes POSIX/xterm display cell width (`0` for combining marks, `2` for CJK/fullwidth/emoji,
         * `1` for ASCII, Latin, Vietnamese NFC, box-drawing, and standard symbols).
         */
        fun displayWidth(cp: Int): Int {
            if (cp < 0x20 || cp == 0x7F || cp in 0x80..0x9F) return 0
            // Combining marks, zero-width controls, variation selectors
            if (cp in 0x0300..0x036F ||
                cp in 0x1AB0..0x1AFF ||
                cp in 0x1DC0..0x1DFF ||
                cp in 0x200B..0x200F ||
                cp == 0x2060 ||
                cp in 0x20D0..0x20FF ||
                cp in 0xFE00..0xFE0F ||
                cp in 0xFE20..0xFE2F ||
                cp == 0xFEFF ||
                cp in 0xE0100..0xE01EF
            ) {
                return 0
            }
            val type = Character.getType(cp)
            if (type == Character.NON_SPACING_MARK.toInt() ||
                type == Character.ENCLOSING_MARK.toInt() ||
                type == Character.FORMAT.toInt()
            ) {
                return 0
            }
            // East Asian Wide, Fullwidth, Hangul, CJK Ideographs, Emoji pictographs
            if (cp in 0x1100..0x115F ||
                cp == 0x2329 || cp == 0x232A ||
                cp in 0x2E80..0x303E ||
                cp in 0x3040..0xA4CF ||
                cp in 0xAC00..0xD7A3 ||
                cp in 0xF900..0xFAFF ||
                cp in 0xFE10..0xFE19 ||
                cp in 0xFE30..0xFE6F ||
                cp in 0xFF00..0xFF60 ||
                cp in 0xFFE0..0xFFE6 ||
                cp in 0x1F300..0x1FAFF ||
                cp in 0x20000..0x3FFFD
            ) {
                return 2
            }
            return 1
        }
    }
}
