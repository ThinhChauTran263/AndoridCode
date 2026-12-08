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
 * Streaming VT100 / xterm / ANSI-256 / 24-bit TrueColor parser with incremental UTF-8 decoding,
 * colon & semicolon SGR sub-parameter parsing, alternate screen isolation, bracketed paste,
 * and DCS/APC/PM string containment.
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
        STRING_SKIP,
        STRING_SKIP_ESCAPE,
    }

    private var state: State = State.GROUND
    private val csiBuffer = StringBuilder(32)
    private val oscBuffer = StringBuilder(128)
    private var csiPrivatePrefix: Char = '\u0000'
    private var stringSkipCount: Int = 0

    // Incremental UTF-8 decoder state
    private var utf8Remaining: Int = 0
    private var utf8CodePoint: Int = 0
    private var utf8MinCodePoint: Int = 0

    fun feed(bytes: ByteArray, offset: Int = 0, length: Int = bytes.size - offset) {
        if (bytes.isEmpty() || length <= 0 || offset < 0 || offset >= bytes.size) return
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
                    val cp = if (utf8CodePoint in utf8MinCodePoint..0x10FFFF &&
                        utf8CodePoint !in 0xD800..0xDFFF
                    ) {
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
        // CAN (0x18) / SUB (0x1A) immediately cancel any active escape sequence per VT100 spec
        if (cp == 0x18 || cp == 0x1A) {
            state = State.GROUND
            return
        }
        when (state) {
            State.GROUND -> handleGround(cp)
            State.ESCAPE -> handleEscape(cp)
            State.ESCAPE_INTERMEDIATE -> handleEscapeIntermediate(cp)
            State.CSI_ENTRY -> handleCsiEntry(cp)
            State.CSI_PARAM -> handleCsiParam(cp)
            State.OSC_STRING -> handleOscString(cp)
            State.OSC_ESCAPE -> handleOscEscape(cp)
            State.STRING_SKIP -> handleStringSkip(cp)
            State.STRING_SKIP_ESCAPE -> handleStringSkipEscape(cp)
        }
    }

    private fun executeC0(cp: Int): Boolean {
        return when (cp) {
            0x0D -> {
                buffer.carriageReturn()
                true
            }
            0x0A, 0x0B, 0x0C -> {
                buffer.lineFeed()
                true
            }
            0x08 -> {
                buffer.backspace()
                true
            }
            0x09 -> {
                buffer.tab()
                true
            }
            0x07, 0x00, 0x0E, 0x0F -> true // BEL / NUL / SO / SI ignored visually
            else -> false
        }
    }

    private fun handleGround(cp: Int) {
        if (cp == 0x1B) {
            state = State.ESCAPE
            return
        }
        if (executeC0(cp)) return
        // Reject DEL (0x7F) and C1 control range (0x80..0x9F) from polluting the screen grid
        if (cp >= 0x20 && cp != 0x7F && cp !in 0x80..0x9F) {
            buffer.putChar(cp)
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
            'P'.code, 'X'.code, '^'.code, '_'.code -> {
                // DCS / SOS / PM / APC strings terminated by ST (ESC \) or BEL
                stringSkipCount = 0
                state = State.STRING_SKIP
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
            '='.code, '>'.code -> {
                // DECKPAM / DECKPNM keypad modes accepted cleanly
                state = State.GROUND
            }
            0x1B -> state = State.ESCAPE
            else -> {
                executeC0(cp)
                state = State.GROUND
            }
        }
    }

    private fun handleEscapeIntermediate(cp: Int) {
        if (cp == 0x1B) {
            state = State.ESCAPE
        } else if (cp in 0x30..0x7E) {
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
            cp in 0x20..0x2F -> state = State.CSI_PARAM
            cp in 0x40..0x7E -> {
                executeCsi(cp.toChar())
                state = State.GROUND
            }
            cp == 0x1B -> state = State.ESCAPE
            cp == 0x7F -> Unit
            executeC0(cp) -> Unit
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
            cp in 0x20..0x2F -> Unit // intermediate byte (e.g. DECSCUSR `CSI 2 SP q`)
            cp in 0x40..0x7E -> {
                executeCsi(cp.toChar())
                state = State.GROUND
            }
            cp == 0x1B -> state = State.ESCAPE
            cp == 0x7F -> Unit
            executeC0(cp) -> Unit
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

    private fun handleStringSkip(cp: Int) {
        when (cp) {
            0x07 -> state = State.GROUND
            0x1B -> state = State.STRING_SKIP_ESCAPE
            else -> {
                stringSkipCount++
                if (stringSkipCount >= MAX_STRING_SKIP_LENGTH) {
                    state = State.GROUND
                }
            }
        }
    }

    private fun handleStringSkipEscape(cp: Int) {
        if (cp == '\\'.code) {
            state = State.GROUND
        } else if (cp != 0x1B) {
            state = State.STRING_SKIP
        }
    }

    private fun executeOsc(payload: String) {
        val sep = payload.indexOf(';')
        if (sep <= 0) return
        val code = payload.substring(0, sep)
        val value = payload.substring(sep + 1)
        if (code == "0" || code == "1" || code == "2") {
            buffer.setTitle(value)
            onTitleChanged?.invoke(value)
        }
    }

    private fun parseRawTokens(): List<String> {
        if (csiBuffer.isEmpty()) return emptyList()
        return csiBuffer.toString().split(';')
    }

    private fun parseParams(): List<Int> {
        if (csiBuffer.isEmpty()) return emptyList()
        return parseRawTokens().map { token ->
            val colonIdx = token.indexOf(':')
            val primary = if (colonIdx >= 0) token.substring(0, colonIdx) else token
            primary.toIntOrNull() ?: 0
        }
    }

    private fun paramOr(params: List<Int>, index: Int, defaultVal: Int): Int {
        val v = params.getOrNull(index) ?: return defaultVal
        return if (v == 0) defaultVal else v
    }

    private fun executeCsi(command: Char) {
        if (command == 'm' && csiPrivatePrefix == '\u0000') {
            applySgrTokens(parseRawTokens())
            return
        }

        val params = parseParams()
        if (csiPrivatePrefix == '?') {
            executeDecPrivateMode(command, params)
            return
        }
        if (csiPrivatePrefix == '>') {
            if (command == 'c') {
                // Secondary DA (xterm compatible)
                onReplyBytes?.invoke("\u001B[>0;276;0c".toByteArray(Charsets.US_ASCII))
            }
            return
        }
        if (csiPrivatePrefix != '\u0000') {
            return
        }

        when (command) {
            'A' -> buffer.moveCursorRelative(-paramOr(params, 0, 1), 0)
            'B', 'e' -> buffer.moveCursorRelative(paramOr(params, 0, 1), 0)
            'C', 'a' -> buffer.moveCursorRelative(0, paramOr(params, 0, 1))
            'D' -> buffer.moveCursorRelative(0, -paramOr(params, 0, 1))
            'E' -> {
                buffer.moveCursorRelative(paramOr(params, 0, 1), 0)
                buffer.setCursorColumn(0)
            }
            'F' -> {
                buffer.moveCursorRelative(-paramOr(params, 0, 1), 0)
                buffer.setCursorColumn(0)
            }
            'G', '`' -> buffer.setCursorColumn(paramOr(params, 0, 1) - 1)
            'd' -> buffer.setCursorRow(paramOr(params, 0, 1) - 1)
            'H', 'f' -> {
                val row = paramOr(params, 0, 1) - 1
                val col = paramOr(params, 1, 1) - 1
                buffer.setCursorPosition(row, col)
            }
            'I' -> buffer.forwardTab(paramOr(params, 0, 1))
            'Z' -> buffer.backTab(paramOr(params, 0, 1))
            'b' -> buffer.repeatLastChar(paramOr(params, 0, 1))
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
            'c' -> {
                if ((params.getOrNull(0) ?: 0) == 0) {
                    onReplyBytes?.invoke("\u001B[?62;c".toByteArray(Charsets.US_ASCII))
                }
            }
            'n' -> {
                when (params.getOrNull(0) ?: 0) {
                    5 -> onReplyBytes?.invoke("\u001B[0n".toByteArray(Charsets.US_ASCII))
                    6 -> {
                        val reply = "\u001B[${buffer.cursorRow + 1};${buffer.cursorCol + 1}R"
                        onReplyBytes?.invoke(reply.toByteArray(Charsets.US_ASCII))
                    }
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
                7 -> buffer.setAutoWrapMode(enable)
                25 -> buffer.setCursorVisible(enable)
                47 -> buffer.setAlternateScreen(
                    enabled = enable,
                    saveRestoreCursor = false,
                    clearAltOnSwitch = false,
                )
                1047 -> buffer.setAlternateScreen(
                    enabled = enable,
                    saveRestoreCursor = false,
                    clearAltOnSwitch = true,
                )
                1048 -> if (enable) buffer.saveCursor() else buffer.restoreCursor()
                1049 -> buffer.setAlternateScreen(
                    enabled = enable,
                    saveRestoreCursor = true,
                    clearAltOnSwitch = true,
                )
                1000, 1002, 1003 -> buffer.setMouseTrackingMode(mode, enable)
                1006 -> buffer.setSgrMouseMode(enable)
                2004 -> buffer.setBracketedPasteMode(enable)
                2026 -> Unit // Synchronized output mode accepted cleanly
            }
        }
    }

    private fun applySgrTokens(tokens: List<String>) {
        if (tokens.isEmpty()) {
            buffer.resetAttributes()
            buffer.withLock { buffer.markDirty() }
            return
        }
        var i = 0
        buffer.withLock {
            while (i < tokens.size) {
                val tok = tokens[i]
                if (tok.contains(':')) {
                    applyColonSgrToken(tok)
                    i++
                    continue
                }
                when (val code = tok.toIntOrNull() ?: 0) {
                    0 -> {
                        buffer.currentFg = TerminalColors.DEFAULT_FG
                        buffer.currentBg = TerminalColors.DEFAULT_BG
                        buffer.currentStyle = CellStyle.NONE
                    }
                    1 -> buffer.currentStyle = buffer.currentStyle or CellStyle.BOLD
                    2 -> buffer.currentStyle = buffer.currentStyle or CellStyle.DIM
                    3 -> buffer.currentStyle = buffer.currentStyle or CellStyle.ITALIC
                    4, 21 -> buffer.currentStyle = buffer.currentStyle or CellStyle.UNDERLINE
                    5, 6 -> buffer.currentStyle = buffer.currentStyle or CellStyle.BLINK
                    7 -> buffer.currentStyle = buffer.currentStyle or CellStyle.INVERSE
                    8 -> buffer.currentStyle = buffer.currentStyle or CellStyle.HIDDEN
                    9 -> buffer.currentStyle = buffer.currentStyle or CellStyle.STRIKETHROUGH
                    22 -> buffer.currentStyle = buffer.currentStyle and (CellStyle.BOLD or CellStyle.DIM).inv()
                    23 -> buffer.currentStyle = buffer.currentStyle and CellStyle.ITALIC.inv()
                    24 -> buffer.currentStyle = buffer.currentStyle and CellStyle.UNDERLINE.inv()
                    25 -> buffer.currentStyle = buffer.currentStyle and CellStyle.BLINK.inv()
                    27 -> buffer.currentStyle = buffer.currentStyle and CellStyle.INVERSE.inv()
                    28 -> buffer.currentStyle = buffer.currentStyle and CellStyle.HIDDEN.inv()
                    29 -> buffer.currentStyle = buffer.currentStyle and CellStyle.STRIKETHROUGH.inv()
                    in 30..37 -> buffer.currentFg = TerminalColors.colorFromAnsi256(code - 30)
                    39 -> buffer.currentFg = TerminalColors.DEFAULT_FG
                    in 40..47 -> buffer.currentBg = TerminalColors.colorFromAnsi256(code - 40)
                    49 -> buffer.currentBg = TerminalColors.DEFAULT_BG
                    in 90..97 -> buffer.currentFg = TerminalColors.colorFromAnsi256(code - 90 + 8)
                    in 100..107 -> buffer.currentBg = TerminalColors.colorFromAnsi256(code - 100 + 8)
                    38, 48 -> {
                        val isFg = code == 38
                        val sub = tokens.getOrNull(i + 1)?.toIntOrNull()
                        if (sub == 5 && i + 2 < tokens.size) {
                            val idx = tokens[i + 2].toIntOrNull() ?: 0
                            val color = TerminalColors.colorFromAnsi256(idx)
                            if (isFg) buffer.currentFg = color else buffer.currentBg = color
                            i += 2
                        } else if (sub == 2 && i + 4 < tokens.size) {
                            val r = tokens[i + 2].toIntOrNull() ?: 0
                            val g = tokens[i + 3].toIntOrNull() ?: 0
                            val b = tokens[i + 4].toIntOrNull() ?: 0
                            val color = TerminalColors.rgb(r, g, b)
                            if (isFg) buffer.currentFg = color else buffer.currentBg = color
                            i += 4
                        }
                    }
                    58 -> {
                        // SGR 58 underline color: consume sub-params cleanly without corrupting styles
                        val sub = tokens.getOrNull(i + 1)?.toIntOrNull()
                        if (sub == 5 && i + 2 < tokens.size) {
                            i += 2
                        } else if (sub == 2 && i + 4 < tokens.size) {
                            i += 4
                        }
                    }
                    59 -> Unit // Default underline color
                }
                i++
            }
            buffer.markDirty()
        }
    }

    /**
     * Handles ITU T.416 / ISO-8613-6 colon-delimited SGR forms used by Neovim, Claude Code,
     * Kitty, and modern CLI tools:
     * - `38:5:n` / `48:5:n`
     * - `38:2:r:g:b` / `38:2::r:g:b` / `48:2:r:g:b` / `48:2::r:g:b`
     * - `4:0` (no underline), `4:1..4:5` (straight/double/curly/dotted/dashed underline)
     */
    private fun applyColonSgrToken(token: String) {
        val parts = token.split(':')
        val lead = parts.getOrNull(0)?.toIntOrNull() ?: return
        when (lead) {
            4 -> {
                val sub = parts.getOrNull(1)?.toIntOrNull() ?: 1
                buffer.currentStyle = if (sub == 0) {
                    buffer.currentStyle and CellStyle.UNDERLINE.inv()
                } else {
                    buffer.currentStyle or CellStyle.UNDERLINE
                }
            }
            38, 48 -> {
                val isFg = lead == 38
                val mode = parts.getOrNull(1)?.toIntOrNull() ?: return
                when (mode) {
                    5 -> {
                        val idx = parts.getOrNull(2)?.toIntOrNull() ?: return
                        val color = TerminalColors.colorFromAnsi256(idx)
                        if (isFg) buffer.currentFg = color else buffer.currentBg = color
                    }
                    2 -> {
                        // Both `38:2:r:g:b` (5 parts) and `38:2:<colorspace>:r:g:b` (6+ parts)
                        val offset = if (parts.size >= 6) 3 else 2
                        if (offset + 2 < parts.size) {
                            val r = parts[offset].toIntOrNull() ?: 0
                            val g = parts[offset + 1].toIntOrNull() ?: 0
                            val b = parts[offset + 2].toIntOrNull() ?: 0
                            val color = TerminalColors.rgb(r, g, b)
                            if (isFg) buffer.currentFg = color else buffer.currentBg = color
                        }
                    }
                }
            }
            58 -> Unit // Underline color colon form safely ignored
        }
    }

    companion object {
        private const val REPLACEMENT_CHAR: Int = 0xFFFD
        private const val MAX_CSI_LENGTH: Int = 256
        private const val MAX_OSC_LENGTH: Int = 2048
        private const val MAX_STRING_SKIP_LENGTH: Int = 16384
    }
}
