package dev.androidcode.app.flavor

import dev.androidcode.app.R

/**
 * Flavor-specific runtime capabilities for the `play` distribution (`targetSdk = 35`),
 * prepared for remote SSH / Android Virtualization Framework (AVF) execution backends
 * without bundling local native toolchains.
 */
object FlavorCapabilities {
    const val SUPPORTS_LOCAL_RUNTIME_PACKS: Boolean = false
    const val FLAVOR_LABEL: String = "play"

    fun oemBatteryTipStringRes(): Int = R.string.onboarding_oem_tip_generic
}
