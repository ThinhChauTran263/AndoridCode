package dev.androidcode.app.terminal

import dev.androidcode.terminal.AnsiParser
import dev.androidcode.terminal.CellStyle
import dev.androidcode.terminal.ExternalFdTerminalSession
import dev.androidcode.terminal.TerminalColors
import dev.androidcode.terminal.TerminalScreenBuffer
import dev.androidcode.terminal.TerminalSelection
import dev.androidcode.terminal.TerminalSpecialKey
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AnsiParserTest {

    @Test
    fun `parses sgr 16 256 and 24bit truecolor styles`() {
        val buf = TerminalScreenBuffer(initialCols = 40, initialRows = 10)
        val parser = AnsiParser(buf)

        parser.feedString("\u001B[1;32mOK\u001B[38;5;208m!\u001B[38;2;10;20;30m#\u001B[0m")

        val snap = buf.snapshot()
        val row = snap.lines[snap.scrollbackSize]
        assertEquals("OK!#", row.toPlainText())
        assertEquals(TerminalColors.colorFromAnsi256(2), row.fg[0])
        assertTrue((row.style[0] and CellStyle.BOLD) != 0)
        assertEquals(TerminalColors.colorFromAnsi256(208), row.fg[2])
        assertEquals(TerminalColors.rgb(10, 20, 30), row.fg[3])
    }

    @Test
    fun `parses colon-delimited truecolor 256-color and all sgr attributes without resetting`() {
        val buf = TerminalScreenBuffer(initialCols = 40, initialRows = 6)
        val parser = AnsiParser(buf)

        // ITU T.416 colon forms (Neovim / Claude Code / Kitty) + bright bg + underline color skip
        parser.feedString(
            "\u001B[1;2;3;4:3;7;9;38:2::255:128:64;48:5:21;58;2;1;2;3mX\u001B[38:2:12:34:56;91;104mY\u001B[0mZ",
        )

        val snap = buf.snapshot()
        val row = snap.lines[snap.scrollbackSize]
        assertEquals("XYZ", row.toPlainText())

        // 'X' has full attributes + colon TrueColor fg + colon 256 bg (58;2;1;2;3 did NOT corrupt style)
        assertEquals(TerminalColors.rgb(255, 128, 64), row.fg[0])
        assertEquals(TerminalColors.colorFromAnsi256(21), row.bg[0])
        assertTrue((row.style[0] and CellStyle.BOLD) != 0)
        assertTrue((row.style[0] and CellStyle.DIM) != 0)
        assertTrue((row.style[0] and CellStyle.ITALIC) != 0)
        assertTrue((row.style[0] and CellStyle.UNDERLINE) != 0)
        assertTrue((row.style[0] and CellStyle.INVERSE) != 0)
        assertTrue((row.style[0] and CellStyle.STRIKETHROUGH) != 0)

        // 'Y' bright red fg (91 -> index 9) and bright blue bg (104 -> index 12)
        assertEquals(TerminalColors.colorFromAnsi256(9), row.fg[1])
        assertEquals(TerminalColors.colorFromAnsi256(12), row.bg[1])

        // 'Z' fully reset to defaults
        assertEquals(TerminalColors.DEFAULT_FG, row.fg[2])
        assertEquals(TerminalColors.DEFAULT_BG, row.bg[2])
        assertEquals(CellStyle.NONE, row.style[2])
    }

    @Test
    fun `handles cursor positioning erase line osc title and dsr reply`() {
        val buf = TerminalScreenBuffer(initialCols = 30, initialRows = 6)
        var capturedTitle = ""
        val replies = mutableListOf<String>()
        val parser = AnsiParser(
            buffer = buf,
            onTitleChanged = { capturedTitle = it },
            onReplyBytes = { replies.add(it.toString(Charsets.US_ASCII)) },
        )

        parser.feedString("\u001B]2;vite-dev\u0007")
        parser.feedString("Hello World")
        parser.feedString("\u001B[1;7H\u001B[KAndroid")
        parser.feedString("\u001B[6n")
        parser.feedString("\u001B[5n")

        assertEquals("vite-dev", capturedTitle)
        assertEquals("Hello Android", buf.getScreenLineText(0))
        assertEquals("\u001B[1;14R", replies[0])
        assertEquals("\u001B[0n", replies[1])

        // OSC 0 with ST (ESC \) terminator
        parser.feedString("\u001B]0;claude-code\u001B\\")
        assertEquals("claude-code", capturedTitle)
        assertEquals("claude-code", buf.title)
    }

    @Test
    fun `preserves scrollback ring buffer selection and alternate screen`() {
        val buf = TerminalScreenBuffer(initialCols = 20, initialRows = 4, maxScrollbackLines = 50)
        val parser = AnsiParser(buf)

        for (i in 1..8) {
            parser.feedString("line-$i\r\n")
        }
        assertTrue(buf.getScrollbackCount() >= 4)

        val selected = buf.extractSelectedText(TerminalSelection(0, 0, 1, 10))
        assertEquals("line-1\nline-2", selected)

        // Alternate screen switch restores primary screen cleanly
        parser.feedString("\u001B[?1049hALT-SCREEN\u001B[?1049l")
        assertTrue(buf.getScreenLineText(0).startsWith("line-"))
    }

    @Test
    fun `isolates alternate screen 1049h cursor save from internal tui esc 7 and restores primary plus scrollback`() {
        val buf = TerminalScreenBuffer(initialCols = 30, initialRows = 5, maxScrollbackLines = 100)
        val parser = AnsiParser(buf)

        for (i in 1..8) {
            parser.feedString("shell-$i\r\n")
        }
        parser.feedString("prompt$ ")
        val primaryRow = buf.cursorRow
        val primaryCol = buf.cursorCol
        val sbCountBefore = buf.getScrollbackCount()

        // Enter vim/claude TUI via ?1049h, move cursor, run internal ESC 7 / CSI s inside alt screen!
        parser.feedString("\u001B[?1049h\u001B[2;5H\u001B7VIM-TUI\u001B[4;10H\u001B[sSTATUS\u001B[?25l")
        assertTrue(buf.isAlternateScreenActive())
        assertFalse(buf.cursorVisible)
        assertTrue(buf.getScreenLineText(1).contains("VIM-TUI"))
        assertEquals(0, buf.snapshot().scrollbackSize)

        // Exit TUI via ?1049l -> primary screen, scrollback, AND exact primary cursor position restored!
        parser.feedString("\u001B[?25h\u001B[?1049l")
        assertFalse(buf.isAlternateScreenActive())
        assertTrue(buf.cursorVisible)
        assertEquals(primaryRow, buf.cursorRow)
        assertEquals(primaryCol, buf.cursorCol)
        assertEquals(sbCountBefore, buf.getScrollbackCount())
        assertEquals("prompt$", buf.getScreenLineText(primaryRow))

        // ?47h / ?47l alternate screen also switches cleanly
        parser.feedString("\u001B[?47hLEGACY-ALT\u001B[?47l")
        assertFalse(buf.isAlternateScreenActive())
        assertEquals("prompt$", buf.getScreenLineText(primaryRow))
    }

    @Test
    fun `supports scroll regions insert delete lines and chars and repeat char`() {
        val buf = TerminalScreenBuffer(initialCols = 20, initialRows = 5)
        val parser = AnsiParser(buf)

        // Fill 5 lines
        parser.feedString("HEADER\r\nR2\r\nR3\r\nR4\r\nFOOTER")
        // Scroll region rows 2..4 (1-based), keeping HEADER (row 1) and FOOTER (row 5) pinned
        parser.feedString("\u001B[2;4r\u001B[4;1H\r\nR5")
        assertEquals("HEADER", buf.getScreenLineText(0))
        assertEquals("R3", buf.getScreenLineText(1))
        assertEquals("R4", buf.getScreenLineText(2))
        assertEquals("R5", buf.getScreenLineText(3))
        assertEquals("FOOTER", buf.getScreenLineText(4))

        // Insert line (CSI L) and delete line (CSI M) inside region
        parser.feedString("\u001B[2;1H\u001B[1LINSERTED")
        assertEquals("INSERTED", buf.getScreenLineText(1))
        assertEquals("R3", buf.getScreenLineText(2))
        parser.feedString("\u001B[2;1H\u001B[1M")
        assertEquals("R3", buf.getScreenLineText(1))

        // Insert chars (CSI @) and delete chars (CSI P) + REP (CSI b)
        parser.feedString("\u001B[1;1H\u001B[2KABCD\u001B[1;2H\u001B[2@XY")
        assertEquals("AXYBCD", buf.getScreenLineText(0))
        parser.feedString("\u001B[1;2H\u001B[2P")
        assertEquals("ABCD", buf.getScreenLineText(0))
        parser.feedString("\u001B[1;1H\u001B[2K-\u001B[5b")
        assertEquals("------", buf.getScreenLineText(0))
    }

    @Test
    fun `handles bracketed paste mode 2004h auto wrap mode 7l and swallows dcs apc strings`() {
        val buf = TerminalScreenBuffer(initialCols = 10, initialRows = 4)
        val parser = AnsiParser(buf)

        assertFalse(buf.bracketedPasteMode)
        assertTrue(buf.autoWrapMode)

        parser.feedString("\u001B[?2004h\u001B[?7l")
        assertTrue(buf.bracketedPasteMode)
        assertFalse(buf.autoWrapMode)

        // With auto-wrap disabled (?7l), writing 14 chars stays on row 0 without wrapping to row 1
        parser.feedString("0123456789ABCD")
        assertEquals(0, buf.cursorRow)
        assertEquals("012345678D", buf.getScreenLineText(0))
        assertEquals("", buf.getScreenLineText(1))

        // Re-enable auto-wrap (?7h), disable bracketed paste (?2004l)
        parser.feedString("\u001B[?7h\u001B[?2004l")
        assertFalse(buf.bracketedPasteMode)
        assertTrue(buf.autoWrapMode)

        // DCS (ESC P ... ESC \) and APC (ESC _ ... ESC \) and DEL (0x7F) must not leak text onto screen
        parser.feedString("\u001B[2;1H\u001BP+q544e\u001B\\\u001B_Gpayload\u001B\\CLEAN\u007F!")
        assertEquals("CLEAN!", buf.getScreenLineText(1))
    }

    @Test
    fun `decodes split multi-byte Vietnamese utf8 sequences losslessly`() {
        val buf = TerminalScreenBuffer(initialCols = 40, initialRows = 4)
        val parser = AnsiParser(buf)
        val text = "Xin chào Tiếng Việt"
        val utf8 = text.toByteArray(Charsets.UTF_8)

        // Feed one byte at a time to verify incremental UTF-8 state machine
        for (b in utf8) {
            parser.feed(byteArrayOf(b))
        }
        assertEquals(text, buf.getScreenLineText(0))
    }

    @Test
    fun `handles cjk wide characters emoji decomposed nfd Vietnamese and rejects surrogates`() {
        val buf = TerminalScreenBuffer(initialCols = 20, initialRows = 5)
        val parser = AnsiParser(buf)

        // CJK wide chars take 2 columns each: '中'(0..1), '文'(2..3), 'A'(4) -> cursorCol == 5
        parser.feedString("中文A")
        assertEquals(5, buf.cursorCol)
        assertEquals("中文A", buf.getScreenLineText(0))
        val snap = buf.snapshot()
        val row0 = snap.lines[0]
        assertTrue((row0.style[0] and CellStyle.WIDE_LEAD) != 0)
        assertTrue((row0.style[1] and CellStyle.WIDE_CONTINUATION) != 0)
        assertEquals(0, row0.chars[1])

        // Decomposed NFD Vietnamese ("a" + U+0301 combining acute + "o"): combining mark attaches to col 0 without advancing cursor!
        parser.feedString("\r\na\u0301o")
        assertEquals(2, buf.cursorCol)
        assertEquals("a\u0301o", buf.getScreenLineText(1))

        // Invalid UTF-8 encoded surrogate (0xED 0xA0 0x80 = U+D800) must emit U+FFFD replacement char, never crash!
        parser.feedString("\r\n")
        parser.feed(byteArrayOf(0xED.toByte(), 0xA0.toByte(), 0x80.toByte()))
        assertEquals("\uFFFD", buf.getScreenLineText(2))
    }

    @Test
    fun `supports deep 2500-line scrollback extractPlainText and findMatches search`() {
        val buf = TerminalScreenBuffer(initialCols = 40, initialRows = 10, maxScrollbackLines = 3000)
        val parser = AnsiParser(buf)

        for (i in 1..2500) {
            val tag = if (i == 42 || i == 1500 || i == 2499) "TARGET_ERR" else "ok"
            parser.feedString("log-line-$i [$tag]\r\n")
        }

        assertTrue("expected >= 2490 scrollback lines, got ${buf.getScrollbackCount()}", buf.getScrollbackCount() >= 2490)

        val fullText = buf.extractPlainText(includeScrollback = true)
        assertTrue(fullText.contains("log-line-1 [ok]"))
        assertTrue(fullText.contains("log-line-2500 [ok]"))

        val matches = buf.findMatches("target_err", ignoreCase = true)
        assertEquals(3, matches.size)
        assertTrue(matches[0].lineText.contains("log-line-42"))
        assertTrue(matches[1].lineText.contains("log-line-1500"))
        assertTrue(matches[2].lineText.contains("log-line-2499"))
        assertTrue(matches[0].startCol < matches[0].endCol)
    }

    @Test
    fun `dynamic resize down and up preserves active prompt without out-of-bounds`() {
        val buf = TerminalScreenBuffer(initialCols = 40, initialRows = 12, maxScrollbackLines = 200)
        val parser = AnsiParser(buf)

        for (i in 1..11) {
            parser.feedString("output-row-$i\r\n")
        }
        parser.feedString("user@phone:~$ ")
        assertEquals(11, buf.cursorRow)

        // Simulate IME keyboard opening: shrink height to 5 rows and width to 12 cols
        buf.resize(newCols = 12, newRows = 5)
        assertEquals(12, buf.cols)
        assertEquals(5, buf.rows)
        assertEquals(4, buf.cursorRow)
        assertTrue("top rows pushed into scrollback", buf.getScrollbackCount() >= 7)
        assertEquals("user@phone:~", buf.getScreenLineText(4))

        // Stress extreme shrink / grow / operations after resize
        buf.resize(newCols = 1, newRows = 1)
        parser.feedString("\u001B[10@\u001B[10P\u001B[10L\u001B[10M\u001B[2J\u001B[HRESIZED")
        buf.resize(newCols = 100, newRows = 30)
        assertEquals("RESIZED", buf.getScreenLineText(0))
    }

    @Test
    fun `encodes xterm special keys ctrl sequences and bracketed paste accurately`() {
        assertArrayEquals(byteArrayOf(0x03), ExternalFdTerminalSession.encodeModifiedChar('c', ctrl = true, alt = false))
        assertArrayEquals(byteArrayOf(0x04), ExternalFdTerminalSession.encodeModifiedChar('d', ctrl = true, alt = false))
        assertArrayEquals(byteArrayOf(0x0C), ExternalFdTerminalSession.encodeModifiedChar('l', ctrl = true, alt = false))
        assertArrayEquals(byteArrayOf(0x1B, 0x03), ExternalFdTerminalSession.encodeModifiedChar('c', ctrl = true, alt = true))
        assertArrayEquals(byteArrayOf(0x00), ExternalFdTerminalSession.encodeModifiedChar(' ', ctrl = true, alt = false))

        assertEquals("\u001B", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.ESC).toString(Charsets.US_ASCII))
        assertEquals("\t", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.TAB).toString(Charsets.US_ASCII))
        assertEquals("\u001B[A", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.UP).toString(Charsets.US_ASCII))
        assertEquals("\u001BOA", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.UP, appCursor = true).toString(Charsets.US_ASCII))
        assertEquals("\u001B[1;5A", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.UP, ctrl = true).toString(Charsets.US_ASCII))
        assertEquals("\u001B[1;3C", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.RIGHT, alt = true).toString(Charsets.US_ASCII))
        assertEquals("\u001B[H", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.HOME).toString(Charsets.US_ASCII))
        assertEquals("\u001B[F", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.END).toString(Charsets.US_ASCII))
        assertEquals("\u001B[5~", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.PAGE_UP).toString(Charsets.US_ASCII))
        assertEquals("\u001B[6~", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.PAGE_DOWN).toString(Charsets.US_ASCII))
        assertEquals("\u001B[3~", ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.DELETE).toString(Charsets.US_ASCII))
    }
}
