package dev.androidcode.app.flavor

import android.os.Build
import dev.androidcode.app.R

/**
 * Flavor-specific runtime capabilities for the `sideload` distribution (`targetSdk = 28`),
 * enabling curated on-device Termux runtime packs (`base`, `node`, `python`) and OEM
 * Phantom Process Killer onboarding guidance.
 */
object FlavorCapabilities {
    const val SUPPORTS_LOCAL_RUNTIME_PACKS: Boolean = true
    const val FLAVOR_LABEL: String = "sideload"

    fun oemBatteryTipStringRes(): Int {
        val mfr = (Build.MANUFACTURER ?: "").lowercase()
        return when {
            mfr.contains("xiaomi") || mfr.contains("redmi") || mfr.contains("poco") ->
                R.string.onboarding_oem_tip_xiaomi
            mfr.contains("samsung") ->
                R.string.onboarding_oem_tip_samsung
            mfr.contains("oppo") || mfr.contains("vivo") || mfr.contains("oneplus") || mfr.contains("realme") ->
                R.string.onboarding_oem_tip_oppo
            else ->
                R.string.onboarding_oem_tip_generic
        }
    }
}
