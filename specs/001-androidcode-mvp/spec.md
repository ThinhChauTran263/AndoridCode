# Feature Specification: AndroidCode Phase 0 & Phase 1 MVP — On-Device Mobile AI Coding Workspace

**Feature Branch**: `001-androidcode-mvp`

**Created**: 2026-12-08

**Status**: Draft

**Input**: User description: "Build AndroidCode Phase 0 technical spike and Phase 1 MVP: an on-device mobile AI coding IDE with isolated background workspace execution, interactive terminal, code editor, live web preview with runtime error feedback, checkpoint undo/rollback, explicit tool approval, curated local Web/Node.js and Python runtimes, exact ZCode API provider integration (with clean slot for GraphRAG-AI provider extraction), Vietnamese and English localization, and strict project governance."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Isolated Background Runtime & Interactive Mobile Terminal (Priority: P1)

A developer installs AndroidCode on an Android device, installs curated on-device runtime packs (base tools, Node.js, Python), and opens an interactive terminal to run shell commands and local development servers that survive switching apps or interface crashes.

**Why this priority**: Without a reliable, crash-isolated on-device runtime and responsive interactive terminal, no coding workflow, package installation, or dev server preview can function. This is the Phase 0 technical feasibility foundation.

**Independent Test**: Can be fully tested by installing the base and Node.js runtime packs, opening a terminal session, running a project build and local web dev server, killing or backgrounding the foreground interface, returning to the app, and confirming the dev server and terminal history remain alive and interactive.

**Acceptance Scenarios**:

1. **Given** a fresh installation without runtime packs installed, **When** the developer initiates runtime setup, **Then** the application verifies cryptographic integrity of each downloaded pack, installs base, Node.js, and Python runtimes atomically, and reports readiness.
2. **Given** an active terminal running a local web development server, **When** the developer switches to another app for 5 minutes or the interface process restarts unexpectedly, **Then** the background workspace service keeps the server running and seamlessly reattaches the live terminal session upon return.
3. **Given** an interactive terminal session, **When** the developer outputs 500,000 lines rapidly, resizes the screen via virtual keyboard toggle, or types Vietnamese and programming symbols, **Then** rendering stays smooth without freezing, truncating input, or losing cursor alignment.
4. **Given** an operating system kill event terminating a child build process, **When** the workspace detects an unexpected forced termination, **Then** the interface displays an actionable diagnostic banner guiding the user directly to device child-process and battery settings.

---

### User Story 2 - Conversational AI Coding Agent with Explicit Approval & 1-Tap Rollback (Priority: P1)

A developer opens a workspace, configures their API credentials (starting with the ZCode API provider alongside OpenAI, Claude, Gemini, or custom endpoints), asks the AI agent to create or modify a Node.js or Python project, reviews proposed commands via an approval sheet, inspects inline file diffs, and rolls back any turn in a single tap if unsatisfied.

**Why this priority**: Conversational code editing with safe approval boundaries and instant mobile rollback is the core user value differentiating an agent-first mobile IDE from manual phone typing or raw terminal CLIs.

**Independent Test**: Can be fully tested by connecting a configured API provider, prompting the agent to scaffold and edit a multi-file web or API project, approving or denying proposed shell commands, verifying inline diffs match filesystem changes, and tapping Undo Checkpoint to restore files identically to the pre-turn state.

**Acceptance Scenarios**:

1. **Given** valid API credentials stored securely on the device, **When** the developer sends a coding prompt, **Then** the agent streams its reasoning and responses incrementally, reads relevant project files automatically, and applies targeted file edits without rewriting unrelated sections.
2. **Given** the agent requests a shell command or a write outside the active workspace, **When** the action is evaluated by the approval policy, **Then** execution pauses and presents an approval sheet showing the exact command, target directory, and risk level with options to Allow Once, Allow for Session, or Deny.
3. **Given** a completed agent turn that modified multiple files, **When** the developer taps the turn rollback control, **Then** all affected files revert cleanly to the exact snapshot captured before the turn without corrupting the user's version control history.
4. **Given** an active streaming turn, **When** network connectivity switches between Wi-Fi and cellular or drops temporarily, **Then** the conversation state persists safely, pauses or retries cleanly without losing prior messages, and allows immediate cancellation at any moment.

---

### User Story 3 - Mobile Code Editor, Git Workflow & Project Import/Export (Priority: P2)

A developer browses workspace files, edits source code comfortably on a phone screen with syntax highlighting and a programming key toolbar, checks repository status and diffs, runs standard Git operations, and imports or exports projects safely between shared device storage and private workspace storage.

**Why this priority**: Developers must inspect, tweak, version, and transfer code directly alongside agent edits without leaving the app or fighting mobile keyboard limitations.

**Independent Test**: Can be fully tested by importing a project folder from device storage, opening a file in the editor with syntax highlighting and programming symbol keys, making a manual edit, viewing updated Git status and diff, committing locally, and exporting the updated project back to shared storage.

**Acceptance Scenarios**:

1. **Given** a workspace containing TypeScript and Python files, **When** the developer opens a file in the editor, **Then** syntax highlighting, line numbers, diff markers, and a dedicated programming symbol bar above the soft keyboard are immediately usable.
2. **Given** modified files in a Git repository, **When** the developer views source control status, **Then** changed, staged, and untracked files and line-level diffs appear accurately and stay synchronized with manual and agent edits.
3. **Given** a project stored in shared device storage, **When** the developer imports it via the system file picker, **Then** the app copies the project into private executable workspace storage so symlinks, package managers, and scripts execute reliably.

---

### User Story 4 - Live Local Web Preview with Runtime Error Feedback to Agent (Priority: P2)

A developer starts a local web application or API server, previews it live inside the app without leaving the IDE, sees runtime console or HTTP errors, and sends those errors or a visual preview snapshot back to the agent so it fixes the bug automatically.

**Why this priority**: Closing the edit → run → inspect → fix loop on a single 6-inch screen eliminates painful app switching between terminal and external browser.

**Independent Test**: Can be fully tested by starting a Vite web app inside the workspace, confirming the app automatically detects the active local port and loads the preview, introducing an intentional JavaScript runtime error, verifying the error appears in the preview console drawer, and invoking the agent to read the error and repair the page.

**Acceptance Scenarios**:

1. **Given** a web development server started by the developer or agent, **When** the server begins listening on loopback, **Then** the app detects the active port automatically and offers one-tap opening in the in-app preview or external browser.
2. **Given** a previewed page that throws an uncaught runtime error or fails a local HTTP request, **When** the error occurs, **Then** the preview captures the console error and allows both manual inspection and automatic retrieval by the agent on the next debugging step.
3. **Given** a visual layout defect in the preview, **When** the developer or agent requests a preview snapshot, **Then** a compressed visual capture of the current preview is attached for diagnosis without granting the preview page access to private device files.

---

### User Story 5 - Bilingual Interface, Guided Device Onboarding & Future Backend Readiness (Priority: P3)

A developer chooses Vietnamese or English interface language, completes a low-friction guided onboarding tailored to their Android device version and manufacturer, and manages workspace settings designed to accommodate additional execution backends and providers cleanly in future milestones.

**Why this priority**: Clear onboarding prevents high first-launch drop-off caused by Android background restrictions, and clean localization serves both Vietnamese and global developers from day one.

**Independent Test**: Can be fully tested by switching interface language between Vietnamese and English to verify zero untranslated or hardcoded labels, and stepping through onboarding on Android 13+ versus Android 12 to confirm accurate guided steps without blocking initial exploration.

**Acceptance Scenarios**:

1. **Given** any screen in the application, **When** the device or app language switches between Vietnamese and English, **Then** all navigation labels, approval prompts, diagnostics, and onboarding instructions render in the selected language with zero missing keys.
2. **Given** a first-time user, **When** they open the app, **Then** they can inspect a sample workspace, configure credentials, and begin background runtime pack downloads within 60 seconds without being blocked behind mandatory manual shell setup.

---

### Edge Cases

- What happens when a runtime pack download is interrupted mid-transfer due to network drop or low storage? The installer MUST detect incomplete downloads, validate integrity on resume or retry, and never leave a half-extracted broken runtime active.
- What happens when a runtime pack fails cryptographic signature or checksum verification? Extraction MUST abort immediately, delete temporary files, and surface a clear security alert.
- What happens when a malicious repository or prompt attempts path traversal or symlink escape outside the active workspace (for example targeting internal databases, socket files, or credentials)? The file access guard MUST resolve canonical paths and deny access unless explicitly approved by the user for permitted non-system locations, while permanently forbidding access to internal app state and secret stores.
- What happens when a child shell command spawns runaway subprocesses or hangs indefinitely? The workspace supervisor MUST enforce configurable execution timeouts and terminate the entire child process group cleanly.
- What happens when the user's device enters moderate or severe thermal throttling or drops below safe free memory? The system MUST reduce parallel job concurrency, warn the user subtly, and preserve active session data without abrupt data loss.
- What happens when the user presses Cancel while an agent response is streaming and a shell tool is running? Both the active network stream and the entire child process group MUST stop within 2 seconds and leave the conversation ready for the next prompt.
- What happens when a project in a workspace is not yet a Git repository and the user triggers 1-tap rollback? Checkpoint rollback MUST still work cleanly using isolated workspace snapshots without requiring the user to initialize Git first.
- What happens when the user imports or runs a Node.js project containing dependencies with missing native ARM64 binaries? The system MUST apply pre-configured local toolchain overrides and provide clear diagnostic guidance rather than failing silently.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The system MUST keep the core workspace engine, active agent sessions, terminal sessions, and user development servers isolated in a persistent background service process separate from the user interface process so UI crashes or backgrounding do not terminate running work.
- **FR-002**: The system MUST persist all conversation messages, streaming events, pending approval states, and workspace metadata locally with ordered sequence numbers so the interface can reconnect and resume seamlessly without losing state.
- **FR-003**: The system MUST download, cryptographically verify (digital signature and checksum), and atomically install curated local runtime packs covering core shell/Git utilities, Node.js, and Python without requiring external terminal apps.
- **FR-004**: The system MUST rewrite standard Unix script interpreter paths automatically for userland commands so Node.js, npm, Python, and shell scripts run reliably inside the private Android app directory.
- **FR-005**: The system MUST provide multi-tab interactive terminal sessions with smooth high-throughput rendering, dynamic viewport resizing, Vietnamese and standard soft-keyboard input support, and a dedicated extra-keys bar.
- **FR-006**: The system MUST integrate the exact API provider contract extracted from ZCode as the initial Phase 1 provider alongside configurable OpenAI, Anthropic, Gemini, and custom-endpoint providers, while exposing a clean provider boundary ready to absorb the GraphRAG-AI provider/auth contract upon extraction.
- **FR-007**: The system MUST store all API keys, OAuth tokens, and SSH credentials exclusively in hardware-backed/encrypted OS secret storage and MUST scrub all secrets from child process environments and user-visible logs.
- **FR-008**: The system MUST execute an interactive agent loop supporting streaming responses, read-only workspace inspection tools (file read, directory glob, content search, repository status/diff), targeted file patching, and controlled shell command execution.
- **FR-009**: The system MUST evaluate every tool invocation through a unified approval policy: read-only workspace tools execute automatically by default, whereas shell commands and mutations outside the active workspace pause for explicit user approval (Allow Once, Allow for Session, Deny).
- **FR-010**: The system MUST capture an isolated workspace checkpoint before every agent turn that modifies files and provide one-tap diff inspection and full rollback to the pre-turn state.
- **FR-011**: The system MUST provide a mobile-optimized code editor with syntax highlighting, file tree navigation, change indicators, and a programming symbol bar above the soft keyboard.
- **FR-012**: The system MUST support safe project import from and export to shared device storage while keeping active workspaces exclusively inside private executable storage.
- **FR-013**: The system MUST detect local development server ports without relying on restricted OS kernel network tables, render pages in a restricted loopback-only in-app preview (with external browser handoff), capture runtime console and HTTP errors, and allow the agent to inspect captured errors and preview snapshots.
- **FR-014**: The system MUST detect forced child-process termination events (such as OS background process killers) and provide manufacturer- and OS-version-aware onboarding guidance for child-process and battery exemptions.
- **FR-015**: The system MUST isolate all workspace command and file execution behind an abstract execution backend boundary so additional backends (external terminal environments, Android virtualized Linux environments, and remote SSH hosts) can be added without modifying the agent core.
- **FR-016**: The system MUST externalize all user-facing text into localized resources supporting both Vietnamese and English with zero hardcoded UI strings, secrets, or environment paths.

### Key Entities *(include if feature involves data)*

- **Workspace**: Represents a user coding project located inside private executable storage (or a future remote backend), tracking unique identifier, display name, root path, active execution backend type, and last-opened timestamp.
- **AgentSession**: Represents an ongoing or historical coding conversation bound to a Workspace, tracking session ID, selected provider/model profile, current lifecycle state (`Idle`, `Streaming`, `WaitingApproval`, `ExecutingTool`, `Interrupted`, `Cancelled`, `Error`), last committed event sequence number, and token usage counters.
- **SessionEvent**: An immutable, monotonically sequenced log record (`seq_id`) representing user prompts, streamed assistant chunks, tool invocations, tool results, approval requests/decisions, diff summaries, or error notifications enabling lossless replay on reconnect.
- **ApprovalRequest**: Represents a paused privileged action awaiting user confirmation, recording request ID, tool name, exact command or target path, risk classification, decision (`Pending`, `AllowOnce`, `AllowSession`, `Deny`), and timestamp.
- **TurnCheckpoint**: Represents a pre-modification workspace snapshot linked to a specific agent turn, storing snapshot identifier, list of modified/added/deleted files with line counts, and restoration status.
- **ProviderProfile**: Represents a configured LLM API provider connection (ZCode, OpenAI, Anthropic, Gemini, Custom, or future GraphRAG-AI), storing profile ID, provider type, base URL, auth mode, selected model identifier, and reference key to encrypted credential storage (never raw secret values).
- **RuntimePack**: Represents an installable on-device runtime bundle (`base`, `node`, `python`), recording pack name, semantic version, CPU architecture, expected SHA-256 hash, signature verification status, installation state, and installed disk footprint.
- **TerminalTab**: Represents a live or exited interactive terminal session bound to a Workspace, storing tab ID, working directory, active child process state, detected local listening ports, and recent output ring-buffer summary.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a physical Android 13–15 device (8 GB RAM), a developer can go from first launch to sending their first coding prompt within 60 seconds, and complete installation of `base` + `node` + `python` runtime packs with 100% signature verification success.
- **SC-002**: High-throughput terminal output (500,000 lines) renders without dropping frames below interactive usability or causing out-of-memory crashes, and 200 consecutive shell spawn/terminate cycles complete with zero deadlocks or leaked zombie processes.
- **SC-003**: Force-terminating the UI process while a local web development server and terminal session are active results in 0% loss of server uptime and full UI session/terminal restoration within 2 seconds of reopening the app.
- **SC-004**: On a physical Android device with no connected PC, a developer can prompt the agent to create a Node.js web app and a Python API service, install dependencies, preview the running web app in-app, auto-fix an injected console error via agent feedback, and revert a multi-file turn in 1 tap with 100% file fidelity.
- **SC-005**: Total concurrent memory footprint stays under 1.0 GB on an 8 GB RAM device (and degrades gracefully under 600 MB in memory-saving mode) while running the app, a Node.js dev server, and the live preview simultaneously.
- **SC-006**: 100% of automated security invariant tests pass: zero secret leakage into child environments or logs, zero unapproved shell/out-of-workspace mutations, zero symlink/path-traversal escapes, and 100% rejection of tampered runtime packs.
- **SC-007**: 100% of ZCode API provider parity tests pass against reference request/response fixtures, proving exact behavioral fidelity with zero custom drift.
- **SC-008**: 100% of user-visible screens pass bilingual Vietnamese/English completeness checks with zero missing translation keys or hardcoded text.

## Assumptions

- Target Phase 1 devices run Android 9.0+ (`minSdk = 28`), with recommended hardware of Android 13+, 8 GB RAM, `arm64-v8a` (6 GB RAM devices run in memory-saving mode).
- Phase 1 distributes primarily as a sideloaded APK (`dev.androidcode.app`) built for developer self-installation; Google Play distribution via remote/virtualized execution backends is scoped to Phase 3 while build flavor structure is prepared in Phase 0.
- The user will supply the extracted ZCode API provider repository inside local untracked `RepoPhanTich/` before Phase 1 provider porting begins, and will later supply the extracted GraphRAG-AI provider/auth code in `RepoPhanTich/`.
- Runtime packs are built via automated Linux CI pipelines and hosted on public release storage with cryptographic verification keys pinned in the app.
- Phase 1 on-device project runtimes are strictly scoped to Web/Node.js and pure Python; Go, on-device Rust compilation, Java/Gradle APK builds, MCP, LSP multiplexing, auto-compaction, AVF Linux Terminal + `kiri`, and Remote SSH + `kiri` are scheduled for Phases 2–3.
