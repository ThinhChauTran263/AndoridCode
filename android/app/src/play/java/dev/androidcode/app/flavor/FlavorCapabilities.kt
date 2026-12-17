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

    /** Backend duoc phep hien thi o Settings -> Runtime Environments trong ban play. */
    val VISIBLE_RUNTIME_KINDS: Set<String> = setOf("instant", "avf_linux", "remote_ssh", "cloud_sandbox")

    /** Nhom dung luong duoc phep hien thi o Settings -> Storage trong ban play. */
    val VISIBLE_STORAGE_GROUPS: Set<String> = setOf("pnpm_store", "esm_cache", "projects")

    /** Id uu tien backend da luu (AdeViewModel.KNOWN_RUNTIME_BACKENDS) -> kind cua daemon, chi cac kind hien thi. */
    val PREFERENCE_KIND_MAP: Map<String, String> = mapOf(
        "avf_kiri" to "avf_linux",
        "remote_ssh_kiri" to "remote_ssh",
    )

    /** Nhan hien thi; `null` = khong co nhan = khong the render. */
    fun runtimeKindLabel(kind: String): Int? = when (kind) {
        "instant" -> R.string.runtime_kind_instant
        "avf_linux" -> R.string.runtime_kind_avf_linux
        "remote_ssh" -> R.string.runtime_kind_remote_ssh
        "cloud_sandbox" -> R.string.runtime_kind_cloud_sandbox
        else -> null
    }

    fun storageGroupLabel(groupId: String): Int? = when (groupId) {
        "pnpm_store" -> R.string.storage_group_pnpm_store
        "esm_cache" -> R.string.storage_group_esm_cache
        "projects" -> R.string.storage_group_projects
        else -> null
    }

    fun oemBatteryTipStringRes(): Int = R.string.onboarding_oem_tip_generic
}
