# Data Model: AndroidCode Phase 0 & Phase 1 MVP

**Feature**: `001-androidcode-mvp` | **Date**: 2026-12-08
**Persistence Engine**: SQLite 3 (WAL mode, `foreign_keys = ON`, `synchronous = NORMAL`) stored at `${filesDir}/db/androidcode.db`, managed by `rust/crates/ac-storage/`. Secrets are NEVER stored in SQLite; they reside exclusively in Android Keystore (`AES-256-GCM`) referenced by opaque `credential_ref` keys.

---

## 1. Relational Schema & Validation Rules

### 1.1 `workspaces`
Represents a coding project managed by AndroidCode.

| Field | Type | Constraints | Description |
| --- | --- | --- | --- |
| `id` | `TEXT` (UUIDv7) | `PRIMARY KEY` | Unique workspace identifier |
| `name` | `TEXT` | `NOT NULL`, length 1–120 | User-visible workspace name |
| `root_path` | `TEXT` | `NOT NULL UNIQUE` | Canonical absolute path inside `$HOME/projects/` (or remote URI for Phase 3) |
| `backend_kind` | `TEXT` | `NOT NULL CHECK (backend_kind IN ('local_pack','external_termux','avf_linux','remote_ssh'))` | Active `ExecutionBackend` variant |
| `created_at_ms` | `INTEGER` | `NOT NULL` | Epoch milliseconds |
| `last_opened_at_ms` | `INTEGER` | `NOT NULL` | Epoch milliseconds, indexed descending |

### 1.2 `provider_profiles`
Represents a configured LLM API provider connection (metadata only — zero secrets).

| Field | Type | Constraints | Description |
| --- | --- | --- | --- |
| `id` | `TEXT` (UUIDv7) | `PRIMARY KEY` | Unique profile identifier |
| `display_name` | `TEXT` | `NOT NULL`, length 1–80 | User-visible label |
| `provider_kind` | `TEXT` | `NOT NULL CHECK (provider_kind IN ('zcode','openai','anthropic','gemini','custom_openai','graphrag'))` | Provider adapter selector |
| `base_url` | `TEXT` | `NOT NULL`, valid `https://` URL (or `http://127.0.0.1` local proxy only) | API endpoint |
| `auth_mode` | `TEXT` | `NOT NULL CHECK (auth_mode IN ('api_key','oauth_pkce','custom_header'))` | Authentication strategy |
| `credential_ref` | `TEXT` | `NOT NULL` | Opaque lookup key inside Android Keystore |
| `default_model` | `TEXT` | `NOT NULL`, length 1–128 | Configured model identifier |
| `extra_config_json` | `TEXT` | `NOT NULL DEFAULT '{}'` | Valid JSON object for provider-specific non-secret flags |
| `is_default` | `INTEGER` | `NOT NULL DEFAULT 0 CHECK (is_default IN (0,1))` | Active default profile |

### 1.3 `agent_sessions`
Represents a coding conversation bound to a workspace.

| Field | Type | Constraints | Description |
| --- | --- | --- | --- |
| `id` | `TEXT` (UUIDv7) | `PRIMARY KEY` | Unique session identifier |
| `workspace_id` | `TEXT` | `NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE` | Owning workspace |
| `provider_profile_id` | `TEXT` | `NOT NULL REFERENCES provider_profiles(id)` | Active provider profile |
| `title` | `TEXT` | `NOT NULL`, length 1–200 | Session title |
| `state` | `TEXT` | `NOT NULL CHECK (state IN ('idle','streaming','waiting_approval','executing_tool','interrupted','cancelled','error'))` | Current actor state |
| `last_seq_id` | `INTEGER` | `NOT NULL DEFAULT 0` | Highest committed `session_events.seq_id` |
| `input_tokens_total` | `INTEGER` | `NOT NULL DEFAULT 0` | Cumulative prompt tokens |
| `output_tokens_total` | `INTEGER` | `NOT NULL DEFAULT 0` | Cumulative completion tokens |
| `session_auto_approve_shell` | `INTEGER` | `NOT NULL DEFAULT 0 CHECK (session_auto_approve_shell IN (0,1))` | Whether user enabled "Allow for Session" |
| `updated_at_ms` | `INTEGER` | `NOT NULL` | Epoch milliseconds |

### 1.4 `session_events`
Immutable, append-only event stream powering lossless UI reconnect & replay.

| Field | Type | Constraints | Description |
| --- | --- | --- | --- |
| `seq_id` | `INTEGER` | `PRIMARY KEY AUTOINCREMENT` | Strictly monotonic global/session replay cursor |
| `session_id` | `TEXT` | `NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE` | Owning session |
| `turn_id` | `TEXT` | `NOT NULL` | Turn correlation UUID |
| `event_kind` | `TEXT` | `NOT NULL` | Enum matching `proto/androidcode.proto` `Event` oneof |
| `payload_proto` | `BLOB` | `NOT NULL` | Serialized Protobuf `Event` payload |
| `created_at_ms` | `INTEGER` | `NOT NULL` | Epoch milliseconds |

Index: `CREATE INDEX idx_session_events_replay ON session_events(session_id, seq_id);`

### 1.5 `approval_requests`
Audit log and active queue for privileged tool requests.

| Field | Type | Constraints | Description |
| --- | --- | --- | --- |
| `id` | `TEXT` (UUIDv7) | `PRIMARY KEY` | Request identifier |
| `session_id` | `TEXT` | `NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE` | Owning session |
| `turn_id` | `TEXT` | `NOT NULL` | Originating turn |
| `tool_name` | `TEXT` | `NOT NULL` | Tool name (`shell_exec`, `write_file`, etc.) |
| `summary` | `TEXT` | `NOT NULL` | Exact command or target path shown to user |
| `cwd` | `TEXT` | `NOT NULL` | Canonical execution directory |
| `risk_level` | `TEXT` | `NOT NULL CHECK (risk_level IN ('low','medium','high'))` | Computed risk tier |
| `decision` | `TEXT` | `NOT NULL CHECK (decision IN ('pending','allow_once','allow_session','deny','expired'))` | Resolution status |
| `created_at_ms` | `INTEGER` | `NOT NULL` | Epoch milliseconds |
| `resolved_at_ms` | `INTEGER` | `NULL` | Resolution timestamp |

### 1.6 `turn_checkpoints`
Pre-modification workspace snapshots enabling 1-tap rollback.

| Field | Type | Constraints | Description |
| --- | --- | --- | --- |
| `id` | `TEXT` (UUIDv7) | `PRIMARY KEY` | Checkpoint identifier |
| `session_id` | `TEXT` | `NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE` | Owning session |
| `turn_id` | `TEXT` | `NOT NULL UNIQUE` | Turn that mutated workspace files |
| `tree_oid` | `TEXT` | `NOT NULL` | Shadow Git tree SHA-1/SHA-256 object ID inside `.androidcode/checkpoints/` |
| `files_changed_count` | `INTEGER` | `NOT NULL DEFAULT 0` | Number of modified/added/deleted files |
| `lines_added` | `INTEGER` | `NOT NULL DEFAULT 0` | Total lines added in turn |
| `lines_removed` | `INTEGER` | `NOT NULL DEFAULT 0` | Total lines removed in turn |
| `diff_summary_json` | `TEXT` | `NOT NULL` | Per-file stats `[{path, status, added, removed}]` |
| `status` | `TEXT` | `NOT NULL CHECK (status IN ('active','rolled_back','pruned'))` | Rollback lifecycle state |
| `created_at_ms` | `INTEGER` | `NOT NULL` | Epoch milliseconds |

### 1.7 `runtime_packs`
Tracks installed and available curated userland runtime packs.

| Field | Type | Constraints | Description |
| --- | --- | --- | --- |
| `pack_name` | `TEXT` | `PRIMARY KEY CHECK (pack_name IN ('base','node','python','lsp-web','lsp-py','go','rust','jdk17-gradle'))` | Pack identifier |
| `version` | `TEXT` | `NOT NULL` | SemVer + build revision |
| `abi` | `TEXT` | `NOT NULL CHECK (abi IN ('arm64-v8a','x86_64'))` | Target CPU ABI |
| `sha256` | `TEXT` | `NOT NULL`, 64 hex chars | Verified digest of `.tar.zst` |
| `signature_verified` | `INTEGER` | `NOT NULL CHECK (signature_verified IN (0,1))` | Ed25519 signature verification result (MUST be `1` before activation) |
| `install_state` | `TEXT` | `NOT NULL CHECK (install_state IN ('not_installed','downloading','verifying','staging','installed','failed'))` | Atomic installation state |
| `installed_bytes` | `INTEGER` | `NOT NULL DEFAULT 0` | Extracted disk footprint |
| `updated_at_ms` | `INTEGER` | `NOT NULL` | Epoch milliseconds |

### 1.8 `terminal_tabs` (In-Memory Supervisor State + Metadata Snapshot)
Managed live by `ac-pty` inside `:core`, with lightweight metadata mirrored to SQLite for reconnect display.

| Field | Type | Constraints | Description |
| --- | --- | --- | --- |
| `id` | `TEXT` (UUIDv7) | `PRIMARY KEY` | Terminal tab identifier |
| `workspace_id` | `TEXT` | `NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE` | Associated workspace |
| `title` | `TEXT` | `NOT NULL` | Display tab title |
| `cwd` | `TEXT` | `NOT NULL` | Initial/last known working directory |
| `pgid` | `INTEGER` | `NULL` | Live POSIX process group ID (in-memory only, cleared on exit) |
| `status` | `TEXT` | `NOT NULL CHECK (status IN ('running','exited','killed_sigkill'))` | Detects exit 137 / Phantom Killer |
| `detected_ports_json` | `TEXT` | `NOT NULL DEFAULT '[]'` | Active loopback ports confirmed by TCP probe |

---

## 2. Core State Machines

### 2.1 `AgentSession` State Transitions
```mermaid
stateDiagram-v2
  [*] --> idle
  idle --> streaming: PromptSubmit
  streaming --> waiting_approval: ToolRequiresApproval
  streaming --> executing_tool: ToolAutoApproved
  waiting_approval --> executing_tool: ApprovalAllowOnce / AllowSession
  waiting_approval --> streaming: ApprovalDeny (feedback to model)
  executing_tool --> streaming: ToolResultReady
  streaming --> idle: TurnCompleted
  streaming --> cancelled: TurnCancel
  waiting_approval --> cancelled: TurnCancel
  executing_tool --> cancelled: TurnCancel (kill -pgid)
  streaming --> interrupted: CoreRestart / NetworkTimeout
  executing_tool --> interrupted: CoreRestart
  streaming --> error: UnrecoverableProviderError
  interrupted --> streaming: ResumeTurn
  cancelled --> idle: ResetReady
  error --> idle: ResetReady
```

### 2.2 `RuntimePack` Atomic Installation State Machine
`not_installed` → `downloading` → `verifying` *(Ed25519 + SHA-256)* → `staging` *(extract to `usr.staging` + apply `SYMLINKS.txt` + `chmod 0755`)* → `installed` *(atomic promote)*. Any failure transitions to `failed`, deletes temporary staging files, and preserves prior installed state cleanly.
