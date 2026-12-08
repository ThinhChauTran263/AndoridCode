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
 * Streaming VT100 / xterm / ANSI-256 / 24-bit TrueColor parser with incremental UTF-8 decoding.
 */
class AnsiParser(
    private val buffer: TerminalScreenBuffer,
    private val onTitleChanged: ((String) -> Unit)? = null,
    private val onReplyBytes: ((ByteArray) -> Unit)? = null,
) {
    private enum class State {
        GROUND,
        ESCAPE,
        ESCAPE_INTERMEDIATE,
        CSI_ENTRY,
        CSI_PARAM,
        OSC_STRING,
        OSC_ESCAPE,
    }

    private var state: State = State.GROUND
    private val csiBuffer = StringBuilder(32)
    private val oscBuffer = StringBuilder(128)
    private var csiPrivatePrefix: Char = '\u0000'

    // Incremental UTF-8 decoder state
    private var utf8Remaining: Int = 0
    private var utf8CodePoint: Int = 0
    private var utf8MinCodePoint: Int = 0

    fun feed(bytes: ByteArray, offset: Int = 0, length: Int = bytes.size - offset) {
        val end = (offset + length).coerceAtMost(bytes.size)
        for (i in offset until end) {
            processByte(bytes[i].toInt() and 0xFF)
        }
    }

    fun feedString(text: String) {
        feed(text.toByteArray(Charsets.UTF_8))
    }

    private fun processByte(b: Int) {
        if (utf8Remaining > 0) {
            if ((b and 0xC0) == 0x80) {
                utf8CodePoint = (utf8CodePoint shl 6) or (b and 0x3F)
                utf8Remaining--
                if (utf8Remaining == 0) {
                    val cp = if (utf8CodePoint in utf8MinCodePoint..0x10FFFF) {
                        utf8CodePoint
                    } else {
                        REPLACEMENT_CHAR
                    }
                    processCodePoint(cp)
                }
                return
            } else {
                // Broken UTF-8 sequence: emit replacement and reprocess current byte
                utf8Remaining = 0
                processCodePoint(REPLACEMENT_CHAR)
            }
        }

        if (b < 0x80) {
            processCodePoint(b)
            return
        }

        when {
            (b and 0xE0) == 0xC0 -> {
                utf8CodePoint = b and 0x1F
                utf8Remaining = 1
                utf8MinCodePoint = 0x80
            }
            (b and 0xF0) == 0xE0 -> {
                utf8CodePoint = b and 0x0F
                utf8Remaining = 2
                utf8MinCodePoint = 0x800
            }
            (b and 0xF8) == 0xF0 -> {
                utf8CodePoint = b and 0x07
                utf8Remaining = 3
                utf8MinCodePoint = 0x10000
            }
            else -> processCodePoint(REPLACEMENT_CHAR)
        }
    }

    private fun processCodePoint(cp: Int) {
        when (state) {
            State.GROUND -> handleGround(cp)
            State.ESCAPE -> handleEscape(cp)
            State.ESCAPE_INTERMEDIATE -> handleEscapeIntermediate(cp)
            State.CSI_ENTRY -> handleCsiEntry(cp)
            State.CSI_PARAM -> handleCsiParam(cp)
            State.OSC_STRING -> handleOscString(cp)
            State.OSC_ESCAPE -> handleOscEscape(cp)
        }
    }

    private fun handleGround(cp: Int) {
        when (cp) {
            0x1B -> state = State.ESCAPE
            0x0D -> buffer.carriageReturn()
            0x0A, 0x0B, 0x0C -> buffer.lineFeed()
            0x08 -> buffer.backspace()
            0x09 -> buffer.tab()
            0x07, 0x00 -> Unit // BEL / NUL ignored visually
            else -> {
                if (cp >= 0x20) {
                    buffer.putChar(cp)
                }
            }
        }
    }

    private fun handleEscape(cp: Int) {
        when (cp) {
            '['.code -> {
                csiBuffer.setLength(0)
                csiPrivatePrefix = '\u0000'
                state = State.CSI_ENTRY
            }
            ']'.code -> {
                oscBuffer.setLength(0)
                state = State.OSC_STRING
            }
            '7'.code -> {
                buffer.saveCursor()
                state = State.GROUND
            }
            '8'.code -> {
                buffer.restoreCursor()
                state = State.GROUND
            }
            'D'.code -> {
                buffer.lineFeed()
                state = State.GROUND
            }
            'M'.code -> {
                buffer.reverseIndex()
                state = State.GROUND
            }
            'E'.code -> {
                buffer.carriageReturn()
                buffer.lineFeed()
                state = State.GROUND
            }
            'c'.code -> {
                buffer.fullReset()
                state = State.GROUND
            }
            '('.code, ')'.code, '*'.code, '+'.code, '#'.code -> {
                state = State.ESCAPE_INTERMEDIATE
            }
            else -> state = State.GROUND
        }
    }

    private fun handleEscapeIntermediate(cp: Int) {
        if (cp in 0x30..0x7E) {
            state = State.GROUND
        }
    }

    private fun handleCsiEntry(cp: Int) {
        when {
            cp == '?'.code || cp == '>'.code || cp == '<'.code || cp == '='.code -> {
                csiPrivatePrefix = cp.toChar()
                state = State.CSI_PARAM
            }
            cp in '0'.code..'9'.code || cp == ';'.code || cp == ':'.code -> {
                csiBuffer.append(cp.toChar())
                state = State.CSI_PARAM
            }
            cp in 0x40..0x7E -> {
                executeCsi(cp.toChar())
                state = State.GROUND
            }
            cp == 0x1B -> state = State.ESCAPE
            else -> state = State.CSI_PARAM
        }
    }

    private fun handleCsiParam(cp: Int) {
        when {
            cp in '0'.code..'9'.code || cp == ';'.code || cp == ':'.code -> {
                if (csiBuffer.length < MAX_CSI_LENGTH) {
                    csiBuffer.append(cp.toChar())
                }
            }
            cp in 0x20..0x2F -> Unit // intermediate byte
            cp in 0x40..0x7E -> {
                executeCsi(cp.toChar())
                state = State.GROUND
            }
            cp == 0x1B -> state = State.ESCAPE
            else -> state = State.GROUND
        }
    }

    private fun handleOscString(cp: Int) {
        when (cp) {
            0x07 -> {
                executeOsc(oscBuffer.toString())
                state = State.GROUND
            }
            0x1B -> state = State.OSC_ESCAPE
            else -> {
                if (oscBuffer.length < MAX_OSC_LENGTH) {
                    oscBuffer.appendCodePoint(cp)
                }
            }
        }
    }

    private fun handleOscEscape(cp: Int) {
        if (cp == '\\'.code) {
            executeOsc(oscBuffer.toString())
        }
        state = State.GROUND
    }

    private fun executeOsc(payload: String) {
        val sep = payload.indexOf(';')
        if (sep <= 0) return
        val code = payload.substring(0, sep)
        val value = payload.substring(sep + 1)
        if (code == "0" || code == "2") {
            buffer.setTitle(value)
            onTitleChanged?.invoke(value)
        }
    }

    private fun parseParams(): List<Int> {
        if (csiBuffer.isEmpty()) return emptyList()
        return csiBuffer.toString().split(';').map { token ->
            token.toIntOrNull() ?: 0
        }
    }

    private fun paramOr(params: List<Int>, index: Int, defaultVal: Int): Int {
        val v = params.getOrNull(index) ?: return defaultVal
        return if (v == 0) defaultVal else v
    }

    private fun executeCsi(command: Char) {
        val params = parseParams()
        if (csiPrivatePrefix == '?') {
            executeDecPrivateMode(command, params)
            return
        }

        when (command) {
            'A' -> buffer.moveCursorRelative(-paramOr(params, 0, 1), 0)
            'B' -> buffer.moveCursorRelative(paramOr(params, 0, 1), 0)
            'C' -> buffer.moveCursorRelative(0, paramOr(params, 0, 1))
            'D' -> buffer.moveCursorRelative(0, -paramOr(params, 0, 1))
            'E' -> {
                buffer.moveCursorRelative(paramOr(params, 0, 1), 0)
                buffer.setCursorColumn(0)
            }
            'F' -> {
                buffer.moveCursorRelative(-paramOr(params, 0, 1), 0)
                buffer.setCursorColumn(0)
            }
            'G' -> buffer.setCursorColumn(paramOr(params, 0, 1) - 1)
            'd' -> buffer.setCursorRow(paramOr(params, 0, 1) - 1)
            'H', 'f' -> {
                val row = paramOr(params, 0, 1) - 1
                val col = paramOr(params, 1, 1) - 1
                buffer.setCursorPosition(row, col)
            }
            'J' -> buffer.eraseInDisplay(params.getOrNull(0) ?: 0)
            'K' -> buffer.eraseInLine(params.getOrNull(0) ?: 0)
            'X' -> buffer.eraseChars(paramOr(params, 0, 1))
            '@' -> buffer.insertChars(paramOr(params, 0, 1))
            'P' -> buffer.deleteChars(paramOr(params, 0, 1))
            'L' -> buffer.insertLines(paramOr(params, 0, 1))
            'M' -> buffer.deleteLines(paramOr(params, 0, 1))
            'S' -> buffer.scrollUp(paramOr(params, 0, 1))
            'T' -> buffer.scrollDown(paramOr(params, 0, 1))
            'r' -> {
                val top = paramOr(params, 0, 1) - 1
                val bottom = paramOr(params, 1, buffer.rows) - 1
                buffer.setScrollRegion(top, bottom)
            }
            's' -> buffer.saveCursor()
            'u' -> buffer.restoreCursor()
            'm' -> applySgr(params)
            'n' -> {
                if ((params.getOrNull(0) ?: 0) == 6) {
                    val reply = "\u001B[${buffer.cursorRow + 1};${buffer.cursorCol + 1}R"
                    onReplyBytes?.invoke(reply.toByteArray(Charsets.US_ASCII))
                }
            }
        }
    }

    private fun executeDecPrivateMode(command: Char, params: List<Int>) {
        val enable = when (command) {
            'h' -> true
            'l' -> false
            else -> return
        }
        for (mode in params) {
            when (mode) {
                1 -> buffer.setApplicationCursorKeys(enable)
                25 -> buffer.setCursorVisible(enable)
                47, 1047, 1049 -> buffer.setAlternateScreen(enable)
            }
        }
    }

    private fun applySgr(params: List<Int>) {
        if (params.isEmpty()) {
            buffer.resetAttributes()
            return
        }
        var i = 0
        buffer.withLock {
            while (i < params.size) {
                when (val code = params[i]) {
                    0 -> {
                        buffer.currentFg = TerminalColors.DEFAULT_FG
                        buffer.currentBg = TerminalColors.DEFAULT_BG
                        buffer.currentStyle = CellStyle.NONE
                    }
                    1 -> buffer.currentStyle = buffer.currentStyle or CellStyle.BOLD
                    2 -> buffer.currentStyle = buffer.currentStyle or CellStyle.DIM
                    3 -> buffer.currentStyle = buffer.currentStyle or CellStyle.ITALIC
                    4 -> buffer.currentStyle = buffer.currentStyle or CellStyle.UNDERLINE
                    7 -> buffer.currentStyle = buffer.currentStyle or CellStyle.INVERSE
                    9 -> buffer.currentStyle = buffer.currentStyle or CellStyle.STRIKETHROUGH
                    22 -> buffer.currentStyle = buffer.currentStyle and (CellStyle.BOLD or CellStyle.DIM).inv()
                    23 -> buffer.currentStyle = buffer.currentStyle and CellStyle.ITALIC.inv()
                    24 -> buffer.currentStyle = buffer.currentStyle and CellStyle.UNDERLINE.inv()
                    27 -> buffer.currentStyle = buffer.currentStyle and CellStyle.INVERSE.inv()
                    29 -> buffer.currentStyle = buffer.currentStyle and CellStyle.STRIKETHROUGH.inv()
                    in 30..37 -> buffer.currentFg = TerminalColors.colorFromAnsi256(code - 30)
                    39 -> buffer.currentFg = TerminalColors.DEFAULT_FG
                    in 40..47 -> buffer.currentBg = TerminalColors.colorFromAnsi256(code - 40)
                    49 -> buffer.currentBg = TerminalColors.DEFAULT_BG
                    in 90..97 -> buffer.currentFg = TerminalColors.colorFromAnsi256(code - 90 + 8)
                    in 100..107 -> buffer.currentBg = TerminalColors.colorFromAnsi256(code - 100 + 8)
                    38, 48 -> {
                        val isFg = code == 38
                        val sub = params.getOrNull(i + 1)
                        if (sub == 5 && i + 2 < params.size) {
                            val color = TerminalColors.colorFromAnsi256(params[i + 2])
                            if (isFg) buffer.currentFg = color else buffer.currentBg = color
                            i += 2
                        } else if (sub == 2 && i + 4 < params.size) {
                            val color = TerminalColors.rgb(params[i + 2], params[i + 3], params[i + 4])
                            if (isFg) buffer.currentFg = color else buffer.currentBg = color
                            i += 4
                        }
                    }
                }
                i++
            }
            buffer.markDirty()
        }
    }

    companion object {
        private const val REPLACEMENT_CHAR: Int = 0xFFFD
        private const val MAX_CSI_LENGTH: Int = 128
        private const val MAX_OSC_LENGTH: Int = 1024
    }
}
