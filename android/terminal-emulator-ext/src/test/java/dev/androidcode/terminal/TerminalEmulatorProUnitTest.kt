package dev.androidcode.terminal

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TerminalEmulatorProUnitTest {

    @Test
    fun `colon and semicolon truecolor sgr attributes work identically`() {
        val buf = TerminalScreenBuffer(initialCols = 40, initialRows = 8)
        val parser = AnsiParser(buf)

        parser.feedString(
            "\u001B[1;3;4;7;9;38:2::20:40:60;48:2::200:150:100mA\u001B[38;2;20;40;60;48;2;200;150;100mB\u001B[0mC",
        )
        val snap = buf.snapshot()
        val row = snap.lines[snap.scrollbackSize]
        assertEquals("ABC", row.toPlainText())
        assertEquals(TerminalColors.rgb(20, 40, 60), row.fg[0])
        assertEquals(TerminalColors.rgb(200, 150, 100), row.bg[0])
        assertEquals(row.fg[0], row.fg[1])
        assertEquals(row.bg[0], row.bg[1])
        assertEquals(TerminalColors.DEFAULT_FG, row.fg[2])
        assertEquals(CellStyle.NONE, row.style[2])
    }

    @Test
    fun `alternate screen 1049h preserves primary scrollback and cursor even if tui uses esc 7`() {
        val buf = TerminalScreenBuffer(initialCols = 32, initialRows = 6, maxScrollbackLines = 500)
        val parser = AnsiParser(buf)

        for (i in 1..20) {
            parser.feedString("history-$i\r\n")
        }
        parser.feedString("sh$ ")
        val savedRow = buf.cursorRow
        val savedCol = buf.cursorCol
        val savedScrollback = buf.getScrollbackCount()

        parser.feedString("\u001B[?1049h\u001B[3;4H\u001B7HTOP\u001B[?1049l")

        assertFalse(buf.isAlternateScreenActive())
        assertEquals(savedRow, buf.cursorRow)
        assertEquals(savedCol, buf.cursorCol)
        assertEquals(savedScrollback, buf.getScrollbackCount())
        assertEquals("sh$", buf.getScreenLineText(savedRow))
    }

    @Test
    fun `wide cjk chars combining nfd Vietnamese and deep 2200-line scrollback search work cleanly`() {
        val buf = TerminalScreenBuffer(initialCols = 40, initialRows = 8, maxScrollbackLines = 3000)
        val parser = AnsiParser(buf)

        parser.feedString("日本語 + Tiếng Việt + a\u0301\r\n")
        for (i in 1..2200) {
            parser.feedString("row-$i ${if (i == 1111) "NEEDLE_MATCH" else "filler"}\r\n")
        }

        assertTrue(buf.getScrollbackCount() >= 2190)
        val plain = buf.extractPlainText(includeScrollback = true)
        assertTrue(plain.contains("日本語 + Tiếng Việt + a\u0301"))
        val hits = buf.findMatches("needle_match", ignoreCase = true)
        assertEquals(1, hits.size)
        assertTrue(hits[0].lineText.contains("row-1111"))
    }

    @Test
    fun `local preview session handles ctrl-l ctrl-c ctrl-d and plain text helpers`() {
        val session = ExternalFdTerminalSession("pty-test", initialCols = 40, initialRows = 8)
        session.attachLocalPreview("Welcome\r\n", "app")
        session.writeText("echo hello-kiri\r")
        assertTrue(session.extractPlainText().contains("hello-kiri"))
        // Appears once in the typed command (`echo hello-kiri`) and once in the echoed output line
        assertEquals(2, session.findMatches("hello-kiri").size)

        // Ctrl+L clears screen cleanly in local preview
        session.clearScreen()
        assertFalse(session.extractPlainText(includeScrollback = false).contains("hello-kiri"))

        // Ctrl+C / Ctrl+D / arrows encoding check
        assertArrayEquals(byteArrayOf(0x03), ExternalFdTerminalSession.encodeModifiedChar('c', ctrl = true, alt = false))
        assertArrayEquals(byteArrayOf(0x04), ExternalFdTerminalSession.encodeModifiedChar('d', ctrl = true, alt = false))
        assertArrayEquals(
            "\u001B[1;5D".toByteArray(Charsets.US_ASCII),
            ExternalFdTerminalSession.encodeSpecialKey(TerminalSpecialKey.LEFT, ctrl = true),
        )
        session.close()
    }
}
