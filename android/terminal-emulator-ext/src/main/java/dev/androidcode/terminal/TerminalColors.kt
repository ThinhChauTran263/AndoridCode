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
 * Color palette and ANSI 16/256/24-bit color conversion utilities.
 * Uses AndroidCode's warm dark developer terminal theme by default.
 */
object TerminalColors {
    const val DEFAULT_FG: Int = 0xFFE6EDF3.toInt()
    const val DEFAULT_BG: Int = 0xFF0E1116.toInt()
    const val CURSOR_COLOR: Int = 0xFF58A6FF.toInt()
    const val SELECTION_BG: Int = 0x55388BFD
    const val SEARCH_MATCH_BG: Int = 0x55D29922
    const val SEARCH_ACTIVE_BG: Int = 0xAA3FB950.toInt()
    const val SCROLLBAR_THUMB: Int = 0x668B949E

    private val ansi16: IntArray = intArrayOf(
        // Standard 0..7
        0xFF161B22.toInt(), // 0 Black
        0xFFF85149.toInt(), // 1 Red
        0xFF3FB950.toInt(), // 2 Green
        0xFFD29922.toInt(), // 3 Yellow
        0xFF58A6FF.toInt(), // 4 Blue
        0xFFBC8CFF.toInt(), // 5 Magenta (ANSI spec slot)
        0xFF39C5CF.toInt(), // 6 Cyan
        0xFFB1BAC4.toInt(), // 7 White
        // Bright 8..15
        0xFF6E7681.toInt(), // 8 Bright Black
        0xFFFF7B72.toInt(), // 9 Bright Red
        0xFF56D364.toInt(), // 10 Bright Green
        0xFFE3B341.toInt(), // 11 Bright Yellow
        0xFF79C0FF.toInt(), // 12 Bright Blue
        0xFFD2A8FF.toInt(), // 13 Bright Magenta
        0xFF56D4DD.toInt(), // 14 Bright Cyan
        0xFFF0F6FC.toInt(), // 15 Bright White
    )

    private val cubeLevels: IntArray = intArrayOf(0x00, 0x5F, 0x87, 0xAF, 0xD7, 0xFF)

    fun colorFromAnsi256(index: Int): Int {
        val clamped = index.coerceIn(0, 255)
        if (clamped < 16) {
            return ansi16[clamped]
        }
        if (clamped < 232) {
            val offset = clamped - 16
            val r = cubeLevels[offset / 36]
            val g = cubeLevels[(offset % 36) / 6]
            val b = cubeLevels[offset % 6]
            return rgb(r, g, b)
        }
        val gray = 8 + (clamped - 232) * 10
        return rgb(gray, gray, gray)
    }

    fun rgb(r: Int, g: Int, b: Int): Int {
        val rr = r.coerceIn(0, 255)
        val gg = g.coerceIn(0, 255)
        val bb = b.coerceIn(0, 255)
        return (0xFF shl 24) or (rr shl 16) or (gg shl 8) or bb
    }

    fun dimColor(argb: Int): Int {
        val a = (argb ushr 24) and 0xFF
        val r = (((argb ushr 16) and 0xFF) * 2) / 3
        val g = (((argb ushr 8) and 0xFF) * 2) / 3
        val b = ((argb and 0xFF) * 2) / 3
        return (a shl 24) or (r shl 16) or (g shl 8) or b
    }
}
