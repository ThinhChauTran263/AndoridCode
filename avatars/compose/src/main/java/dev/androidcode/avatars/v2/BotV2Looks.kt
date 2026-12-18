package dev.androidcode.avatars.v2

import dev.androidcode.avatars.AvatarParams
import dev.androidcode.avatars.Pattern
import dev.androidcode.avatars.SkinRegistry

/** everything the renderer needs to draw one bot (ARGB longs, pure Kotlin) */
data class BotLook(
    val head: Long,
    val jersey: Long,
    val patternCol: Long,
    val visor: Long,
    val glow: Long,
    val acc: Long,
    val acc2: Long,
    val foot: Long,
    val rod: Long = 0xFFB8C0CCL,
    val grip: Long = 0xFF5C6675L,
    val badge: Long = 0xFFFFFFFFL,
    val badgeInk: Long = 0xFF151A22L,
    val hat: String,
    val emblem: String?,
    val number: Int?,
    val material: String,
    val pattern: String,
    /** the single identity colour of the icon-master hat (16 / 24 / 32 dp) */
    val iconHat: Long = BotV2Color.iconHat(acc, head),
)

object BotV2Looks {
    const val VISOR = 0xFF151A22L
    const val GLOW = 0xFF9DF7FFL

    private val PATTERN_SLUG = mapOf(
        Pattern.PLAIN to "plain", Pattern.PINSTRIPES to "stripes", Pattern.HOOPS to "hoops",
        Pattern.SASH to "sash", Pattern.HALVES to "halves", Pattern.CHEVRON to "chevron",
    )

    /** ARGB mirror of AvatarTokens.PALETTES (primary, secondary) - kept Compose-free for JVM tests */
    val PALETTE_ARGB: List<Pair<Long, Long>> = listOf(
        0xFFFF7F6EL to 0xFFFFF1D6L, 0xFF1F9EA8L to 0xFF161A1DL, 0xFFB9A3E3L to 0xFFFFFFFFL, 0xFFD9B54AL to 0xFF1C2A4AL,
        0xFFD7263DL to 0xFFFFFFFFL, 0xFF2E9E5BL to 0xFFFFFFFFL, 0xFFF28C28L to 0xFF2B2B2BL, 0xFFF06CA8L to 0xFF3A3F47L,
        0xFF2F6FD6L to 0xFFF2C94CL, 0xFF1B1B1BL to 0xFFE0B84CL, 0xFF7FD3B0L to 0xFF1C2A4AL, 0xFF8E2F45L to 0xFFF3E9D2L,
        0xFF5AB0F2L to 0xFFFFFFFFL, 0xFF5B3FA6L to 0xFFF2C94CL, 0xFF6C757DL to 0xFFFF8A3DL, 0xFF8B5E3CL to 0xFFF3E9D2L,
    )

    /** resolve the look for generator params: core Đội Hình uses the palette, release skins use the generated table */
    fun forParams(params: AvatarParams): BotLook {
        val skin = SkinRegistry.findReleaseSkin(params.skinId)
        if (skin != null) {
            val member = skin.resolveMemberSlug(params)
            val table = BotV2SkinData.SETS[skin.id]
            val look = table?.get(member) ?: table?.values?.firstOrNull()
            if (look != null) return fromMember(look)
        }
        return core(params)
    }

    fun fromMember(m: MemberLook): BotLook = BotLook(
        head = m.head, jersey = m.jersey, patternCol = m.patternCol, visor = m.visor, glow = m.glow,
        acc = m.acc, acc2 = m.acc2, foot = m.foot, hat = m.hat, emblem = m.emblem, number = m.number,
        material = m.material, pattern = m.pattern, iconHat = m.iconHat,
    )

    fun core(params: AvatarParams): BotLook {
        val (pri, sec) = PALETTE_ARGB[params.paletteIndex.coerceIn(0, PALETTE_ARGB.lastIndex)]
        val head = BotV2Color.fitBody(pri)
        val jersey = BotV2Color.fitBody(sec)
        val accCandidate = if (BotV2Color.luminance(sec) in 0.05..0.6) sec else if (BotV2Color.luminance(head) < 0.25) 0xFFF2C94CL else 0xFF1C2A4AL
        var acc = BotV2Color.fitBody(accCandidate)
        if (BotV2Color.contrast(acc, head) < 1.6) acc = BotV2Color.shade(acc, if (BotV2Color.luminance(head) < 0.2) 0.25 else -0.25)
        val slug = params.figure.slug
        val patCol = BotV2Color.shade(jersey, if (BotV2Color.luminance(jersey) > 0.12) -0.12 else 0.14)
        return BotLook(
            head = head, jersey = jersey, patternCol = patCol, visor = VISOR, glow = GLOW, acc = acc, acc2 = 0xFFFFFFFFL,
            foot = BotV2Color.shade(jersey, -0.18),
            hat = BotV2SkinData.CORE_FIGURE_HAT[slug] ?: "antenna",
            emblem = if (params.number == null) BotV2SkinData.CORE_FIGURE_EMBLEM[slug] ?: "whistle" else null,
            number = params.number,
            material = "gloss",
            pattern = PATTERN_SLUG[params.pattern] ?: "plain",
        )
    }
}
