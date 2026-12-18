package dev.androidcode.avatars

/**
 * Deterministic parametric avatar generator for AndroidCode ("Đội Hình").
 *
 * Bit-for-bit parity with the JS reference generator in
 * `AndroidCode-Avatar-Production-Bible.html` (FNV-1a 64-bit + SplitMix64),
 * plus workspace-level collision resolution (`resolveCollision`) per Bible Section 3.2 & 3.5.
 */
object AvatarGenerator {

    private const val FNV_OFFSET_BASIS: ULong = 0xCBF29CE484222325UL
    private const val FNV_PRIME: ULong = 0x100000001B3UL

    private const val SPLITMIX_INC: ULong = 0x9E3779B97F4A7C15UL
    private const val SPLITMIX_MUL1: ULong = 0xBF58476D1CE4E5B9UL
    private const val SPLITMIX_MUL2: ULong = 0x94D049BB133111EBUL

    data class RoleRule(
        val figure: Figure,
        val numbers: List<Int?>,
        val fixedAccessory: Accessory? = null,
    )

    /**
     * Exact role keyword table matching Bible Section 3.5 and Bible HTML JS `ROLES`.
     * Order matters: first matching keyword wins.
     */
    val ROLE_TABLE: List<Pair<List<String>, RoleRule>> = listOf(
        listOf("security", "guardrail")         to RoleRule(Figure.THU_MON, listOf(1), Accessory.GANG_THU_MON),
        listOf("reviewer", "review")            to RoleRule(Figure.TRONG_TAI, listOf(null), Accessory.COI),
        listOf("qa", "tester", "test")          to RoleRule(Figure.HAU_VE_CANH, listOf(2, 3)),
        listOf("planner")                       to RoleRule(Figure.TIEN_VE_KIEN_THIET, listOf(8)),
        listOf("frontend", "ui")                to RoleRule(Figure.TIEN_VE_CANH, listOf(7, 11)),
        listOf("architect")                     to RoleRule(Figure.TIEN_VE_TAN_CONG, listOf(10)),
        listOf("deployer", "release", "ci")     to RoleRule(Figure.TIEN_DAO, listOf(9)),
        listOf("lead", "orchestrator")          to RoleRule(Figure.DOI_TRUONG, listOf(6), Accessory.BANG_DOI_TRUONG),
        listOf("pm", "product", "manager")      to RoleRule(Figure.HUAN_LUYEN_VIEN, listOf(null)),
        listOf("subagent", "worker")            to RoleRule(Figure.DU_BI, emptyList()),
        listOf("researcher", "research")        to RoleRule(Figure.TRO_LY_HLV, listOf(null)),
        listOf("monitor", "devops", "observ")   to RoleRule(Figure.TRO_LY_TRONG_TAI, listOf(null)),
        listOf("coder", "backend", "developer") to RoleRule(Figure.TIEN_VE_PHONG_NGU, listOf(4, 6)),
    )

    /** Free-role figure pool (exact order of Bible HTML JS `FREE`). */
    val FREE_FIGURES: List<Figure> = listOf(
        Figure.TRUNG_VE,
        Figure.HAU_VE_CANH,
        Figure.TIEN_VE_PHONG_NGU,
        Figure.TIEN_VE_KIEN_THIET,
        Figure.TIEN_VE_CANH,
        Figure.TIEN_VE_TAN_CONG,
        Figure.TIEN_DAO,
        Figure.DU_BI,
    )

    /**
     * FNV-1a 64-bit hash over UTF-8 bytes — bit-identical to Bible HTML JS `fnv1a64`.
     */
    fun fnv1a64(s: String): ULong {
        var h = FNV_OFFSET_BASIS
        for (b in s.encodeToByteArray()) {
            h = h xor b.toUByte().toULong()
            h *= FNV_PRIME
        }
        return h
    }

    /**
     * SplitMix64 mixing step — bit-identical to Bible HTML JS `mix`.
     */
    fun mix(x: ULong): ULong {
        var z = x + SPLITMIX_INC
        z = (z xor (z shr 30)) * SPLITMIX_MUL1
        z = (z xor (z shr 27)) * SPLITMIX_MUL2
        return z xor (z shr 31)
    }

    /**
     * Probe next available shirt number in the workspace when `(palette, number)` collides.
     *
     * - When `(palette, number)` is NOT in [takenInWorkspace], returns [number] untouched.
     * - On collision, probes sequentially across the free shirt pool `12..99` (88 slots)
     *   without ever producing negative indices or stealing another role's `1..11` number.
     */
    fun resolveCollision(
        palette: Int,
        number: Int?,
        takenInWorkspace: Set<Pair<Int, Int>>,
    ): Int? {
        if (number == null) return null
        if ((palette to number) !in takenInWorkspace) return number

        // Start probing at 12 if the colliding number was a fixed 1..11 slot,
        // otherwise advance linearly within 12..99 with safe mathematical modulo.
        var candidate = if (number < 12) 12 else 12 + ((number - 12 + 1).mod(88))
        var guard = 0
        while ((palette to candidate) in takenInWorkspace && guard < 88) {
            candidate = 12 + ((candidate - 12 + 1).mod(88))
            guard++
        }
        return candidate
    }

    /**
     * Deterministically generate [AvatarParams] from a [BotConfig].
     *
     * User overrides (`avatarSeed`, `paletteOverride`, `numberOverride`, `accessoryOverride`)
     * always take precedence over hash-derived values.
     */
    fun generateAvatar(
        bot: BotConfig,
        takenInWorkspace: Set<Pair<Int, Int>> = emptySet(),
        nowMillis: Long = System.currentTimeMillis(),
    ): AvatarParams {
        val role = bot.role.trim().lowercase()
        val seed = bot.avatarSeed ?: fnv1a64(
            "$role|${bot.systemPromptHash}|${bot.repoId}|${bot.botId}",
        )
        val h1 = mix(seed)
        val h2 = mix(h1)
        val h3 = mix(h2)
        val h4 = mix(h3)

        val rule = ROLE_TABLE.firstOrNull { (keys, _) -> keys.any { role.contains(it) } }?.second
        val figure = rule?.figure ?: FREE_FIGURES[(h1 % 8u).toInt()]
        val rawNumber: Int? = when {
            rule == null || rule.numbers.isEmpty() -> 12 + (h3 % 88u).toInt()
            rule.numbers.size == 1 -> rule.numbers[0]
            else -> rule.numbers[(h1 % 2u).toInt()]
        }
        val rawPalette = (h1 % 16u).toInt()
        val effectivePalette = (bot.paletteOverride ?: rawPalette).coerceIn(0, AvatarTokens.PALETTES.lastIndex)
        val pattern = Pattern.entries[(h2 % 6u).toInt()]
        val rawAccessory = rule?.fixedAccessory ?: Accessory.entries[(h4 % 6u).toInt()]
        val effectiveAccessory = bot.accessoryOverride
            ?.takeIf { it in Accessory.entries.indices }
            ?.let { Accessory.entries[it] }
            ?: rawAccessory
        val base = (fnv1a64(bot.repoId) % 8u).toInt()

        val resolvedNumber = if (bot.numberOverride != null) {
            bot.numberOverride.coerceIn(1, 99)
        } else {
            resolveCollision(effectivePalette, rawNumber, takenInWorkspace)
        }

        val evolution = EvolutionEngine.computeEvolution(bot.stats, nowMillis)

        return AvatarParams(
            seed = seed,
            figure = figure,
            paletteIndex = effectivePalette,
            pattern = pattern,
            number = resolvedNumber,
            accessory = effectiveAccessory,
            baseIndex = base,
            captain = figure == Figure.DOI_TRUONG,
            skinId = bot.skinId,
            evolution = evolution,
            state = bot.state,
            progress = bot.progress,
            disabled = bot.disabled,
            botName = bot.name,
        )
    }

    /**
     * Generate avatars for an entire workspace/squad, tracking `(paletteIndex, number)` pairs
     * so no two numbered bots share an identical kit color + shirt number.
     */
    fun generateWorkspaceAvatars(
        bots: List<BotConfig>,
        nowMillis: Long = System.currentTimeMillis(),
    ): List<AvatarParams> {
        val taken = HashSet<Pair<Int, Int>>(bots.size)
        return bots.map { bot ->
            val params = generateAvatar(bot, takenInWorkspace = taken, nowMillis = nowMillis)
            if (params.number != null) {
                taken.add(params.paletteIndex to params.number)
            }
            params
        }
    }
}
