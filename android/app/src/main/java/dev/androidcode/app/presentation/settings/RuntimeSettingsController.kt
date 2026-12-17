package dev.androidcode.app.presentation.settings

import dev.androidcode.app.domain.gateway.RuntimeSettingsGateway
import dev.androidcode.app.domain.runtime.RuntimeStatusSnapshot
import dev.androidcode.app.domain.runtime.StorageUsage
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class RuntimeSettingsState(
    val status: RuntimeStatusSnapshot? = null,
    val storage: StorageUsage? = null,
    val loading: Boolean = false,
    val statusError: String? = null,
    val storageError: String? = null,
    /** Nhom dang cho nguoi dung xac nhan xoa; chi xoa sau [RuntimeSettingsController.confirmClear]. */
    val pendingClearGroup: String? = null,
    val clearing: Boolean = false,
    val clearError: String? = null,
    val lastCleared: String? = null,
)

/**
 * Dieu phoi man Runtime Environments / Storage. Du lieu chi den tu [RuntimeSettingsGateway] (daemon that);
 * khi that bai thi de `null` + thong bao loi, khong dien gia tri thay the.
 */
class RuntimeSettingsController(
    private val gateway: RuntimeSettingsGateway,
    private val scope: CoroutineScope,
    private val flavor: String,
) {
    private val _state = MutableStateFlow(RuntimeSettingsState())
    val state: StateFlow<RuntimeSettingsState> = _state.asStateFlow()

    fun refresh() {
        scope.launch {
            _state.update { it.copy(loading = true) }
            val status = gateway.getRuntimeStatus(flavor)
            val storage = gateway.getStorageUsage()
            _state.update {
                it.copy(
                    loading = false,
                    status = status.getOrNull(),
                    statusError = status.exceptionOrNull()?.let { e -> e.message ?: e.javaClass.simpleName },
                    storage = storage.getOrNull(),
                    storageError = storage.exceptionOrNull()?.let { e -> e.message ?: e.javaClass.simpleName },
                )
            }
        }
    }

    /** Chi mo hop xac nhan; KHONG xoa gi o buoc nay. Nhom khong clearable bi bo qua. */
    fun requestClear(groupId: String) {
        val group = _state.value.storage?.groups?.firstOrNull { it.groupId == groupId } ?: return
        if (!group.clearable) return
        _state.update { it.copy(pendingClearGroup = groupId, clearError = null, lastCleared = null) }
    }

    fun cancelClear() {
        _state.update { it.copy(pendingClearGroup = null) }
    }

    fun confirmClear() {
        val groupId = _state.value.pendingClearGroup ?: return
        scope.launch {
            _state.update { it.copy(pendingClearGroup = null, clearing = true, clearError = null) }
            val result = gateway.clearStorageGroup(groupId)
            val usage = gateway.getStorageUsage()
            _state.update {
                it.copy(
                    clearing = false,
                    clearError = result.exceptionOrNull()?.let { e -> e.message ?: e.javaClass.simpleName },
                    lastCleared = if (result.isSuccess) groupId else null,
                    storage = usage.getOrNull() ?: it.storage,
                    storageError = usage.exceptionOrNull()?.let { e -> e.message ?: e.javaClass.simpleName },
                )
            }
        }
    }
}
