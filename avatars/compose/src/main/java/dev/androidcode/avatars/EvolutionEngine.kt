package dev.androidcode.avatars

/**
 * Pure, deterministic evolution calculator (`computeEvolution`) per Bible Section 4.
 *
 * Rules:
 * - Level 0..5 ONLY advances when BOTH XP and the milestone gate of that tier are met
 *   (preventing artificial XP farming).
 * - Highest satisfied tier (5 down to 0) determines level so specialist bots (e.g. Planner
 *   with high XP + streak) can still progress without being blocked by an unrelated metric.
 * - Time decay: 3..7 idle days -> dust (1), >7 idle days -> faded (2), >30 idle days -> hibernating.
 * - Up to 3 medals displayed on avatar (ordered by most distinctive/recent milestones).
 * - When `stats.evolutionEnabled == false`, returns [EvolutionState.DEFAULT].
 */
object EvolutionEngine {

    const val DAY_MILLIS: Long = 86_400_000L

    // Suggested XP rewards (Bible Section 4.1)
    const val XP_TASK_DONE = 10
    const val XP_TEST_PASS = 2
    const val XP_BUG_FIXED = 15
    const val XP_RELEASE = 25
    const val XP_REVIEW = 5

    val LEVEL_NAMES_VI: List<String> = listOf(
        "Tân Binh",          // 0
        "Tập Sự",            // 1
        "Chính Thức",        // 2
        "Kỳ Cựu",            // 3
        "Huyền Thoại",       // 4
        "Huyền Thoại Vàng",  // 5
    )

    fun computeSuggestedXp(stats: BotStats): Int =
        stats.tasksDone * XP_TASK_DONE +
            stats.testsPassed * XP_TEST_PASS +
            stats.bugsFixed * XP_BUG_FIXED +
            stats.releases * XP_RELEASE +
            stats.reviews * XP_REVIEW

    /**
     * Pure evolution state computation for unit testing and Room cache sync.
     */
    fun computeEvolution(
        stats: BotStats,
        nowMillis: Long = System.currentTimeMillis(),
    ): EvolutionState {
        if (!stats.evolutionEnabled) {
            return EvolutionState.DEFAULT
        }

        val level = when {
            stats.xp >= 8000 && stats.streakDays >= 30 -> 5
            stats.xp >= 3000 && stats.streakDays >= 7  -> 4
            stats.xp >= 1200 && stats.bugsFixed >= 10  -> 3
            stats.xp >= 400  && stats.testsPassed >= 20 -> 2
            stats.xp >= 100  && stats.tasksDone >= 5   -> 1
            else -> 0
        }

        val idleDays: Long = if (stats.lastActiveAt <= 0L || nowMillis <= stats.lastActiveAt) {
            0L
        } else {
            (nowMillis - stats.lastActiveAt) / DAY_MILLIS
        }

        val dustLevel = when {
            idleDays > 7L -> 2
            idleDays >= 3L -> 1
            else -> 0
        }
        val hibernating = idleDays > 30L

        val streakGlowTier = when {
            stats.streakDays >= 30 -> 3
            stats.streakDays >= 7 -> 2
            stats.streakDays >= 3 -> 1
            else -> 0
        }

        val medals = buildList {
            if (stats.streakDays >= 7) add(MedalId.STREAK)
            if (stats.releases >= 5) add(MedalId.RELEASE)
            if (stats.bugsFixed >= 10) add(MedalId.BUG)
            if (stats.reviews >= 20) add(MedalId.REVIEW)
            if (stats.nightTasks >= 10) add(MedalId.NIGHT)
        }

        return EvolutionState(
            level = level,
            levelNameVi = LEVEL_NAMES_VI[level],
            dustLevel = dustLevel,
            hibernating = hibernating,
            streakGlowTier = streakGlowTier,
            earnedMedals = medals,
            visibleMedals = medals.take(3),
        )
    }
}
