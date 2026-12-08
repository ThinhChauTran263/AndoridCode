# Interface Contract: `:ui` ↔ `:core` IPC, `SCM_RIGHTS` PTY & Thin JNI

**Feature**: `001-androidcode-mvp` | **Source of Truth**: `proto/androidcode.proto`

---

## 1. Transport & Security Boundary

- **Socket Path**: `${context.filesDir}/run/core.sock`
  - Parent directory `${filesDir}/run` created with mode `0700`.
  - Socket file bound with mode `0600` (stale socket unlinked only after verifying no live PID lock).
- **Peer Authentication**: On every accepted connection, Rust `ac-daemon` calls `getsockopt(fd, SOL_SOCKET, SO_PEERCRED, ...)` and **immediately closes** any connection where `peer_cred.uid != libc::getuid()`.
- **Framing**: Length-prefixed binary stream:
  - Bytes `0..4`: `u32` big-endian payload length (`MAX_FRAME_BYTES = 16 * 1024 * 1024`, configurable constant, never magic inline number).
  - Bytes `4..(4+len)`: Protobuf `ClientEnvelope` (`:ui` → `:core`) or `ServerEnvelope` (`:core` → `:ui`).
- **Handshake**: First frame from `:ui` MUST be `Hello { protocol_version: u32, client_build: string }`; `:core` replies `HelloAck { protocol_version: u32, core_pid: u32, active_sessions: [...] }` or closes with `IncompatibleProtocol`.

---

## 2. Control Plane Messages (`proto/androidcode.proto`)

### 2.1 Client → Core (`SubmissionOp` / `ClientEnvelope`)
| Op | Key Fields | Behavior |
| --- | --- | --- |
| `Subscribe` | `session_id`, `after_seq_id: u64` | Replays all `session_events` with `seq_id > after_seq_id` from SQLite, then streams live events. |
| `WorkspaceCreate` / `WorkspaceList` / `WorkspaceImport` / `WorkspaceExport` | `workspace_id`, `name`, `backend_kind`, `source_fd` / `uri_copy_path` | Manages workspaces inside `$HOME/projects/`. |
| `SessionCreate` / `PromptSubmit` / `TurnCancel` | `session_id`, `provider_profile_id`, `prompt_text`, `attachments[]` | Enqueues into `SessionActor` `SQ`. `TurnCancel` triggers `CancellationToken` + `kill(-pgid, SIGTERM/SIGKILL)`. |
| `ApprovalRespond` | `request_id`, `decision` (`ALLOW_ONCE` / `ALLOW_SESSION` / `DENY`) | Unblocks paused `ToolOrchestrator`. |
| `CheckpointDiffGet` / `CheckpointRollback` | `checkpoint_id` | Returns unified diff or atomically restores shadow Git tree to workspace. |
| `PtyCreate` / `PtyAttach` / `PtyResize` / `PtySignal` / `PtyClose` | `pty_id`, `workspace_id`, `cols`, `rows`, `signal` | `PtyAttach` triggers an `SCM_RIGHTS` FD transfer on the same socket. |
| `PackInstall` / `PackStatusList` | `pack_name` (`base`/`node`/`python`) | Downloads, verifies Ed25519 + SHA-256, extracts atomically. |
| `PreviewConsoleEvent` / `PreviewScreenshotReply` | `workspace_id`, `level`, `message`, `url`, `line`, `jpeg_bytes` | Feeds WebView runtime errors & visual snapshots into `:core` for Agent inspection. |
| `ProviderProfileUpsert` / `ProviderProfileTest` | `profile` (metadata + `credential_ref`) | Saves non-secret profile in SQLite and runs live connectivity test. |
| `GitStatusGet` / `GitDiffGet` / `GitCommit` | `workspace_id`, `message`, `paths[]` | Executes `git` CLI wrapper inside `ExecutionBackend`. |

### 2.2 Core → Client (`ServerEvent` / `ServerEnvelope`)
Every session-scoped event carries `seq_id: u64`, `session_id: string`, `turn_id: string`, `timestamp_ms: i64`:
- `SessionStateChanged { state }`
- `AssistantDelta { text_chunk, reasoning_chunk }`
- `ToolCallStarted { call_id, tool_name, arguments_summary }`
- `ToolCallOutputDelta { call_id, stream_chunk }`
- `ToolCallCompleted { call_id, exit_code, truncated, output_summary }`
- `ApprovalRequested { request_id, tool_name, summary, cwd, risk_level }`
- `CheckpointCreated { checkpoint_id, files_changed, lines_added, lines_removed, files[] }`
- `PtyAttached { pty_id, history_replay_bytes }` *(paired with ancillary `SCM_RIGHTS` FD)*
- `PtyExited { pty_id, exit_code, suspected_phantom_kill: bool }`
- `DevServerPortsUpdated { workspace_id, ports[] }`
- `PackInstallProgress { pack_name, stage, bytes_done, bytes_total, error_code }`
- `PreviewScreenshotRequested { request_id, max_width_px }`
- `SystemWarning { kind` (`THERMAL_THROTTLE` / `LOW_MEMORY` / `NETWORK_OFFLINE` / `PHANTOM_KILL`), `detail_key }`

---

## 3. PTY Zero-Copy `SCM_RIGHTS` Handshake

1. `:ui` opens a dedicated `LocalSocket` (or uses control socket) and sends `PtyAttach { pty_id }`.
2. `ac-pty` creates `socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC)` → `(core_end, ui_end)`.
3. `ac-pty` registers `core_end` as an active consumer of the PTY's async tee pump (pre-flushing the latest 64 KB of the 512 KB ring buffer so scrollback appears immediately).
4. `ac-daemon` sends a 1-byte marker frame accompanied by `ui_end` via `sendfd::SendWithFd` (`SCM_RIGHTS`), then immediately closes its own handle to `ui_end`.
5. `:ui` calls `localSocket.getAncillaryFileDescriptors()`, passes the received `FileDescriptor` directly to `terminal-emulator-ext`'s patched `TerminalSession` I/O threads, and never routes terminal bytes through Protobuf or JNI.

---

## 4. Thin `:core` JNI Lifecycle Contract (`ac-android-jni`)

Loaded **only** inside `CoreForegroundService` (`android:process=":core"`). Exposes exactly 6 native methods:

```kotlin
internal object CoreNativeBridge {
    external fun nativeStartCore(
        filesDir: String,
        cacheDir: String,
        nativeLibDir: String,
        socketPath: String,
        appId: String
    ): Int

    external fun nativeStopCore()
    external fun nativePushCaCertsDer(certsDer: Array<ByteArray>): Int
    external fun nativePutSecret(credentialRef: String, secretUtf8: ByteArray): Int
    external fun nativeDeleteSecret(credentialRef: String): Int
    external fun nativeNotifySystemState(thermalStatus: Int, isNetworkAvailable: Boolean, availMemMb: Int)
}
```
- `secretUtf8` arrays are immediately overwritten with zeros on both Kotlin (`fill(0)`) and Rust (`Zeroize`) sides after ingestion into the in-memory `SecretStore`.
