package dev.androidcode.app.domain.gateway

import dev.androidcode.app.domain.runtime.RuntimeStatusSnapshot
import dev.androidcode.app.domain.runtime.StorageUsage

/** Cong doc trang thai backend va dung luong that tu daemon (Settings -> Runtime Environments / Storage). */
interface RuntimeSettingsGateway {
    /** `flavor` la `play` hoac `sideload`; daemon chi liet ke PRoot/LocalPack/Termux khi la `sideload`. */
    suspend fun getRuntimeStatus(flavor: String): Result<RuntimeStatusSnapshot>

    suspend fun getStorageUsage(): Result<StorageUsage>

    /** Chi nhom cache duoc phep (daemon tu choi nhom khac). */
    suspend fun clearStorageGroup(groupId: String): Result<Unit>
}
