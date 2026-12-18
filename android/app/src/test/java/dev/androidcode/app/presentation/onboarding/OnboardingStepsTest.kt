package dev.androidcode.app.presentation.onboarding

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * BUG-15 (S3): the play Onboarding hides step 2 (Local Runtime Packs) but the titles had hardcoded numbers,
 * so the screen read "1." then "3.". Numbers must follow the steps actually shown.
 */
class OnboardingStepsTest {

    @Test
    fun `without local runtime packs the visible steps are numbered 1 and 2 with no gap`() {
        val steps = OnboardingSteps.visible(supportsLocalRuntimePacks = false)
        assertEquals(listOf(OnboardingStep.PROVIDER, OnboardingStep.PROCESS_KILLS), steps.map { it.step })
        assertEquals(listOf(1, 2), steps.map { it.number })
    }

    @Test
    fun `with local runtime packs all three steps are numbered 1 2 3 in order`() {
        val steps = OnboardingSteps.visible(supportsLocalRuntimePacks = true)
        assertEquals(
            listOf(OnboardingStep.PROVIDER, OnboardingStep.RUNTIME_PACKS, OnboardingStep.PROCESS_KILLS),
            steps.map { it.step },
        )
        assertEquals(listOf(1, 2, 3), steps.map { it.number })
    }

    @Test
    fun `step title strings carry no hardcoded number prefix in any locale or flavor`() {
        val files = listOf(
            "src/main/res/values/strings.xml",
            "src/main/res/values-vi/strings.xml",
            "src/play/res/values/strings_flavor_play.xml",
            "src/play/res/values-vi/strings_flavor_play.xml",
            "src/sideload/res/values/strings_flavor_sideload.xml",
            "src/sideload/res/values-vi/strings_flavor_sideload.xml",
        )
        val title = Regex("""<string name="onboarding_step[123]_title">([^<]*)</string>""")
        val numberPrefix = Regex("""^\s*\d+\s*[.)]""")
        var seen = 0
        files.forEach { path ->
            val file = File(path)
            assertTrue("missing resource file $path (cwd=${File(".").absolutePath})", file.exists())
            title.findAll(file.readText()).forEach { m ->
                seen++
                assertFalse("$path: '${m.groupValues[1]}'", numberPrefix.containsMatchIn(m.groupValues[1]))
            }
        }
        assertEquals("expected 8 step titles (step1+step3 x 2 locales in main, step2 x 2 locales x 2 flavors)", 8, seen)
    }
}
