package dev.androidcode.app.domain.runtime

import java.util.Locale

/** Trang thai that cua mot backend, parse tu chuoi `state` daemon tra ve (snake_case cua RuntimeBackendStatus). */
enum class RuntimeState {
    READY,
    NEEDS_SETUP,
    INSTALLING,
    DEGRADED,
    UNAVAILABLE,
    ERROR,
    UNKNOWN,
    ;

    companion object {
        /** Chi chuoi `ready` chinh xac moi thanh READY; moi gia tri la khong bao gio duoc nang len READY. */
        fun parse(raw: String): RuntimeState = when (raw) {
            "ready" -> READY
            "needs_setup" -> NEEDS_SETUP
            "installing" -> INSTALLING
            "degraded" -> DEGRADED
            "unavailable" -> UNAVAILABLE
            "error" -> ERROR
            else -> UNKNOWN
        }
    }
}

data class RuntimeBackendInfo(
    val kind: String,
    val state: RuntimeState,
    val detail: String,
    val steps: List<String>,
    val stage: String,
    val progress: Float,
)

data class RuntimeStatusSnapshot(
    val backends: List<RuntimeBackendInfo>,
    val uidProcessCount: Int,
    val processWarnThreshold: Int,
    val processBlockThreshold: Int,
    /** So tien trinh bi SIGKILL tu ben ngoai (nghi Phantom Process Killer / LMK) do supervisor dem that. */
    val externalKillCount: Long = 0L,
)

data class StorageGroupUsage(
    val groupId: String,
    val bytes: Long,
    val exists: Boolean,
    val clearable: Boolean,
)

/** `freeKnown=false` khi nen tang khong bao duoc dung luong trong; khi do khong suy dien gia tri. */
data class StorageUsage(
    val groups: List<StorageGroupUsage>,
    val freeBytes: Long,
    val totalBytes: Long,
    val freeKnown: Boolean,
)

enum class RuntimeBannerKind {
    PHANTOM_KILLER,
    STORAGE_LOW,
    SUGGEST_TIER_SWITCH,
}

data class RuntimeBanner(
    val kind: RuntimeBannerKind,
    val suggestedKind: String? = null,
)

/** Logic thuan (khong Android) cho man Runtime Environments / Storage. */
object RuntimeEnvironmentsModel {
    /** Nguong toi thieu de cai goi base theo thiet ke (500 MiB). */
    const val MIN_FREE_FOR_BASE_INSTALL_BYTES: Long = 500L * 1024 * 1024

    private const val INSTANT_KIND = "instant"

    /** Chi giu cac backend nam trong tap hien thi cua flavor; trang thai giu nguyen theo daemon. */
    fun rows(snapshot: RuntimeStatusSnapshot?, visibleKinds: Set<String>): List<RuntimeBackendInfo> =
        snapshot?.backends.orEmpty().filter { it.kind in visibleKinds }

    fun storageRows(usage: StorageUsage?, visibleGroups: Set<String>): List<StorageGroupUsage> =
        usage?.groups.orEmpty().filter { it.groupId in visibleGroups }

    /**
     * Banner dua tren tin hieu that:
     * - PHANTOM_KILLER: supervisor da dem SIGKILL ngoai (`externalKillSuspected`) hoac so process cua UID
     *   cham nguong canh bao do daemon bao (`processWarnThreshold`).
     * - STORAGE_LOW: dung luong trong DA BIET va < [MIN_FREE_FOR_BASE_INSTALL_BYTES].
     * - SUGGEST_TIER_SWITCH: backend uu tien khong READY va co backend khac (hien thi, khong phai instant)
     *   dang READY that.
     */
    fun banners(
        snapshot: RuntimeStatusSnapshot?,
        storage: StorageUsage?,
        preferredKind: String,
        externalKillSuspected: Boolean,
        visibleKinds: Set<String>,
    ): List<RuntimeBanner> {
        val out = mutableListOf<RuntimeBanner>()
        val processPressure = snapshot != null &&
            snapshot.processWarnThreshold > 0 &&
            snapshot.uidProcessCount >= snapshot.processWarnThreshold
        if (externalKillSuspected || processPressure) {
            out += RuntimeBanner(RuntimeBannerKind.PHANTOM_KILLER)
        }
        if (storage != null && storage.freeKnown && storage.freeBytes < MIN_FREE_FOR_BASE_INSTALL_BYTES) {
            out += RuntimeBanner(RuntimeBannerKind.STORAGE_LOW)
        }
        if (snapshot != null && preferredKind.isNotBlank()) {
            val preferred = snapshot.backends.firstOrNull { it.kind == preferredKind }
            if (preferred != null && preferred.state != RuntimeState.READY) {
                val candidate = snapshot.backends.firstOrNull {
                    it.kind in visibleKinds &&
                        it.kind != preferredKind &&
                        it.kind != INSTANT_KIND &&
                        it.state == RuntimeState.READY
                }
                if (candidate != null) {
                    out += RuntimeBanner(RuntimeBannerKind.SUGGEST_TIER_SWITCH, candidate.kind)
                }
            }
        }
        return out
    }

    /** Dinh dang dung luong de hien thi (binary units). */
    fun formatBytes(bytes: Long): String {
        if (bytes < 1024L) return "$bytes B"
        val units = arrayOf("KB", "MB", "GB", "TB")
        var value = bytes.toDouble()
        var idx = -1
        while (value >= 1024.0 && idx < units.lastIndex) {
            value /= 1024.0
            idx++
        }
        return String.format(Locale.US, "%.1f %s", value, units[idx])
    }
}
