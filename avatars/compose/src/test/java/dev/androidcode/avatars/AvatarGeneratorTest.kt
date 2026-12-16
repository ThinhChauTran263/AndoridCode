package dev.androidcode.avatars

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.BufferedReader
import java.io.InputStreamReader
import kotlin.system.measureNanoTime

class AvatarGeneratorTest {

    private data class GoldenRow(
        val role: String,
        val promptHash: String,
        val repo: String,
        val id: String,
        val seedHex: String,
        val figure: String,
        val palette: Int,
        val pattern: String,
        val number: Int?,
        val accessory: String,
        val base: Int,
        val captain: Boolean,
    )

    private fun loadJsGoldenVectors(): List<GoldenRow> {
        val stream = requireNotNull(
            javaClass.classLoader?.getResourceAsStream("js_golden_10000.tsv"),
        ) { "Missing test resource js_golden_10000.tsv — run `node avatars/tools/export_js_golden.mjs`" }
        return BufferedReader(InputStreamReader(stream, Charsets.UTF_8)).useLines { seq ->
            seq.drop(1).filter { it.isNotBlank() }.map { line ->
                val cols = line.split('\t')
                require(cols.size == 12) { "Expected 12 columns, got ${cols.size}: $line" }
                GoldenRow(
                    role = cols[0],
                    promptHash = cols[1],
                    repo = cols[2],
                    id = cols[3],
                    seedHex = cols[4],
                    figure = cols[5],
                    palette = cols[6].toInt(),
                    pattern = cols[7],
                    number = cols[8].takeUnless { it == "null" }?.toInt(),
                    accessory = cols[9],
                    base = cols[10].toInt(),
                    captain = cols[11].toBooleanStrict(),
                )
            }.toList()
        }
    }

    @Test
    fun tenThousandSeeds_are100PercentDeterministicAcrossTwoRuns_andMatchBibleHtmlJs() {
        val golden = loadJsGoldenVectors()
        assertEquals("Golden JS suite must contain exactly 10,000 seeds", 10_000, golden.size)

        val fixedNow = 1_765_800_000_000L
        val run1 = ArrayList<AvatarParams>(golden.size)
        val run2 = ArrayList<AvatarParams>(golden.size)

        val elapsedNsRun1 = measureNanoTime {
            for (row in golden) {
                val cfg = BotConfig(
                    botId = row.id,
                    role = row.role,
                    systemPromptHash = row.promptHash,
                    repoId = row.repo,
                )
                run1.add(AvatarGenerator.generateAvatar(cfg, nowMillis = fixedNow))
            }
        }
        val elapsedNsRun2 = measureNanoTime {
            for (row in golden) {
                val cfg = BotConfig(
                    botId = row.id,
                    role = row.role,
                    systemPromptHash = row.promptHash,
                    repoId = row.repo,
                )
                run2.add(AvatarGenerator.generateAvatar(cfg, nowMillis = fixedNow))
            }
        }

        // 1. Determinism across 2 runs: 10,000 / 10,000 identical
        for (i in golden.indices) {
            assertEquals("Run 1 vs Run 2 mismatch at index $i", run1[i], run2[i])
        }

        // 2. Bit-for-bit parity against Bible HTML JS reference across all 10,000 seeds
        for (i in golden.indices) {
            val expected = golden[i]
            val actual = run1[i]
            assertEquals("seed mismatch at #$i", expected.seedHex, actual.seed.toString(16))
            assertEquals("figure mismatch at #$i", expected.figure, actual.figure.slug)
            assertEquals("palette mismatch at #$i", expected.palette, actual.paletteIndex)
            assertEquals("pattern mismatch at #$i", expected.pattern, actual.pattern.slug)
            assertEquals("number mismatch at #$i", expected.number, actual.number)
            assertEquals("accessory mismatch at #$i", expected.accessory, actual.accessory.slug)
            assertEquals("base mismatch at #$i", expected.base, actual.baseIndex)
            assertEquals("captain mismatch at #$i", expected.captain, actual.captain)
        }

        // 3. Sanity check distribution diversity across 10,000 generated bots
        val uniqueCombos = run1.map {
            "${it.figure}|${it.paletteIndex}|${it.pattern}|${it.number}|${it.accessory}|${it.baseIndex}"
        }.toSet().size
        assertTrue("Expected rich diversity (>5000 unique combos), got $uniqueCombos", uniqueCombos > 5000)

        println(
            "DETERMINISM_BENCHMARK: 10000 seeds matched JS 100% | " +
                "run1=${elapsedNsRun1 / 1_000_000.0}ms | run2=${elapsedNsRun2 / 1_000_000.0}ms | " +
                "uniqueCombos=$uniqueCombos",
        )
    }

    @Test
    fun resolveCollision_probesNextFreeNumberWithoutDuplicatesOrNegativeModulo() {
        // Free-number collision + wrap-around 99 -> 12
        val takenWrap = setOf(3 to 99, 3 to 12, 3 to 13)
        assertEquals(14, AvatarGenerator.resolveCollision(3, 99, takenWrap))

        // Fixed role number (< 12) collision safely jumps into free pool 12..99 (no negative modulo!)
        val takenFixed = setOf(4 to 1, 4 to 12)
        assertEquals(13, AvatarGenerator.resolveCollision(4, 1, takenFixed))

        // Unnumbered roles remain null
        assertNull(AvatarGenerator.resolveCollision(0, null, setOf(0 to 12)))

        // Full workspace deduplication: 60 bots sharing same repo and colliding role
        val bots = (0 until 60).map { i ->
            BotConfig(
                botId = "worker-$i",
                role = "subagent",
                systemPromptHash = "same-prompt",
                repoId = "workspace-alpha",
                paletteOverride = 5, // force all 60 onto same palette to stress collision probing!
            )
        }
        val avatars = AvatarGenerator.generateWorkspaceAvatars(bots, nowMillis = 1_000_000L)
        val pairs = avatars.map { it.paletteIndex to it.number }
        assertEquals("Every bot in workspace must have a unique (palette, number)", 60, pairs.toSet().size)
        assertTrue(avatars.all { it.number != null && it.number in 12..99 })
        // Same repo -> identical base index for whole squad
        assertEquals(1, avatars.map { it.baseIndex }.toSet().size)
    }

    @Test
    fun userOverrides_alwaysWinOverHash() {
        val baseBot = BotConfig(
            botId = "override-1",
            role = "coder",
            systemPromptHash = "abc",
            repoId = "repo-1",
        )
        val hashed = AvatarGenerator.generateAvatar(baseBot)
        val overridden = AvatarGenerator.generateAvatar(
            baseBot.copy(
                avatarSeed = 0x123456789ABCDEF0UL,
                paletteOverride = 11,
                numberOverride = 77,
                accessoryOverride = Accessory.KHAN_CO_VU.ordinal,
            ),
        )
        assertEquals(0x123456789ABCDEF0UL, overridden.seed)
        assertEquals(11, overridden.paletteIndex)
        assertEquals(77, overridden.number)
        assertEquals(Accessory.KHAN_CO_VU, overridden.accessory)
        assertNotEquals(hashed.seed, overridden.seed)
    }

    @Test
    fun staticMotionFrame_andAccessibility_matchSpec() {
        val bot = AvatarGenerator.generateAvatar(
            BotConfig(botId = "a11y-1", name = "Deploy Bot", role = "deployer", state = BotState.WORKING),
        )
        assertEquals("Deploy Bot — Đang làm", bot.contentDescription())

        val disabledBot = bot.copy(disabled = true)
        assertEquals(BotState.SLEEPING, disabledBot.effectiveState)
        assertEquals("Deploy Bot — Tạm tắt", disabledBot.contentDescription())

        val disabledFrame = staticMotionFrame(BotState.WORKING, disabled = true)
        assertEquals(BotState.SLEEPING, disabledFrame.displayState)
        assertEquals(0.40f, disabledFrame.overallAlpha, 0.001f)

        val widgetItem = WidgetBotItem("Tiền Đạo", variantSlug = "tien-dao", state = BotState.WORKING, number = 9)
        assertEquals("avatar_doi-hinh_tien-dao_working_96.webp", widgetItem.webpAssetName(96))
        assertNotNull(DoiHinhPaths.VIEWBOX)
        assertFalse(AvatarTokens.PALETTES.size != 16)
        assertEquals(8, AvatarTokens.BASES.size)
    }
}
