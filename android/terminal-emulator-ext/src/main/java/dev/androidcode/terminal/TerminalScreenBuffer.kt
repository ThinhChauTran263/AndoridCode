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
 * Row storage for a single terminal line (codepoints + parallel style/color arrays for compact memory).
 */
class TerminalRow(val cols: Int) {
    val chars: IntArray = IntArray(cols) { ' '.code }
    val fg: IntArray = IntArray(cols) { TerminalColors.DEFAULT_FG }
    val bg: IntArray = IntArray(cols) { TerminalColors.DEFAULT_BG }
    val style: IntArray = IntArray(cols) { CellStyle.NONE }

    fun setCell(col: Int, codePoint: Int, fgColor: Int, bgColor: Int, cellStyle: Int) {
        if (col !in 0 until cols) return
        chars[col] = codePoint
        fg[col] = fgColor
        bg[col] = bgColor
        style[col] = cellStyle
    }

    fun clearRange(fromCol: Int, toColExclusive: Int, bgColor: Int = TerminalColors.DEFAULT_BG) {
        val start = fromCol.coerceIn(0, cols)
        val end = toColExclusive.coerceIn(start, cols)
        for (c in start until end) {
            chars[c] = ' '.code
            fg[c] = TerminalColors.DEFAULT_FG
            bg[c] = bgColor
            style[c] = CellStyle.NONE
        }
    }

    fun copyFrom(other: TerminalRow) {
        val count = minOf(cols, other.cols)
        System.arraycopy(other.chars, 0, chars, 0, count)
        System.arraycopy(other.fg, 0, fg, 0, count)
        System.arraycopy(other.bg, 0, bg, 0, count)
        System.arraycopy(other.style, 0, style, 0, count)
        if (count < cols) {
            clearRange(count, cols)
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
            }
        }
        return sb.toString().trimEnd()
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
) {
    val totalLines: Int get() = lines.size
}

/**
 * Thread-safe VT100/ANSI screen grid with bounded scrollback ring buffer and alternate screen.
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

    private val scrollback: ArrayDeque<TerminalRow> = ArrayDeque(minOf(maxScrollbackLines, 256))

    var cursorRow: Int = 0
        private set
    var cursorCol: Int = 0
        private set
    var cursorVisible: Boolean = true
        private set
    var applicationCursorKeys: Boolean = false
        private set
    var title: String = ""
        private set

    private var pendingWrap: Boolean = false
    private var scrollTop: Int = 0
    private var scrollBottom: Int = rows - 1

    private var savedCursorRow: Int = 0
    private var savedCursorCol: Int = 0
    private var savedFg: Int = TerminalColors.DEFAULT_FG
    private var savedBg: Int = TerminalColors.DEFAULT_BG
    private var savedStyle: Int = CellStyle.NONE

    var currentFg: Int = TerminalColors.DEFAULT_FG
    var currentBg: Int = TerminalColors.DEFAULT_BG
    var currentStyle: Int = CellStyle.NONE

    private var revision: Long = 0L

    private fun activeGrid(): Array<TerminalRow> = if (useAltGrid) altGrid else primaryGrid

    fun <T> withLock(block: () -> T): T = synchronized(lock) { block() }

    fun markDirty() {
        revision++
    }

    fun getRevision(): Long = synchronized(lock) { revision }

    fun putChar(codePoint: Int) = synchronized(lock) {
        if (pendingWrap) {
            cursorCol = 0
            lineFeedInternal()
            pendingWrap = false
        }
        val grid = activeGrid()
        if (cursorRow in 0 until rows && cursorCol in 0 until cols) {
            grid[cursorRow].setCell(cursorCol, codePoint, currentFg, currentBg, currentStyle)
        }
        if (cursorCol >= cols - 1) {
            pendingWrap = true
        } else {
            cursorCol++
        }
        revision++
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

    fun tab() = synchronized(lock) {
        pendingWrap = false
        val nextTabStop = ((cursorCol / TAB_STOP) + 1) * TAB_STOP
        cursorCol = nextTabStop.coerceAtMost(cols - 1)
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

    fun saveCursor() = synchronized(lock) {
        savedCursorRow = cursorRow
        savedCursorCol = cursorCol
        savedFg = currentFg
        savedBg = currentBg
        savedStyle = currentStyle
    }

    fun restoreCursor() = synchronized(lock) {
        cursorRow = savedCursorRow.coerceIn(0, rows - 1)
        cursorCol = savedCursorCol.coerceIn(0, cols - 1)
        currentFg = savedFg
        currentBg = savedBg
        currentStyle = savedStyle
        pendingWrap = false
        revision++
    }

    fun eraseInDisplay(mode: Int) = synchronized(lock) {
        val grid = activeGrid()
        when (mode) {
            0 -> {
                grid[cursorRow].clearRange(cursorCol, cols, currentBg)
                for (r in (cursorRow + 1) until rows) {
                    grid[r].clearRange(0, cols, currentBg)
                }
            }
            1 -> {
                for (r in 0 until cursorRow) {
                    grid[r].clearRange(0, cols, currentBg)
                }
                grid[cursorRow].clearRange(0, cursorCol + 1, currentBg)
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
        val row = activeGrid()[cursorRow]
        when (mode) {
            0 -> row.clearRange(cursorCol, cols, currentBg)
            1 -> row.clearRange(0, cursorCol + 1, currentBg)
            2 -> row.clearRange(0, cols, currentBg)
        }
        revision++
    }

    fun eraseChars(count: Int) = synchronized(lock) {
        val n = count.coerceAtLeast(1)
        activeGrid()[cursorRow].clearRange(cursorCol, (cursorCol + n).coerceAtMost(cols), currentBg)
        revision++
    }

    fun insertChars(count: Int) = synchronized(lock) {
        val n = count.coerceIn(1, cols - cursorCol)
        val row = activeGrid()[cursorRow]
        for (c in (cols - 1) downTo (cursorCol + n)) {
            row.chars[c] = row.chars[c - n]
            row.fg[c] = row.fg[c - n]
            row.bg[c] = row.bg[c - n]
            row.style[c] = row.style[c - n]
        }
        row.clearRange(cursorCol, cursorCol + n, currentBg)
        revision++
    }

    fun deleteChars(count: Int) = synchronized(lock) {
        val n = count.coerceIn(1, cols - cursorCol)
        val row = activeGrid()[cursorRow]
        for (c in cursorCol until (cols - n)) {
            row.chars[c] = row.chars[c + n]
            row.fg[c] = row.fg[c + n]
            row.bg[c] = row.bg[c + n]
            row.style[c] = row.style[c + n]
        }
        row.clearRange(cols - n, cols, currentBg)
        revision++
    }

    fun insertLines(count: Int) = synchronized(lock) {
        if (cursorRow !in scrollTop..scrollBottom) return@synchronized
        val grid = activeGrid()
        val n = count.coerceIn(1, scrollBottom - cursorRow + 1)
        for (r in scrollBottom downTo (cursorRow + n)) {
            grid[r] = grid[r - n]
        }
        for (r in cursorRow until (cursorRow + n)) {
            grid[r] = TerminalRow(cols).apply { clearRange(0, cols, currentBg) }
        }
        revision++
    }

    fun deleteLines(count: Int) = synchronized(lock) {
        if (cursorRow !in scrollTop..scrollBottom) return@synchronized
        val grid = activeGrid()
        val n = count.coerceIn(1, scrollBottom - cursorRow + 1)
        for (r in cursorRow..(scrollBottom - n)) {
            grid[r] = grid[r + n]
        }
        for (r in (scrollBottom - n + 1)..scrollBottom) {
            grid[r] = TerminalRow(cols).apply { clearRange(0, cols, currentBg) }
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

    private fun scrollUpInternal(lines: Int) {
        val grid = activeGrid()
        val regionHeight = scrollBottom - scrollTop + 1
        val count = lines.coerceIn(1, regionHeight)
        if (!useAltGrid && scrollTop == 0 && scrollBottom == rows - 1) {
            for (i in 0 until count) {
                if (maxScrollbackLines > 0) {
                    if (scrollback.size >= maxScrollbackLines) {
                        scrollback.removeFirst()
                    }
                    scrollback.addLast(grid[i])
                }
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
        val regionHeight = scrollBottom - scrollTop + 1
        val count = lines.coerceIn(1, regionHeight)
        for (r in scrollBottom downTo (scrollTop + count)) {
            grid[r] = grid[r - count]
        }
        for (r in scrollTop until (scrollTop + count)) {
            grid[r] = TerminalRow(cols).apply { clearRange(0, cols, currentBg) }
        }
    }

    fun setAlternateScreen(enabled: Boolean) = synchronized(lock) {
        if (useAltGrid == enabled) return@synchronized
        if (enabled) {
            saveCursor()
            useAltGrid = true
            altGrid = Array(rows) { TerminalRow(cols) }
            cursorRow = 0
            cursorCol = 0
            scrollTop = 0
            scrollBottom = rows - 1
            pendingWrap = false
        } else {
            useAltGrid = false
            scrollTop = 0
            scrollBottom = rows - 1
            restoreCursor()
        }
        revision++
    }

    fun resetAttributes() = synchronized(lock) {
        currentFg = TerminalColors.DEFAULT_FG
        currentBg = TerminalColors.DEFAULT_BG
        currentStyle = CellStyle.NONE
    }

    fun fullReset() = synchronized(lock) {
        useAltGrid = false
        primaryGrid = Array(rows) { TerminalRow(cols) }
        altGrid = Array(rows) { TerminalRow(cols) }
        cursorRow = 0
        cursorCol = 0
        cursorVisible = true
        applicationCursorKeys = false
        pendingWrap = false
        scrollTop = 0
        scrollBottom = rows - 1
        resetAttributes()
        revision++
    }

    fun resize(newCols: Int, newRows: Int) = synchronized(lock) {
        val targetCols = newCols.coerceAtLeast(MIN_COLS)
        val targetRows = newRows.coerceAtLeast(MIN_ROWS)
        if (targetCols == cols && targetRows == rows) return@synchronized

        primaryGrid = resizeGrid(primaryGrid, targetCols, targetRows)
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
        )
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
        const val DEFAULT_MAX_SCROLLBACK: Int = 2000
        const val MIN_COLS: Int = 10
        const val MIN_ROWS: Int = 4
        private const val TAB_STOP: Int = 8
    }
}
