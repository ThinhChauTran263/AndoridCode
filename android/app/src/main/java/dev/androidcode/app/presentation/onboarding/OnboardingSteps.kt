package dev.androidcode.app.presentation.onboarding

/** Onboarding steps in display order. [RUNTIME_PACKS] exists only when the flavor supports Local Runtime Packs. */
enum class OnboardingStep { PROVIDER, RUNTIME_PACKS, PROCESS_KILLS }

data class NumberedOnboardingStep(val step: OnboardingStep, val number: Int)

/**
 * BUG-15: step numbers follow the steps actually shown (play hides [OnboardingStep.RUNTIME_PACKS]), so the
 * list never reads "1." then "3.". Titles in strings.xml carry no number; the UI formats `number. title`.
 */
object OnboardingSteps {
    fun visible(supportsLocalRuntimePacks: Boolean): List<NumberedOnboardingStep> =
        OnboardingStep.entries
            .filter { it != OnboardingStep.RUNTIME_PACKS || supportsLocalRuntimePacks }
            .mapIndexed { index, step -> NumberedOnboardingStep(step, index + 1) }

    /** Display number of [step], or `null` when the step is hidden for this flavor. */
    fun numberOf(step: OnboardingStep, supportsLocalRuntimePacks: Boolean): Int? =
        visible(supportsLocalRuntimePacks).firstOrNull { it.step == step }?.number
}
