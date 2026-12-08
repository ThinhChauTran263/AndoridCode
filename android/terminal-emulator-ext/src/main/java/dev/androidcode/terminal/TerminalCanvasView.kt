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

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.InputType
import android.util.AttributeSet
import android.util.TypedValue
import android.view.GestureDetector
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.OverScroller
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

/**
 * Hardware-accelerated Android [View] rendering [ExternalFdTerminalSession] with
 * Vietnamese/CJK/Emoji rendering, IME composing, smooth fling scrollback, search highlighting,
 * bracketed paste, and touch selection + copy.
 */
class TerminalCanvasView @JvmOverloads constructor(
    context: Context,
    attrs: AttributeSet? = null,
) : View(context, attrs) {

    private var session: ExternalFdTerminalSession? = null
    private var snapshot: TerminalSnapshot? = null

    var ctrlSticky: Boolean = false
    var altSticky: Boolean = false
    var onModifierConsumed: (() -> Unit)? = null
    var onSelectionCopied: ((String) -> Unit)? = null

    private var currentFontSizeSp: Float = 13.5f

    private val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.MONOSPACE
        textSize = TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_SP,
            currentFontSizeSp,
            resources.displayMetrics,
        )
        color = TerminalColors.DEFAULT_FG
    }
    private val cursorPaint = Paint().apply {
        color = TerminalColors.CURSOR_COLOR
        style = Paint.Style.FILL
    }
    private val selectionPaint = Paint().apply {
        color = TerminalColors.SELECTION_BG
        style = Paint.Style.FILL
    }
    private val searchMatchPaint = Paint().apply {
        color = TerminalColors.SEARCH_MATCH_BG
        style = Paint.Style.FILL
    }
    private val searchActivePaint = Paint().apply {
        color = TerminalColors.SEARCH_ACTIVE_BG
        style = Paint.Style.FILL
    }
    private val scrollbarPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = TerminalColors.SCROLLBAR_THUMB
        style = Paint.Style.FILL
    }

    private var charWidth: Float = 1f
    private var lineHeight: Float = 1f
    private var baselineOffset: Float = 1f

    // Scroll offset in pixels from the top of the total buffer
    private var scrollYOffset: Float = 0f
    private var autoStickToBottom: Boolean = true
    private var selection: TerminalSelection? = null
    private var isSelecting: Boolean = false

    private var searchQuery: String? = null
    private var searchMatches: List<TerminalSearchMatch> = emptyList()
    private var activeSearchMatchIndex: Int = -1

    private val glyphBuf = CharArray(2)

    private val scroller = OverScroller(context)
    private val gestureDetector = GestureDetector(
        context,
        object : GestureDetector.SimpleOnGestureListener() {
            override fun onDown(e: MotionEvent): Boolean {
                scroller.forceFinished(true)
                return true
            }

            override fun onSingleTapUp(e: MotionEvent): Boolean {
                if (selection != null) {
                    selection = null
                    isSelecting = false
                    invalidate()
                }
                requestFocus()
                showSoftKeyboard()
                return true
            }

            override fun onLongPress(e: MotionEvent) {
                parent?.requestDisallowInterceptTouchEvent(true)
                val (line, col) = touchToCell(e.x, e.y)
                selection = TerminalSelection(line, col, line, col)
                isSelecting = true
                invalidate()
            }

            override fun onScroll(
                e1: MotionEvent?,
                e2: MotionEvent,
                distanceX: Float,
                distanceY: Float,
            ): Boolean {
                parent?.requestDisallowInterceptTouchEvent(true)
                if (isSelecting) {
                    updateSelectionEndpoint(e2.x, e2.y)
                    return true
                }
                scrollByPixels(distanceY)
                return true
            }

            override fun onFling(
                e1: MotionEvent?,
                e2: MotionEvent,
                velocityX: Float,
                velocityY: Float,
            ): Boolean {
                if (isSelecting) return false
                val maxScroll = maxScrollPixels().toInt()
                scroller.fling(
                    0,
                    scrollYOffset.toInt(),
                    0,
                    (-velocityY).toInt(),
                    0,
                    0,
                    0,
                    maxScroll,
                )
                postInvalidateOnAnimation()
                return true
            }
        },
    )

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        setBackgroundColor(TerminalColors.DEFAULT_BG)
        recomputeFontMetrics()
    }

    fun attachSession(newSession: ExternalFdTerminalSession?) {
        // Avoid resetting scrollback position or active text selection when Compose recomposes
        // with the exact same session instance.
        if (session === newSession) {
            refreshFromSession()
            return
        }
        session = newSession
        selection = null
        isSelecting = false
        autoStickToBottom = true
        searchMatches = emptyList()
        activeSearchMatchIndex = -1
        refreshFromSession()
        notifyGridSize()
    }

    fun refreshFromSession() {
        val current = session ?: return
        snapshot = current.snapshot()
        val q = searchQuery
        if (!q.isNullOrEmpty()) {
            searchMatches = current.findMatches(q)
            if (activeSearchMatchIndex >= searchMatches.size) {
                activeSearchMatchIndex = if (searchMatches.isEmpty()) -1 else 0
            }
        }
        if (autoStickToBottom) {
            scrollYOffset = maxScrollPixels()
        } else {
            scrollYOffset = scrollYOffset.coerceIn(0f, maxScrollPixels())
        }
        postInvalidateOnAnimation()
    }

    fun scrollToBottom() {
        scroller.forceFinished(true)
        autoStickToBottom = true
        scrollYOffset = maxScrollPixels()
        postInvalidateOnAnimation()
    }

    fun isScrolledToBottom(): Boolean = autoStickToBottom || (maxScrollPixels() - scrollYOffset) <= lineHeight * 0.5f

    fun scrollToLine(lineIndex: Int) {
        val snap = snapshot ?: return
        if (snap.totalLines == 0) return
        scroller.forceFinished(true)
        val clampedLine = lineIndex.coerceIn(0, snap.totalLines - 1)
        val viewportHeight = (height - paddingTop - paddingBottom).coerceAtLeast(0).toFloat()
        val targetY = (clampedLine * lineHeight) - (viewportHeight * 0.35f)
        val maxScroll = maxScrollPixels()
        scrollYOffset = targetY.coerceIn(0f, maxScroll)
        autoStickToBottom = (maxScroll - scrollYOffset) <= lineHeight * 0.5f
        postInvalidateOnAnimation()
    }

    @JvmOverloads
    fun extractPlainText(includeScrollback: Boolean = true): String =
        session?.extractPlainText(includeScrollback).orEmpty()

    @JvmOverloads
    fun findMatches(query: String, ignoreCase: Boolean = true): List<TerminalSearchMatch> =
        session?.findMatches(query, ignoreCase).orEmpty()

    @JvmOverloads
    fun setSearchQuery(query: String?, activeMatchIndex: Int = 0): List<TerminalSearchMatch> {
        searchQuery = query?.takeIf { it.isNotEmpty() }
        val q = searchQuery
        if (q == null) {
            searchMatches = emptyList()
            activeSearchMatchIndex = -1
            invalidate()
            return emptyList()
        }
        searchMatches = session?.findMatches(q).orEmpty()
        if (searchMatches.isNotEmpty()) {
            activeSearchMatchIndex = activeMatchIndex.coerceIn(0, searchMatches.lastIndex)
            scrollToLine(searchMatches[activeSearchMatchIndex].lineIndex)
        } else {
            activeSearchMatchIndex = -1
        }
        invalidate()
        return searchMatches
    }

    fun clearSearchHighlight() {
        searchQuery = null
        searchMatches = emptyList()
        activeSearchMatchIndex = -1
        invalidate()
    }

    fun copyActiveSelectionToClipboard(): String? {
        val activeSel = selection ?: return null
        val text = session?.copySelection(activeSel).orEmpty()
        if (text.isNotEmpty()) {
            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            clipboard?.setPrimaryClip(ClipData.newPlainText("terminal", text))
            onSelectionCopied?.invoke(text)
        }
        selection = null
        isSelecting = false
        invalidate()
        return text.ifEmpty { null }
    }

    fun copyVisibleScreenToClipboard(): String {
        val snap = snapshot ?: return ""
        val startLine = snap.scrollbackSize
        val endLine = (snap.totalLines - 1).coerceAtLeast(startLine)
        val text = session?.copySelection(
            TerminalSelection(startLine, 0, endLine, (snap.cols - 1).coerceAtLeast(0)),
        ).orEmpty()
        if (text.isNotEmpty()) {
            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            clipboard?.setPrimaryClip(ClipData.newPlainText("terminal", text))
            onSelectionCopied?.invoke(text)
        }
        return text
    }

    fun copyAllOutputToClipboard(): String {
        val text = extractPlainText(includeScrollback = true)
        if (text.isNotEmpty()) {
            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            clipboard?.setPrimaryClip(ClipData.newPlainText("terminal", text))
            onSelectionCopied?.invoke(text)
        }
        return text
    }

    fun pasteFromClipboard(): Boolean {
        val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            ?: return false
        val item = clipboard.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0) ?: return false
        val text = item.coerceToText(context)?.toString().orEmpty()
        if (text.isEmpty()) return false
        session?.pasteText(text)
        return true
    }

    fun getFontSizeSp(): Float = currentFontSizeSp

    fun setFontSizeSp(sp: Float) {
        val clamped = sp.coerceIn(9f, 24f)
        if (clamped == currentFontSizeSp && charWidth > 1f) return
        currentFontSizeSp = clamped
        textPaint.textSize = TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_SP,
            clamped,
            resources.displayMetrics,
        )
        recomputeFontMetrics()
        notifyGridSize()
        invalidate()
    }

    private fun resetTextPaintStyle() {
        textPaint.isFakeBoldText = false
        textPaint.textSkewX = 0f
        textPaint.isUnderlineText = false
        textPaint.isStrikeThruText = false
    }

    private fun recomputeFontMetrics() {
        resetTextPaintStyle()
        charWidth = max(textPaint.measureText("M"), 1f)
        val fm = textPaint.fontMetrics
        lineHeight = max(fm.descent - fm.ascent + fm.leading + 2f, 1f)
        baselineOffset = -fm.ascent + 1f
    }

    private fun notifyGridSize() {
        val usableW = (width - paddingLeft - paddingRight).coerceAtLeast(0)
        val usableH = (height - paddingTop - paddingBottom).coerceAtLeast(0)
        if (usableW <= 0 || usableH <= 0) return
        val cols = floor(usableW / charWidth).toInt().coerceAtLeast(TerminalScreenBuffer.MIN_COLS)
        val rows = floor(usableH / lineHeight).toInt().coerceAtLeast(TerminalScreenBuffer.MIN_ROWS)
        session?.resize(cols, rows)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        notifyGridSize()
        refreshFromSession()
    }

    private fun maxScrollPixels(): Float {
        val snap = snapshot ?: return 0f
        val contentHeight = snap.totalLines * lineHeight
        val viewportHeight = (height - paddingTop - paddingBottom).coerceAtLeast(0).toFloat()
        return max(0f, contentHeight - viewportHeight)
    }

    private fun scrollByPixels(dy: Float) {
        val maxScroll = maxScrollPixels()
        scrollYOffset = (scrollYOffset + dy).coerceIn(0f, maxScroll)
        autoStickToBottom = (maxScroll - scrollYOffset) <= lineHeight * 0.5f
        invalidate()
    }

    private fun touchToCell(x: Float, y: Float): Pair<Int, Int> {
        val snap = snapshot ?: return 0 to 0
        val col = floor(((x - paddingLeft) / charWidth).coerceAtLeast(0f))
            .toInt()
            .coerceIn(0, (snap.cols - 1).coerceAtLeast(0))
        val line = floor(((y - paddingTop + scrollYOffset) / lineHeight).coerceAtLeast(0f))
            .toInt()
            .coerceIn(0, (snap.totalLines - 1).coerceAtLeast(0))
        return line to col
    }

    private fun updateSelectionEndpoint(x: Float, y: Float) {
        val current = selection ?: return
        val (line, col) = touchToCell(x, y)
        selection = current.copy(endLine = line, endCol = col)
        invalidate()
    }

    override fun computeScroll() {
        if (scroller.computeScrollOffset()) {
            val maxScroll = maxScrollPixels()
            scrollYOffset = scroller.currY.toFloat().coerceIn(0f, maxScroll)
            autoStickToBottom = (maxScroll - scrollYOffset) <= lineHeight * 0.5f
            postInvalidateOnAnimation()
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (isSelecting && event.actionMasked == MotionEvent.ACTION_MOVE) {
            parent?.requestDisallowInterceptTouchEvent(true)
            updateSelectionEndpoint(event.x, event.y)
            return true
        }
        if (isSelecting && (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL)) {
            isSelecting = false
            copyActiveSelectionToClipboard()
            return true
        }
        return gestureDetector.onTouchEvent(event) || super.onTouchEvent(event)
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val snap = snapshot ?: return
        if (snap.totalLines <= 0) return

        val padL = paddingLeft.toFloat()
        val padT = paddingTop.toFloat()
        val viewportHeight = (height - paddingTop - paddingBottom).coerceAtLeast(1)
        val visibleRows = floor(viewportHeight / lineHeight).toInt() + 2
        val firstLine = floor(scrollYOffset / lineHeight).toInt().coerceIn(0, snap.totalLines - 1)
        val lastLine = min(snap.totalLines - 1, firstLine + visibleRows)
        val normSel = selection?.normalized()

        for (lineIdx in firstLine..lastLine) {
            val row = snap.lines[lineIdx]
            val top = padT + (lineIdx * lineHeight) - scrollYOffset
            val baseline = top + baselineOffset

            for (col in 0 until row.cols) {
                val style = row.style[col]
                if ((style and CellStyle.WIDE_CONTINUATION) != 0) continue

                val isWide = (style and CellStyle.WIDE_LEAD) != 0
                val cellWidth = if (isWide) charWidth * 2f else charWidth
                val left = padL + col * charWidth
                val inverse = (style and CellStyle.INVERSE) != 0
                val rawFg = if (inverse) row.bg[col] else row.fg[col]
                val rawBg = if (inverse) row.fg[col] else row.bg[col]

                if (rawBg != TerminalColors.DEFAULT_BG) {
                    bgPaint.color = rawBg
                    canvas.drawRect(left, top, left + cellWidth + 0.5f, top + lineHeight, bgPaint)
                }

                if (searchMatches.isNotEmpty()) {
                    val matchState = matchHighlightState(lineIdx, col)
                    if (matchState == 2) {
                        canvas.drawRect(left, top, left + cellWidth + 0.5f, top + lineHeight, searchActivePaint)
                    } else if (matchState == 1) {
                        canvas.drawRect(left, top, left + cellWidth + 0.5f, top + lineHeight, searchMatchPaint)
                    }
                }

                if (normSel != null && isSelected(normSel, lineIdx, col)) {
                    canvas.drawRect(left, top, left + cellWidth + 0.5f, top + lineHeight, selectionPaint)
                }

                if ((style and CellStyle.HIDDEN) != 0) continue

                val cp = row.chars[col]
                if (cp != ' '.code && cp != 0) {
                    val fgColor = if ((style and CellStyle.DIM) != 0) {
                        TerminalColors.dimColor(rawFg)
                    } else {
                        rawFg
                    }
                    textPaint.color = fgColor
                    textPaint.isFakeBoldText = (style and CellStyle.BOLD) != 0
                    textPaint.textSkewX = if ((style and CellStyle.ITALIC) != 0) -0.2f else 0f
                    textPaint.isUnderlineText = (style and CellStyle.UNDERLINE) != 0
                    textPaint.isStrikeThruText = (style and CellStyle.STRIKETHROUGH) != 0

                    val combining = row.getCombining(col)
                    if (combining == null) {
                        val len = Character.toChars(cp, glyphBuf, 0)
                        canvas.drawText(glyphBuf, 0, len, left, baseline, textPaint)
                    } else {
                        val cluster = StringBuilder(4).appendCodePoint(cp).append(combining).toString()
                        canvas.drawText(cluster, left, baseline, textPaint)
                    }
                }
            }
        }

        resetTextPaintStyle()

        // Draw active cursor
        if (snap.cursorVisible) {
            val cursorLine = snap.scrollbackSize + snap.cursorRow
            if (cursorLine in firstLine..lastLine) {
                val left = padL + snap.cursorCol * charWidth
                val top = padT + (cursorLine * lineHeight) - scrollYOffset
                cursorPaint.alpha = 180
                canvas.drawRect(left, top, left + charWidth, top + lineHeight, cursorPaint)
            }
        }

        // Draw subtle right-edge scrollbar thumb when scrolled up in deep scrollback
        val maxScroll = maxScrollPixels()
        if (maxScroll > lineHeight && !autoStickToBottom) {
            val contentHeight = snap.totalLines * lineHeight
            val thumbH = max(28f, (viewportHeight.toFloat() / contentHeight) * viewportHeight)
            val progress = (scrollYOffset / maxScroll).coerceIn(0f, 1f)
            val thumbTop = padT + progress * (viewportHeight - thumbH)
            val thumbWidth = 5f
            val right = width - 4f
            canvas.drawRoundRect(
                right - thumbWidth,
                thumbTop,
                right,
                thumbTop + thumbH,
                3f,
                3f,
                scrollbarPaint,
            )
        }
    }

    private fun matchHighlightState(line: Int, col: Int): Int {
        var found = 0
        for (idx in searchMatches.indices) {
            val m = searchMatches[idx]
            if (m.lineIndex == line && col in m.startCol..m.endCol) {
                if (idx == activeSearchMatchIndex) return 2
                found = 1
            }
        }
        return found
    }

    private fun isSelected(sel: TerminalSelection, line: Int, col: Int): Boolean {
        if (line < sel.startLine || line > sel.endLine) return false
        if (line == sel.startLine && col < sel.startCol) return false
        if (line == sel.endLine && col > sel.endCol) return false
        return true
    }

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
            InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_ACTION_NONE
        return TerminalInputConnection(this)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        val currentSession = session ?: return super.onKeyDown(keyCode, event)
        val ctrl = ctrlSticky || event.isCtrlPressed
        val alt = altSticky || event.isAltPressed

        when (keyCode) {
            KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.ENTER, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_DEL -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.BACKSPACE, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_FORWARD_DEL -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.DELETE, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_INSERT -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.INSERT, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_TAB -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.TAB, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_ESCAPE -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.ESC, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_DPAD_UP -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.UP, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_DPAD_DOWN -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.DOWN, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_DPAD_LEFT -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.LEFT, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_DPAD_RIGHT -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.RIGHT, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_MOVE_HOME -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.HOME, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_MOVE_END -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.END, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_PAGE_UP -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.PAGE_UP, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
            KeyEvent.KEYCODE_PAGE_DOWN -> {
                currentSession.sendSpecialKey(TerminalSpecialKey.PAGE_DOWN, ctrl, alt)
                consumeStickyModifiers()
                return true
            }
        }

        // Physical keyboards often report unicodeChar == 0 when Ctrl/Alt is held;
        // fall back to unmodified key character so Ctrl+C / Ctrl+D / Ctrl+L / Alt+B work.
        val unicode = if (event.unicodeChar != 0) {
            event.unicodeChar
        } else if (ctrl || alt) {
            event.getUnicodeChar(0)
        } else {
            0
        }
        if (unicode != 0) {
            val ch = unicode.toChar()
            if (ctrl || alt) {
                currentSession.sendModifiedChar(ch, ctrl, alt)
                consumeStickyModifiers()
            } else {
                currentSession.writeText(ch.toString())
            }
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    internal fun handleImeCommitText(text: CharSequence) {
        val currentSession = session ?: return
        val str = text.toString()
        if (str.isEmpty()) return
        if ((ctrlSticky || altSticky) && str.length == 1) {
            currentSession.sendModifiedChar(str[0], ctrlSticky, altSticky)
            consumeStickyModifiers()
        } else {
            currentSession.writeText(str)
        }
    }

    internal fun handleImeBackspace(count: Int) {
        val currentSession = session ?: return
        repeat(count.coerceAtLeast(1)) {
            currentSession.sendSpecialKey(TerminalSpecialKey.BACKSPACE)
        }
    }

    private fun consumeStickyModifiers() {
        if (ctrlSticky || altSticky) {
            ctrlSticky = false
            altSticky = false
            onModifierConsumed?.invoke()
        }
    }

    private fun showSoftKeyboard() {
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        imm?.showSoftInput(this, InputMethodManager.SHOW_IMPLICIT)
    }

    private class TerminalInputConnection(
        private val target: TerminalCanvasView,
    ) : BaseInputConnection(target, false) {

        private var lastComposingCodePoints: Int = 0

        override fun setComposingText(text: CharSequence, newCursorPosition: Int): Boolean {
            if (lastComposingCodePoints > 0) {
                target.handleImeBackspace(lastComposingCodePoints)
            }
            val str = text.toString()
            if (str.isNotEmpty()) {
                target.handleImeCommitText(str)
            }
            lastComposingCodePoints = str.codePointCount(0, str.length)
            return true
        }

        override fun finishComposingText(): Boolean {
            lastComposingCodePoints = 0
            return true
        }

        override fun commitText(text: CharSequence, newCursorPosition: Int): Boolean {
            if (lastComposingCodePoints > 0) {
                target.handleImeBackspace(lastComposingCodePoints)
                lastComposingCodePoints = 0
            }
            target.handleImeCommitText(text)
            return true
        }

        override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
            if (lastComposingCodePoints > 0) {
                target.handleImeBackspace(lastComposingCodePoints)
                lastComposingCodePoints = 0
            }
            if (beforeLength > 0) {
                target.handleImeBackspace(beforeLength)
            }
            return true
        }

        override fun sendKeyEvent(event: KeyEvent): Boolean {
            if (event.action == KeyEvent.ACTION_DOWN) {
                return target.onKeyDown(event.keyCode, event)
            }
            return true
        }
    }
}
