package dev.androidcode.avatars

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class EvolutionEngineTest {

    private val now = 1_765_800_000_000L

    @Test
    fun levelsRequireBothXpAndMilestone() {
        // High XP alone without tasks stays Level 0
        val xpOnly = EvolutionEngine.computeEvolution(BotStats(xp = 9000, lastActiveAt = now), now)
        assertEquals(0, xpOnly.level)

        // Level 1: XP >= 100 AND tasksDone >= 5
        val l1 = EvolutionEngine.computeEvolution(BotStats(xp = 100, tasksDone = 5, lastActiveAt = now), now)
        assertEquals(1, l1.level)
        assertEquals("Tập Sự", l1.levelNameVi)

        // Level 2: XP >= 400 AND testsPassed >= 20
        val l2 = EvolutionEngine.computeEvolution(BotStats(xp = 400, testsPassed = 20, lastActiveAt = now), now)
        assertEquals(2, l2.level)

        // Level 3: XP >= 1200 AND bugsFixed >= 10
        val l3 = EvolutionEngine.computeEvolution(BotStats(xp = 1200, bugsFixed = 10, lastActiveAt = now), now)
        assertEquals(3, l3.level)
        assertTrue(MedalId.BUG in l3.earnedMedals)

        // Level 4: XP >= 3000 AND streakDays >= 7
        val l4 = EvolutionEngine.computeEvolution(BotStats(xp = 3000, streakDays = 7, lastActiveAt = now), now)
        assertEquals(4, l4.level)
        assertEquals(2, l4.streakGlowTier)

        // Level 5: XP >= 8000 AND streakDays >= 30
        val l5 = EvolutionEngine.computeEvolution(BotStats(xp = 8000, streakDays = 30, lastActiveAt = now), now)
        assertEquals(5, l5.level)
        assertEquals("Huyền Thoại Vàng", l5.levelNameVi)
        assertEquals(3, l5.streakGlowTier)
    }

    @Test
    fun dustFadedHibernation_followTimeDecaySpec() {
        val day = EvolutionEngine.DAY_MILLIS

        val fresh = EvolutionEngine.computeEvolution(BotStats(lastActiveAt = now - 2 * day), now)
        assertEquals(0, fresh.dustLevel)
        assertFalse(fresh.hibernating)

        val dusty = EvolutionEngine.computeEvolution(BotStats(lastActiveAt = now - 5 * day), now)
        assertEquals(1, dusty.dustLevel)
        assertFalse(dusty.hibernating)

        val faded = EvolutionEngine.computeEvolution(BotStats(lastActiveAt = now - 14 * day), now)
        assertEquals(2, faded.dustLevel)
        assertFalse(faded.hibernating)

        val hibernating = EvolutionEngine.computeEvolution(BotStats(lastActiveAt = now - 35 * day), now)
        assertEquals(2, hibernating.dustLevel)
        assertTrue(hibernating.hibernating)
    }

    @Test
    fun medalsAreCappedAtThreeVisible_andDisableToggleResetsEvolution() {
        val allStats = BotStats(
            xp = 9000,
            tasksDone = 50,
            testsPassed = 100,
            bugsFixed = 20,
            releases = 10,
            reviews = 40,
            nightTasks = 15,
            streakDays = 35,
            lastActiveAt = now,
        )
        val evo = EvolutionEngine.computeEvolution(allStats, now)
        assertEquals(5, evo.earnedMedals.size)
        assertEquals(3, evo.visibleMedals.size)

        val disabledEvo = EvolutionEngine.computeEvolution(allStats.copy(evolutionEnabled = false), now)
        assertEquals(EvolutionState.DEFAULT, disabledEvo)
    }
}
