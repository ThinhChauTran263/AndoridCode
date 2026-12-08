package dev.androidcode.app.terminal

import dev.androidcode.terminal.AnsiParser
import dev.androidcode.terminal.CellStyle
import dev.androidcode.terminal.TerminalColors
import dev.androidcode.terminal.TerminalScreenBuffer
import dev.androidcode.terminal.TerminalSelection
import org.junit.Assert.assertEquals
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
    fun `handles cursor positioning erase line osc title and dsr reply`() {
        val buf = TerminalScreenBuffer(initialCols = 30, initialRows = 6)
        var capturedTitle = ""
        var capturedReply = ""
        val parser = AnsiParser(
            buffer = buf,
            onTitleChanged = { capturedTitle = it },
            onReplyBytes = { capturedReply = it.toString(Charsets.US_ASCII) },
        )

        parser.feedString("\u001B]2;vite-dev\u0007")
        parser.feedString("Hello World")
        parser.feedString("\u001B[1;7H\u001B[KAndroid")
        parser.feedString("\u001B[6n")

        assertEquals("vite-dev", capturedTitle)
        assertEquals("Hello Android", buf.getScreenLineText(0))
        assertEquals("\u001B[1;14R", capturedReply)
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
}
