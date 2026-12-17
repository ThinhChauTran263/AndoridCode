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

    /** Backend hien thi o Settings -> Runtime Environments trong ban sideload (gom T1/T2A). */
    val VISIBLE_RUNTIME_KINDS: Set<String> = setOf(
        "instant",
        "local_pack",
        "external_termux",
        "proot_linux",
        "avf_linux",
        "remote_ssh",
        "cloud_sandbox",
    )

    val VISIBLE_STORAGE_GROUPS: Set<String> = setOf(
        "rootfs",
        "oci_image",
        "packs",
        "pnpm_store",
        "esm_cache",
        "projects",
    )

    val PREFERENCE_KIND_MAP: Map<String, String> = mapOf(
        "local_pack" to "local_pack",
        "external_termux" to "external_termux",
        "avf_kiri" to "avf_linux",
        "remote_ssh_kiri" to "remote_ssh",
    )

    fun runtimeKindLabel(kind: String): Int? = when (kind) {
        "instant" -> R.string.runtime_kind_instant
        "local_pack" -> R.string.runtime_kind_local_pack
        "external_termux" -> R.string.runtime_kind_external_termux
        "proot_linux" -> R.string.runtime_kind_proot_linux
        "avf_linux" -> R.string.runtime_kind_avf_linux
        "remote_ssh" -> R.string.runtime_kind_remote_ssh
        "cloud_sandbox" -> R.string.runtime_kind_cloud_sandbox
        else -> null
    }

    fun storageGroupLabel(groupId: String): Int? = when (groupId) {
        "rootfs" -> R.string.storage_group_rootfs
        "oci_image" -> R.string.storage_group_oci_image
        "packs" -> R.string.storage_group_packs
        "pnpm_store" -> R.string.storage_group_pnpm_store
        "esm_cache" -> R.string.storage_group_esm_cache
        "projects" -> R.string.storage_group_projects
        else -> null
    }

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
