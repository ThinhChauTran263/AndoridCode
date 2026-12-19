/**
 * Typed RPC client bridging the Bots UI to `ac-daemon`'s `BotsManager` via
 * `window.__androidCodeExtensionsCall("bots.*", params)`.
 */

export type MascotShape =
  | "arch"
  | "bean"
  | "circle"
  | "capsule"
  | "cloud"
  | "clover"
  | "crystal"
  | "cylinder"
  | "dome"
  | "egg"
  | "flower"
  | "gem"
  | "heart"
  | "hexagon"
  | "house"
  | "leaf"
  | "pebble"
  | "pumpkin"
  | "shield"
  | "four_star"
  | "square"
  | "squircle"
  | "starburst"
  | "pill"
  | "droplet"
  | "turkey"
  | "triangle";

export const MASCOT_SHAPES: MascotShape[] = [
  "arch",
  "bean",
  "circle",
  "capsule",
  "cloud",
  "clover",
  "crystal",
  "cylinder",
  "dome",
  "egg",
  "flower",
  "gem",
  "heart",
  "hexagon",
  "house",
  "leaf",
  "pebble",
  "pumpkin",
  "shield",
  "four_star",
  "square",
  "squircle",
  "starburst",
  "pill",
  "droplet",
  "turkey",
  "triangle",
];

export const MASCOT_SHAPE_LABELS: Record<MascotShape, string> = {
  arch: "Arch",
  bean: "Bean",
  circle: "Blob",
  capsule: "Capsule",
  cloud: "Cloud",
  clover: "Clover",
  crystal: "Crystal",
  cylinder: "Cylinder",
  dome: "Dome",
  egg: "Egg",
  flower: "Flower",
  gem: "Gem",
  heart: "Heart",
  hexagon: "Hex",
  house: "House",
  leaf: "Leaf",
  pebble: "Pebble",
  pumpkin: "Pumpkin",
  shield: "Shield",
  four_star: "Sparkle",
  square: "Square",
  squircle: "Squircle",
  starburst: "Star",
  pill: "Tablet",
  droplet: "Teardrop",
  turkey: "Turkey",
  triangle: "Wedge",
};

export const MASCOT_COLORS: string[] = [
  "#111114",
  "#8B5A2B",
  "#F4214F",
  "#FF5C00",
  "#FF9500",
  "#FFD60A",
  "#10C961",
  "#00BFA5",
  "#1A73E8",
  "#8B5CF6",
  "#FF2D87",
  "#71717A",
];

export interface BotSummary {
  id: string;
  botKey: string;
  name: string;
  description: string;
  avatarShape: MascotShape;
  avatarColor: string;
  avatarPose: string;
  soulMarkdown: string;
  useSoulReplyStyle: boolean;
  permanentRules: string;
  systemInstructions: string;
  briefingMarkdown: string;
  modelOverride: string;
  connectorIds: string[];
  pluginIds: string[];
  heartbeatEnabled: boolean;
  heartbeatIntervalMins: number;
  activeFromHour: number;
  activeToHour: number;
  dailyCheckinEnabled: boolean;
  weeklyReportEnabled: boolean;
  monthlyReviewEnabled: boolean;
  workerCap: number;
  paused: boolean;
  pausedAtMs: number | null;
  primarySessionId: string | null;
  templateSource: string;
  lastMessagePreview: string;
  lastMessageAtMs: number;
  createdAtMs: number;
  updatedAtMs: number;
  scheduleCount?: number;
  memoryCount?: number;
  avatarImageUrl?: string;
  isStarred?: boolean;
  starters?: string[];
  threadEpoch?: number;
  lastReadAtMs?: number;
  heldLimits?: BotHeldLimitsConfig;
  autonudge?: BotAutonudgeConfig;
  webhookEnabled?: boolean;
  webhookUrl?: string;
  webhookToken?: string;
  pendingApprovalsCount?: number;
  unreadProactiveCount?: number;
  // Wave C-3 Surpass GrokBot fields
  isPrimary?: boolean;
  allowPeerMessaging?: boolean;
  approvalMode?: "auto_review" | "normal" | "trust_reads" | "run_everything";
  runEverythingUntilMs?: number | null;
  draftsEnabled?: boolean;
  budgetDailyUsd?: number;
  budgetDailyVnd?: number;
  bubbleThemeColor?: boolean;
  voiceLocale?: string;
  voiceRate?: number;
  hidden?: boolean;
  sectionName?: string;
  readSharedMemory?: boolean;
  pendingDraftsCount?: number;
  notificationsEnabled?: boolean;
  effortLevel?: string;
  isUnread?: boolean;
  manualUnread?: boolean;
  runtimeState?: string;
  runtimeStatusLabel?: string;
  workspacePath?: string;
  workspaceName?: string;
}

export interface BotHeldLimitsConfig {
  maxToolCallsPerTurn: number;
  maxDailyRuns: number;
  maxDailyTokens: number;
  requireApprovalForWrites: boolean;
  heldRules: string[];
}

export interface BotAutonudgeConfig {
  enabled: boolean;
  idleMinutes: number;
  maxNudges: number;
  nudgesSent: number;
  stopPhrases: string[];
}

export interface BotTeam {
  id: string;
  name: string;
  description: string;
  color: string;
  emoji: string;
  memberBotIds: string[];
  createdAtMs: number;
  updatedAtMs: number;
}

export interface BotToolCallLog {
  id: string;
  toolName: string;
  connectorId: string;
  status: string;
  argsPreview: string;
  outputPreview: string;
}

export interface BotChangeCard {
  id: string;
  botId: string;
  messageId: string;
  kind: string;
  risk: string;
  title: string;
  summary: string;
  payload: Record<string, unknown>;
  status: "pending" | "approved" | "dismissed" | "undone";
  createdAtMs: number;
  resolvedAtMs: number | null;
}

export interface BotHeldOffer {
  id: string;
  botId: string;
  messageId: string;
  connectorId: string;
  toolName: string;
  args: Record<string, unknown>;
  risk: string;
  reason: string;
  status: "pending" | "approved" | "rejected" | "executed";
  resultSummary: string;
  createdAtMs: number;
  resolvedAtMs: number | null;
}

export interface BotDashboardView {
  botId: string;
  title: string;
  htmlContent: string;
  templateId: string;
  staleReason: string;
  updatedAtMs: number;
}

export interface BotWorkerSession {
  id: string;
  botId: string;
  title: string;
  kind: string;
  status: string;
  prompt: string;
  summary: string;
  tokensUsed: number;
  startedAtMs: number;
  endedAtMs: number | null;
}

export interface BotHook {
  id: string;
  botId: string;
  runsInLabel: string;
  name: string;
  event: string;
  actionKind: string;
  actionConfig: Record<string, unknown>;
  enabled: boolean;
  runCount: number;
  lastStatus: string;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface BotLinkedChannel {
  id: string;
  botId: string;
  connectorId: string;
  channelLabel: string;
  routingMode: string;
  filterPattern: string;
  enabled: boolean;
  lastMessageAtMs: number | null;
  createdAtMs: number;
}

export interface BotAutonudgeLog {
  id: string;
  decision: string;
  reason: string;
  promptSent: string;
  tsMs: number;
}

export interface BotCronLesson {
  id: string;
  scheduleId: string;
  lessonText: string;
  outcome: string;
  autoPinned: boolean;
  supersededBy: string | null;
  createdAtMs: number;
}

export interface BotMemoryAuditReport {
  total: number;
  strong: number;
  fading: number;
  faded: number;
  duplicate_ids: string[];
  empty_ids: string[];
  credential_risk_ids: string[];
  tainted_directive_ids: string[];
}

export interface MemoryDreamProposal {
  id: string;
  action: "merge_duplicates" | "retire_stale" | "promote_pinned";
  title: string;
  reason: string;
  target_ids: string[];
  merged_content?: string | null;
}

export interface UsageWindowResponse {
  botId: string;
  window: string;
  totalInputTokens: number;
  totalOutputTokens: number;
  totalRuns: number;
  estimatedCostUsd: number;
  estimatedCostVnd?: number;
  estimatedCostVndFormatted?: string;
  byModel: Array<{
    model: string;
    inputTokens: number;
    outputTokens: number;
    runs: number;
    estimatedCostUsd: number;
    estimatedCostVnd?: number;
  }>;
  activityDays: Array<{ date: string; tokens: number; runs: number }>;
}

export interface UnifiedBotScheduleItem {
  id: string;
  botId: string;
  botName: string;
  botAvatarColor: string;
  botAvatarShape: MascotShape;
  botPaused: boolean;
  title: string;
  cronExpr: string;
  prompt: string;
  enabled: boolean;
  lastStatus: string;
  lastResult: string;
  lastRunAtMs: number | null;
  runCount: number;
  autoPauseAfterFailures: number;
  consecutiveFailures: number;
}

export interface DndView {
  active: boolean;
  manual: boolean;
  untilSecs: number | null;
  silenceBotChats: boolean;
  suppressesBotChat: boolean;
}

export interface BotListResponse {
  bots: BotSummary[];
  teams?: BotTeam[];
  groups?: BotGroupThread[];
  stats: {
    total: number;
    active: number;
    paused: number;
    installedPlugins: number;
    teamCount?: number;
    groupCount?: number;
    sharedMemoriesCount?: number;
  };
  dnd: DndView;
}

export interface UserSharedMemory {
  id: string;
  category: string;
  memKey: string;
  content: string;
  locked: boolean;
  origin: string;
  sourceImport: string;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface BotGroupThread {
  id: string;
  title: string;
  memberBotIds: string[];
  coordinatorBotId: string | null;
  allowBotToBot: boolean;
  maxBotHops: number;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface BotGroupMessage {
  id: string;
  groupId: string;
  senderKind: "user" | "bot" | "system";
  senderId: string;
  senderName: string;
  content: string;
  replyToId: string | null;
  mentions: string[];
  attachments?: BotMessageAttachment[];
  reactions?: string[];
  trusted: boolean;
  createdAtMs: number;
}

export interface BotGroupChatDetail {
  group: BotGroupThread;
  members: Array<{
    id: string;
    botKey: string;
    name: string;
    avatarShape: MascotShape;
    avatarColor: string;
    avatarImageUrl?: string | null;
    paused: boolean;
  }>;
  messages: BotGroupMessage[];
  clientActions?: BotClientAction[];
}

export interface BotPeerMessage {
  id: string;
  fromBotId: string;
  toBotId: string;
  body: string;
  wakeTarget: boolean;
  hopCount: number;
  status: string;
  replyBody: string;
  createdAtMs: number;
}

export interface BotCustomRule {
  id: string;
  botId: string | null;
  effect: "ask_first" | "allow_auto" | "deny";
  naturalRule: string;
  toolPattern: string;
  domainPattern: string;
  enabled: boolean;
  createdAtMs: number;
}

export interface BotOutboundDraft {
  id: string;
  botId: string;
  messageId: string;
  channel: string;
  connectorId: string;
  toolName: string;
  recipient: string;
  subject: string;
  body: string;
  status: "draft" | "sent" | "discarded";
  createdAtMs: number;
  sentAtMs: number | null;
}

export interface VaultSecurityPolicy {
  schemaVersion?: number;
  minAppVersionCode?: number;
  seq?: number;
  updatedAtMs?: number;
  phantomTerminalTokens: boolean;
  multiEncodingLeakBlocker: boolean;
  taintGuardVault: boolean;
  zeroPiiContacts: boolean;
  biometricRequiredSensitive: boolean;
  maskSensitiveBrowserDom: boolean;
  visionDuringFill?: "blocked";
  autofillOriginBinding?: boolean;
  strictEgress?: boolean;
  unsafeRawModeUntilMs?: number;
  unsafeRawModeItemId?: string;
  signerTier?: string;
  integrityStatus?: string;
}

export interface VaultPolicyMutationPayload extends Partial<VaultSecurityPolicy> {
  unsafeRawModeMinutes?: number;
  nativeAuthNonce?: string;
  nativeAuthProofHex?: string;
  ecdsaSignatureB64?: string;
}

export interface VaultAuditEntry {
  id: string;
  tsMs: number;
  botId: string;
  botName: string;
  action: string;
  vaultId: string;
  vaultLabel: string;
  outcome: "allowed" | "phantom" | "blocked" | "redacted" | string;
  detail: string;
}

export interface BotVaultItem {
  id: string;
  label: string;
  kind: "api_key" | "login" | "card" | "contact" | "env_secret" | "oauth_hint" | "note";
  hint: string;
  allowedOrigin: string;
  placementType: "bearer" | "header";
  placementHeader: string;
  needsBiometric: boolean;
  hasSecret: boolean;
  botScopeId: string | null;
  createdAtMs?: number;
  updatedAtMs?: number;
}

export interface BotPageComment {
  id: string;
  pageId: string;
  elementSelector: string;
  elementText: string;
  commentText: string;
  status: "open" | "resolved";
  createdAtMs: number;
  resolvedAtMs: number | null;
}

export interface BotSkillItem {
  id: string;
  botId: string | null;
  slug: string;
  name: string;
  description: string;
  markdown: string;
  shared: boolean;
  source: "manual" | "taught" | "plugin";
  updatedAtMs: number;
}

export interface SmartEntityItem {
  kind: "url" | "email" | "phone" | "tracking";
  value: string;
  label: string;
}

export interface BotMessageAttachment {
  name: string;
  mimeType: string;
  sizeBytes?: number;
  workspacePath?: string;
  storageBotId?: string;
  absolutePath?: string;
  dataUrl?: string;
  textPreview?: string;
  markupNotes?: string[];
}

export interface BotLiveStatusResponse {
  active: boolean;
  phase: string;
  label: string;
  detail: string;
  activeTool: string;
  modelUsed: string;
  stepCount: number;
  partialReply: string;
  startedAtMs: number;
  updatedAtMs: number;
  elapsedMs: number;
}

export interface BotWorkspaceFileReadResponse {
  ok: boolean;
  name: string;
  path: string;
  absolutePath?: string;
  mimeType: string;
  sizeBytes: number;
  isBinary: boolean;
  truncated: boolean;
  lineCount: number;
  textContent: string | null;
  dataBase64: string | null;
}

export interface BotWorkspaceFileSaveResponse {
  ok: boolean;
  name: string;
  path: string;
  mimeType: string;
  sizeBytes: number;
  isBinary: boolean;
}

export interface TeamWizardPack {
  id: string;
  title: string;
  subtitle: string;
  emoji: string;
  color: string;
  teamName: string;
  templateIds: string[];
  primaryTemplateId: string;
  createGroupChat: boolean;
  groupChatTitle: string;
}

export interface AvailableModelOption {
  id: string;
  modelKey?: string;
  label: string;
  displayName?: string;
  providerId?: string;
  provider: string;
  presetId?: string;
  logoKey?: string;
  apiBadge?: string;
  configured: boolean;
  isDefaultProvider?: boolean;
  isDefaultModel?: boolean;
  supportsVision?: boolean;
  effortLevels?: string[];
  defaultEffort?: string;
  isAuto?: boolean;
}

export interface BotProviderGroup {
  providerId: string;
  providerName: string;
  presetId: string;
  logoKey: string;
  apiBadge?: string;
  configured: boolean;
  isDefault: boolean;
  models: AvailableModelOption[];
}

export interface AvailableModelsCatalogResponse {
  models: AvailableModelOption[];
  providers?: BotProviderGroup[];
  defaultTarget?: AvailableModelOption | null;
  autoEffortLevels?: string[];
  availableModelCount?: number;
}

export interface RoutinePreset {
  id: string;
  title: string;
  triggerKind: string;
  cronExpr: string;
  description: string;
  prompt: string;
  triggerSpec: Record<string, unknown>;
  autoDeleteOnCondition?: boolean;
}

export interface BotToolChip {
  id?: string;
  label: string;
  kind?: string;
}

export interface BotMessage {
  id: string;
  botId: string;
  role: "user" | "assistant" | "system" | "schedule";
  content: string;
  modelUsed: string;
  toolChips: BotToolChip[];
  reasoningText?: string;
  toolCalls?: BotToolCallLog[];
  threadEpoch?: number;
  createdAtMs: number;
  // Wave C-3 chat richness
  parentMsgId?: string | null;
  quoteText?: string;
  reactions?: string[];
  attachments?: BotMessageAttachment[];
  trusted?: boolean;
  smartEntities?: SmartEntityItem[];
  feedback?: { rating: "up" | "down"; correctionNote: string };
}

export interface BotMemory {
  id: string;
  botId: string;
  kind: "fact" | "episode" | "directive";
  memKey: string;
  topic: string;
  content: string;
  pinned: boolean;
  locked?: boolean;
  strength: number;
  origin?: string;
  sourceBotId: string | null;
  sendJobId: string | null;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface MemoryGraphNode {
  id: string;
  topic: string;
  label: string;
  pinned: boolean;
  locked?: boolean;
  strength: number;
  x: number;
  y: number;
  radius: number;
  color: string;
}

export interface MemoryGraphEdge {
  from: string;
  to: string;
  topic: string;
}

export interface MemoryGraphCluster {
  topic: string;
  count: number;
  cx: number;
  cy: number;
  color: string;
}

export interface MemoryGraphLayout {
  nodes: MemoryGraphNode[];
  edges: MemoryGraphEdge[];
  clusters: MemoryGraphCluster[];
}

export interface BotGoal {
  id: string;
  botId: string;
  title: string;
  metricLabel: string;
  currentValue: string;
  targetValue: string;
  status: "active" | "completed" | "paused";
  updatedAtMs: number;
}

export interface BotSchedule {
  id: string;
  botId: string;
  title: string;
  cronExpr: string;
  prompt: string;
  enabled: boolean;
  continueOnFailure: boolean;
  autoPauseAfterFailures?: number;
  consecutiveFailures?: number;
  lastStatus: string;
  lastResult: string;
  lastRunAtMs: number | null;
  nextRunAtMs: number | null;
  runCount: number;
  createdAtMs: number;
  triggerKind?: string;
  triggerSpec?: Record<string, unknown>;
  autoDeleteOnCondition?: boolean;
  cronDescriptionVi?: string;
  runHistory?: Array<{ tsMs: number; status: string; summary: string }>;
}

export interface BotLibraryItem {
  id: string;
  botId: string;
  kind: "file" | "report" | "note" | "artifact";
  title: string;
  pathOrRef: string;
  mimeType: string;
  summary: string;
  content: string;
  pinned?: boolean;
  createdAtMs: number;
}

export interface BotUsageView {
  totalInputTokens: number;
  totalOutputTokens: number;
  totalRuns: number;
  scheduledRuns: number;
  chatRuns: number;
  estimatedCostUsd?: number;
  estimatedCostVnd?: number;
  estimatedCostVndFormatted?: string;
  lastModel: string;
  byModel: Array<{
    model: string;
    inputTokens: number;
    outputTokens: number;
    runs: number;
    estimatedCostUsd?: number;
  }>;
}

export interface BoundConnectorView {
  id: string;
  name: string;
  category: string;
  connected: boolean;
  accountLabel: string;
}

export interface MarketplaceSkill {
  name: string;
  description: string;
}

export interface MarketplacePlugin {
  id: string;
  name: string;
  description: string;
  category: string;
  version: string;
  sha: string;
  sourceUrl: string;
  homepage: string;
  author?: string;
  iconKey?: string;
  iconUrl?: string;
  faviconUrl?: string;
  keywords: string[];
  domains: string[];
  mcpServers: string[];
  skills: MarketplaceSkill[];
  skillCount: number;
  matchedConnectorId: string | null;
  connectorConnected: boolean;
  installed: boolean;
  sourceBadge: string;
}

export interface CuratedBotTemplate {
  id: string;
  category: string;
  tagline: string;
  popularity_badge: string;
  official?: boolean;
  author?: string;
  author_handle?: string;
  xai_import_url?: string;
  blueprint: {
    name: string;
    description: string;
    avatar_shape: MascotShape;
    avatar_color: string;
    soul_markdown: string;
    use_soul_reply_style: boolean;
    permanent_rules: string;
    system_instructions: string;
    suggested_connectors: string[];
    suggested_plugins: string[];
    heartbeat_enabled: boolean;
    heartbeat_interval_mins: number;
    sample_schedules: Array<{ title: string; cron_expr: string; prompt: string }>;
    starter_prompts: string[];
  };
}

export interface MarketplaceResponse {
  live: boolean;
  sourceRepo: string;
  pluginCount: number;
  templateCount?: number;
  officialTemplateCount?: number;
  installedCount: number;
  plugins: MarketplacePlugin[];
  templates: CuratedBotTemplate[];
}

export interface BotSharedTemplate {
  id: string;
  botId: string;
  name: string;
  description: string;
  avatarShape: MascotShape;
  avatarColor: string;
  instructions: string;
  memories: Array<{ id: string; topic: string; content: string }>;
  skills: Array<{
    id: string;
    slug: string;
    name: string;
    description: string;
    markdown: string;
  }>;
  schedules: Array<{ title: string; cronExpr: string; prompt: string }>;
  connectors: string[];
  plugins: string[];
  strippedSummary: string[];
  blueprintJson: string;
  published: boolean;
  shareLink: string | null;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface BotDetailResponse {
  bot: BotSummary;
  messages: BotMessage[];
  memories: BotMemory[];
  memoryGraph: MemoryGraphLayout;
  memoryAudit?: BotMemoryAuditReport;
  goals: BotGoal[];
  suggestedGoals?: Array<{ title: string; metric_label: string; target_value: string }>;
  canUndoRemovedGoal: boolean;
  schedules: BotSchedule[];
  library: BotLibraryItem[];
  changeCards?: BotChangeCard[];
  heldOffers?: BotHeldOffer[];
  dashboard?: BotDashboardView | null;
  workerSessions?: BotWorkerSession[];
  sinceYouLeft?: Array<{
    id: string;
    kind: string;
    title: string;
    status: string;
    summary: string;
    startedAtMs: number;
  }>;
  hooks?: BotHook[];
  linkedChannels?: BotLinkedChannel[];
  autonudgeLogs?: BotAutonudgeLog[];
  cronLessons?: BotCronLesson[];
  usage: BotUsageView;
  boundConnectors: BoundConnectorView[];
  boundPlugins: Array<{
    id: string;
    name: string;
    category: string;
    description: string;
    version: string;
    skillCount: number;
    skills: MarketplaceSkill[];
    mcpServers: string[];
    installedGlobally: boolean;
    matchedConnectorId: string | null;
  }>;
  dnd: DndView;
  runStatus?: string;
  runResult?: string;
  // Wave C-3 Surpass collections
  outboundDrafts?: BotOutboundDraft[];
  customRules?: BotCustomRule[];
  vaultItems?: BotVaultItem[];
  pageComments?: BotPageComment[];
  skills?: BotSkillItem[];
  peerMessages?: BotPeerMessage[];
  sharedMemoriesCount?: number;
  libraryStars?: string[];
  sharedTemplates?: BotSharedTemplate[];
  clientActions?: BotClientAction[];
  reactionOnly?: boolean;
  reactedEmoji?: string;
}

export interface PendingOtpHandoff {
  requestId: string;
  botId: string;
  targetOrigin: string;
  etldPlusOne: string;
  isPunycode: boolean;
  documentId: string;
  fieldLocator: string;
  noSaveToVault: boolean;
  createdAtMs?: number;
  expiresAtMs: number;
}

export interface BotClientAction {
  type:
    | "open_in_app_browser"
    | "open_native_terminal"
    | "open_bot_file"
    | "open_vault_secure_form"
    | "submit_otp_handoff_local";
  url?: string;
  title?: string;
  workspacePath?: string;
  command?: string;
  botId?: string;
  path?: string;
  absolutePath?: string;
  name?: string;
  mimeType?: string;
  openInBrowser?: boolean;
  vaultAutofill?: Record<string, unknown>;
  requestId?: string;
  formKind?: "login" | "card" | "contact" | "env_secret" | "otp";
  website?: string;
  envVarName?: string;
  reason?: string;
  otpHandoff?: PendingOtpHandoff;
  targetOrigin?: string;
  documentId?: string;
  fieldLocator?: string;
}

export interface TemplateExportResponse {
  blueprint: Record<string, unknown>;
  leftOut: Array<{ field: string; reason: string }>;
  shareJson: string;
}

export interface ConnectorCatalogMini {
  id: string;
  name: string;
  category: string;
  connected: boolean;
  enabled: boolean;
}

type ExtensionsCallFn = (method: string, params?: Record<string, unknown>) => Promise<unknown>;

function getExtensionsCaller(): ExtensionsCallFn {
  const win = window as unknown as { __androidCodeExtensionsCall?: ExtensionsCallFn };
  if (!win.__androidCodeExtensionsCall) {
    throw new Error("AndroidCode bridge is not ready yet");
  }
  return win.__androidCodeExtensionsCall;
}

export async function botsCall<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  const caller = getExtensionsCaller();
  const res = await caller(method, params);
  return res as T;
}

export const botsApi = {
  list: () => botsCall<BotListResponse>("bots.list"),
  get: (botId: string) => botsCall<BotDetailResponse>("bots.get", { botId }),
  create: (payload: Record<string, unknown>) => botsCall<BotDetailResponse>("bots.create", payload),
  update: (payload: Record<string, unknown>) => botsCall<BotDetailResponse>("bots.update", payload),
  rename: (botId: string, name: string) =>
    botsCall<BotDetailResponse>("bots.rename", { botId, name }),
  updateSoul: (botId: string, soulMarkdown: string, useSoulReplyStyle: boolean) =>
    botsCall<BotDetailResponse>("bots.updateSoul", { botId, soulMarkdown, useSoulReplyStyle }),
  setPaused: (botId: string, paused: boolean) =>
    botsCall<BotDetailResponse>("bots.setPaused", { botId, paused }),
  bulkSetPaused: (botIds: string[], paused: boolean) =>
    botsCall<BotListResponse>("bots.bulkSetPaused", { botIds, paused }),
  delete: (botId: string) => botsCall<BotListResponse>("bots.delete", { botId }),
  sendMessage: (botId: string, text: string) =>
    botsCall<BotDetailResponse>("bots.sendMessage", { botId, text }),
  searchMessages: (botId: string, query: string) =>
    botsCall<{ hits: Array<{ id: string; role: string; content: string; createdAtMs: number }> }>(
      "bots.searchMessages",
      { botId, query },
    ),
  saveMemory: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.saveMemory", payload),
  togglePinMemory: (botId: string, memoryId: string, pinned: boolean) =>
    botsCall<BotDetailResponse>("bots.togglePinMemory", { botId, memoryId, pinned }),
  deleteMemory: (botId: string, memoryId: string) =>
    botsCall<BotDetailResponse>("bots.deleteMemory", { botId, memoryId }),
  sendMemories: (fromBotId: string, toBotId: string, memoryIds: string[] = []) =>
    botsCall<{
      ok: boolean;
      sendJobId: string;
      copied: number;
      skippedDuplicates: number;
      toBotName: string;
    }>("bots.sendMemories", { fromBotId, toBotId, memoryIds }),
  undoSendMemories: (sendJobId: string) =>
    botsCall<{ ok: boolean; removed: number }>("bots.undoSendMemories", { sendJobId }),
  upsertGoal: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.upsertGoal", payload),
  deleteGoal: (botId: string, goalId: string) =>
    botsCall<BotDetailResponse>("bots.deleteGoal", { botId, goalId }),
  undoDeleteGoal: (botId: string) =>
    botsCall<BotDetailResponse>("bots.undoDeleteGoal", { botId }),
  updateProactive: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.updateProactive", payload),
  upsertSchedule: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.upsertSchedule", payload),
  toggleSchedule: (botId: string, scheduleId: string, enabled: boolean) =>
    botsCall<BotDetailResponse>("bots.toggleSchedule", { botId, scheduleId, enabled }),
  deleteSchedule: (botId: string, scheduleId: string) =>
    botsCall<BotDetailResponse>("bots.deleteSchedule", { botId, scheduleId }),
  runScheduleNow: (botId: string, scheduleId: string) =>
    botsCall<BotDetailResponse>("bots.runScheduleNow", { botId, scheduleId }),
  getDnd: () => botsCall<DndView>("bots.getDnd"),
  setDnd: (payload: Record<string, unknown>) => botsCall<DndView>("bots.setDnd", payload),
  refreshLibrary: (botId: string) =>
    botsCall<BotDetailResponse>("bots.refreshLibrary", { botId }),
  saveLibraryItem: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.saveLibraryItem", payload),
  deleteLibraryItem: (botId: string, itemId: string) =>
    botsCall<BotDetailResponse>("bots.deleteLibraryItem", { botId, itemId }),
  exportTemplate: (botId: string) =>
    botsCall<TemplateExportResponse>("bots.exportTemplate", { botId }),
  importTemplate: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.importTemplate", payload),
  marketplaceList: (forceRefresh = false) =>
    botsCall<MarketplaceResponse>("bots.marketplaceList", { forceRefresh }),
  marketplaceInstall: (pluginId: string, botId?: string) =>
    botsCall<{
      ok: boolean;
      pluginId: string;
      matchedConnectorId: string | null;
      skillCount: number;
    }>("bots.marketplaceInstall", botId ? { pluginId, botId } : { pluginId }),
  marketplaceUninstall: (pluginId: string, botId?: string) =>
    botsCall<{ ok: boolean }>(
      "bots.marketplaceUninstall",
      botId ? { pluginId, botId } : { pluginId },
    ),
  // Wave C-2: Complete 13 KiroCrew 0.16.0 Bots Extensions
  createChangeCard: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.createChangeCard", payload),
  applyChangeCard: (botId: string, cardId: string) =>
    botsCall<BotDetailResponse>("bots.applyChangeCard", { botId, cardId }),
  dismissChangeCard: (botId: string, cardId: string) =>
    botsCall<BotDetailResponse>("bots.dismissChangeCard", { botId, cardId }),
  undoChangeCard: (botId: string, cardId: string) =>
    botsCall<BotDetailResponse>("bots.undoChangeCard", { botId, cardId }),
  updateStarters: (botId: string, starters: string[]) =>
    botsCall<BotDetailResponse & { starterWarnings?: string[] }>("bots.updateStarters", {
      botId,
      starters,
    }),
  suggestGoals: (botId: string) =>
    botsCall<{ botId: string; suggestions: Array<{ title: string; metric_label: string; target_value: string }> }>(
      "bots.suggestGoals",
      { botId },
    ),
  updateAvatar: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.updateAvatar", payload),
  toggleStar: (botId: string, starred: boolean) =>
    botsCall<BotListResponse>("bots.toggleStar", { botId, starred }),
  listTeams: () => botsCall<{ teams: BotTeam[] }>("bots.listTeams"),
  upsertTeam: (payload: Record<string, unknown>) =>
    botsCall<{ teams: BotTeam[] }>("bots.upsertTeam", payload),
  deleteTeam: (teamId: string) =>
    botsCall<{ teams: BotTeam[] }>("bots.deleteTeam", { teamId }),
  updateBriefing: (botId: string, markdown: string) =>
    botsCall<BotDetailResponse>("bots.updateBriefing", { botId, markdown }),
  saveDashboard: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.saveDashboard", payload),
  refreshDashboard: (botId: string) =>
    botsCall<BotDetailResponse>("bots.refreshDashboard", { botId }),
  saveDashboardToLibrary: (botId: string) =>
    botsCall<BotDetailResponse>("bots.saveDashboardToLibrary", { botId }),
  spawnWorkerSession: (botId: string, prompt: string, title?: string) =>
    botsCall<BotDetailResponse>("bots.spawnWorkerSession", { botId, prompt, title }),
  freshStart: (botId: string) =>
    botsCall<BotDetailResponse & { preservedMemoriesCount?: number }>("bots.freshStart", { botId }),
  markRead: (botId: string) => botsCall<{ ok: boolean; isUnread?: boolean }>("bots.markRead", { botId }),
  markUnread: (botId: string) => botsCall<{ ok: boolean; isUnread?: boolean }>("bots.markUnread", { botId }),
  upsertHook: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.upsertHook", payload),
  deleteHook: (botId: string, hookId: string) =>
    botsCall<BotDetailResponse>("bots.deleteHook", { botId, hookId }),
  upsertLinkedChannel: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.upsertLinkedChannel", payload),
  deleteLinkedChannel: (botId: string, channelId: string) =>
    botsCall<BotDetailResponse>("bots.deleteLinkedChannel", { botId, channelId }),
  ingestChannelMessage: (payload: Record<string, unknown>) =>
    botsCall<{ ok: boolean; routedBotIds: string[] }>("bots.ingestChannelMessage", payload),
  exportCrewmateZip: (botId: string) =>
    botsCall<{
      filename: string;
      sizeBytes: number;
      base64Zip: string;
      entryNames: string[];
      leftOut: Array<{ field: string; reason: string }>;
      vettedBy: string;
    }>("bots.exportCrewmateZip", { botId }),
  importCrewmateZip: (base64Zip: string, name?: string) =>
    botsCall<BotDetailResponse>("bots.importCrewmateZip", name ? { base64Zip, name } : { base64Zip }),
  exportMemoryBackup: (botId: string) =>
    botsCall<{ backupJson: string }>("bots.exportMemoryBackup", { botId }),
  importMemoryBackup: (botId: string, backupJson: string, mode: "merge" | "replace" = "merge") =>
    botsCall<BotDetailResponse & { importedCount?: number; skippedCount?: number }>(
      "bots.importMemoryBackup",
      { botId, backupJson, mode },
    ),
  runMemoryDream: (botId: string) =>
    botsCall<{ botId: string; inspected: number; proposals: MemoryDreamProposal[] }>(
      "bots.runMemoryDream",
      { botId },
    ),
  applyDreamProposal: (botId: string, action: string, targetIds: string[]) =>
    botsCall<BotDetailResponse>("bots.applyDreamProposal", { botId, action, targetIds }),
  configureWebhook: (botId: string, enabled: boolean, rotateToken = false) =>
    botsCall<{ ok: boolean; enabled: boolean; token: string; webhookUrl: string }>(
      "bots.configureWebhook",
      { botId, enabled, rotateToken },
    ),
  testWakeNow: (botId: string, prompt?: string) =>
    botsCall<{ ok: boolean; workerSessionId?: string; replyPreview?: string }>(
      "bots.testWakeNow",
      { botId, prompt: prompt || "Test wake from AndroidCode", source: "manual-test" },
    ),
  getUsageWindow: (botId: string, window: "today" | "7d" | "30d" | "all") =>
    botsCall<UsageWindowResponse>("bots.getUsageWindow", { botId, window }),
  listAllSchedules: () =>
    botsCall<{ schedules: UnifiedBotScheduleItem[]; total: number }>("bots.listAllSchedules"),
  searchMemories: (botId: string, query: string, mode: "words" | "meaning") =>
    botsCall<{
      matches: Array<{
        id: string;
        topic: string;
        content: string;
        pinned: boolean;
        origin: string;
        score: number;
      }>;
    }>("bots.searchMemories", { botId, query, mode }),
  batchMemoryAction: (
    botId: string,
    action: "pin" | "unpin" | "delete" | "send",
    memoryIds: string[],
    targetBotId?: string,
  ) =>
    botsCall<BotDetailResponse>("bots.batchMemoryAction", {
      botId,
      action,
      memoryIds,
      ...(targetBotId ? { targetBotId } : {}),
    }),
  updateHeldLimits: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.updateHeldLimits", payload),
  resolveHeldOffer: (botId: string, offerId: string, approve: boolean) =>
    botsCall<BotDetailResponse>("bots.resolveHeldOffer", { botId, offerId, approve }),
  updateAutonudge: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.updateAutonudge", payload),
  checkAutonudge: (botId: string, force = false) =>
    botsCall<{ ok: boolean; shouldNudge: boolean; reason: string }>("bots.checkAutonudge", {
      botId,
      force,
    }),
  toggleCronLessonPin: (botId: string, lessonId: string, pinned: boolean) =>
    botsCall<BotDetailResponse>("bots.toggleCronLessonPin", { botId, lessonId, pinned }),
  deleteCronLesson: (botId: string, lessonId: string) =>
    botsCall<BotDetailResponse>("bots.deleteCronLesson", { botId, lessonId }),
  auditMemories: (botId: string) =>
    botsCall<{ audit: BotMemoryAuditReport }>("bots.auditMemories", { botId }),
  repairMemories: (botId: string) =>
    botsCall<BotDetailResponse & { repairedRemovedCount?: number }>("bots.repairMemories", {
      botId,
    }),
  // Wave C-3: Surpass Grok Bot & OpenAI Dots APIs
  listSharedMemories: () =>
    botsCall<{ memories: UserSharedMemory[] }>("bots.listSharedMemories"),
  saveSharedMemory: (payload: Record<string, unknown>) =>
    botsCall<{ memories: UserSharedMemory[] }>("bots.saveSharedMemory", payload),
  deleteSharedMemory: (id: string) =>
    botsCall<{ memories: UserSharedMemory[] }>("bots.deleteSharedMemory", { id }),
  updateMemory: (payload: {
    botId: string;
    memoryId: string;
    topic?: string;
    content?: string;
    locked?: boolean;
  }) => botsCall<BotDetailResponse>("bots.updateMemory", payload),
  importExternalMemory: (payload: {
    rawText: string;
    source?: "auto" | "chatgpt" | "claude" | "grok" | "markdown" | "text";
    botId?: string;
  }) =>
    botsCall<{
      ok: boolean;
      detectedSource: string;
      importedCount: number;
      skippedExisting: number;
      skippedForgotten: number;
      skippedSecrets: number;
      skippedLong: number;
    }>("bots.importExternalMemory", payload),
  getPersonalization: () =>
    botsCall<{ timezone: string; sharedMemoriesCount: number }>("bots.getPersonalization"),
  setTimezone: (timezone: string) =>
    botsCall<{ ok: boolean; timezone: string; sharedMemoriesCount: number }>("bots.setTimezone", {
      timezone,
    }),
  submitMessageFeedback: (payload: {
    botId: string;
    messageId: string;
    rating: "up" | "down";
    correctionNote?: string;
  }) =>
    botsCall<BotDetailResponse & { learnedMemoryId?: string | null }>(
      "bots.submitMessageFeedback",
      payload,
    ),
  setPrimaryBot: (botId: string) => botsCall<BotListResponse>("bots.setPrimaryBot", { botId }),
  updateSurpassSettings: (payload: Record<string, unknown>) =>
    botsCall<BotDetailResponse>("bots.updateSurpassSettings", payload),
  cancelActiveRun: (botId: string) =>
    botsCall<{ ok: boolean; cancelledActiveTurn: boolean; cancelledWorkers: number }>(
      "bots.cancelActiveRun",
      { botId },
    ),
  sendMessageRich: (payload: {
    botId: string;
    text: string;
    parentMsgId?: string;
    quoteText?: string;
    attachments?: BotMessageAttachment[];
  }) => botsCall<BotDetailResponse>("bots.sendMessageRich", payload),
  toggleMessageReaction: (botId: string, messageId: string, emoji: string) =>
    botsCall<BotDetailResponse>("bots.toggleMessageReaction", { botId, messageId, emoji }),
  toggleLibraryPin: (botId: string, itemId: string, pinned: boolean) =>
    botsCall<BotDetailResponse>("bots.toggleLibraryPin", { botId, itemId, pinned }),
  toggleLibraryStar: (botId: string, refKey: string, starred: boolean) =>
    botsCall<BotDetailResponse>("bots.toggleLibraryStar", { botId, refKey, starred }),
  setBotNotifications: (botId: string, enabled: boolean) =>
    botsCall<BotDetailResponse>("bots.setBotNotifications", { botId, enabled }),
  createTemplateDraft: (botId: string) =>
    botsCall<{ ok: boolean; template: BotSharedTemplate; detail: BotDetailResponse }>(
      "bots.createTemplateDraft",
      { botId },
    ),
  publishTemplate: (templateId: string, published: boolean) =>
    botsCall<{ ok: boolean; template: BotSharedTemplate; detail?: BotDetailResponse | null }>(
      "bots.publishTemplate",
      { templateId, published },
    ),
  deleteSharedTemplate: (templateId: string) =>
    botsCall<{ ok: boolean; templateId: string; detail?: BotDetailResponse | null }>(
      "bots.deleteSharedTemplate",
      { templateId },
    ),
  sendPeerMessage: (payload: {
    fromBotId: string;
    targetBotName: string;
    body: string;
    wakeTarget?: boolean;
  }) => botsCall<{ ok: boolean; status: string; replyPreview?: string }>("bots.sendPeerMessage", payload),
  listPeerMessages: (botId: string) =>
    botsCall<{ messages: BotPeerMessage[] }>("bots.listPeerMessages", { botId }),
  createGroupChat: (payload: {
    title: string;
    memberBotIds: string[];
    coordinatorBotId?: string;
    allowBotToBot?: boolean;
  }) => botsCall<BotGroupChatDetail>("bots.createGroupChat", payload),
  listGroupChats: () => botsCall<{ groups: BotGroupThread[] }>("bots.listGroupChats"),
  getGroupChat: (groupId: string) =>
    botsCall<BotGroupChatDetail>("bots.getGroupChat", { groupId }),
  sendGroupMessage: (payload: {
    groupId: string;
    text: string;
    replyToId?: string;
    attachments?: BotMessageAttachment[];
  }) => botsCall<BotGroupChatDetail>("bots.sendGroupMessage", payload),
  reactGroupMessage: (payload: {
    groupId: string;
    messageId: string;
    emoji: string;
    singleMode?: boolean;
  }) => botsCall<BotGroupChatDetail>("bots.reactGroupMessage", payload),
  deleteGroupChat: (groupId: string) =>
    botsCall<{ groups: BotGroupThread[] }>("bots.deleteGroupChat", { groupId }),
  listCustomRules: (botId?: string) =>
    botsCall<{ rules: BotCustomRule[] }>("bots.listCustomRules", botId ? { botId } : {}),
  upsertCustomRule: (payload: Record<string, unknown>) =>
    botsCall<{ rules: BotCustomRule[] }>("bots.upsertCustomRule", payload),
  deleteCustomRule: (ruleId: string, botId?: string) =>
    botsCall<{ rules: BotCustomRule[] }>(
      "bots.deleteCustomRule",
      botId ? { ruleId, botId } : { ruleId },
    ),
  updateOutboundDraft: (payload: {
    botId: string;
    draftId: string;
    recipient?: string;
    subject?: string;
    body?: string;
  }) => botsCall<BotDetailResponse>("bots.updateOutboundDraft", payload),
  sendOutboundDraft: (botId: string, draftId: string) =>
    botsCall<BotDetailResponse>("bots.sendOutboundDraft", { botId, draftId }),
  discardOutboundDraft: (botId: string, draftId: string) =>
    botsCall<BotDetailResponse>("bots.discardOutboundDraft", { botId, draftId }),
  sendAllOutboundDrafts: (botId: string) =>
    botsCall<BotDetailResponse>("bots.sendAllOutboundDrafts", { botId }),
  listVaultItems: (botId?: string) =>
    botsCall<{ items: BotVaultItem[] }>("bots.listVaultItems", botId ? { botId } : {}),
  saveVaultItem: (payload: Record<string, unknown>) =>
    botsCall<{ items: BotVaultItem[]; savedId?: string }>("bots.saveVaultItem", payload),
  deleteVaultItem: (itemId: string, botId?: string) =>
    botsCall<{ items: BotVaultItem[] }>(
      "bots.deleteVaultItem",
      botId ? { itemId, botId } : { itemId },
    ),
  getPendingOtpHandoff: (botId: string) =>
    botsCall<{ ok: boolean; pending: PendingOtpHandoff | null }>("bots.getPendingOtpHandoff", { botId }),
  cancelOtpHandoff: (botId: string, requestId?: string) =>
    botsCall<{ ok: boolean; cancelled: boolean }>("bots.cancelOtpHandoff", { botId, requestId }),
  submitOtpHandoff: (payload: {
    botId: string;
    requestId: string;
    currentOrigin: string;
    currentDocumentId?: string;
    filled: boolean;
  }) =>
    botsCall<{ ok: boolean; status?: string; llmResponse?: { status: string } }>(
      "bots.submitOtpHandoff",
      payload,
    ),
  getVaultSecurityPolicy: () =>
    botsCall<{ ok: boolean; policy: VaultSecurityPolicy }>("bots.getVaultSecurityPolicy"),
  setVaultSecurityPolicy: (patch: VaultPolicyMutationPayload) =>
    botsCall<{ ok: boolean; policy: VaultSecurityPolicy }>("bots.setVaultSecurityPolicy", patch),
  listVaultAuditLogs: (limit = 60) =>
    botsCall<{
      ok: boolean;
      entries: VaultAuditEntry[];
      securityTierCount?: number;
      auditIntegrity?: "ok" | "broken";
      auditIntegrityError?: string;
      blockedCount: number;
      policy: VaultSecurityPolicy;
    }>("bots.listVaultAuditLogs", { limit }),
  clearVaultAuditLogs: () =>
    botsCall<{ ok: boolean; entries: VaultAuditEntry[] }>("bots.clearVaultAuditLogs"),
  recordVaultClientAudit: (payload: {
    action: string;
    vaultId?: string;
    vaultLabel?: string;
    outcome?: string;
    detail?: string;
    botName?: string;
  }) => botsCall<{ ok: boolean }>("bots.recordVaultClientAudit", payload),
  addPageComment: (payload: {
    botId: string;
    pageId?: string;
    elementSelector: string;
    elementText?: string;
    commentText: string;
  }) => botsCall<BotDetailResponse>("bots.addPageComment", payload),
  deletePageComment: (botId: string, commentId: string) =>
    botsCall<BotDetailResponse>("bots.deletePageComment", { botId, commentId }),
  applyPageComments: (botId: string) =>
    botsCall<BotDetailResponse>("bots.applyPageComments", { botId }),
  triggerPageAction: (payload: {
    botId: string;
    actionKind: string;
    targetId?: string;
    label?: string;
  }) => botsCall<BotDetailResponse>("bots.triggerPageAction", payload),
  listSkills: (botId?: string) =>
    botsCall<{ skills: BotSkillItem[] }>("bots.listSkills", botId ? { botId } : {}),
  saveSkill: (payload: Record<string, unknown>) =>
    botsCall<{ skills: BotSkillItem[] }>("bots.saveSkill", payload),
  deleteSkill: (skillId: string, botId?: string) =>
    botsCall<{ skills: BotSkillItem[] }>(
      "bots.deleteSkill",
      botId ? { skillId, botId } : { skillId },
    ),
  saveTaughtSkill: (payload: Record<string, unknown>) =>
    botsCall<{ skills: BotSkillItem[] }>("bots.saveTaughtSkill", payload),
  teachRecordControl: (action: "start" | "stop") =>
    botsCall<{
      ok: boolean;
      manualFallback?: boolean;
      message?: string;
      steps?: Array<{
        action: string;
        packageName: string;
        targetText: string;
        value: string;
        tsMs: number;
      }>;
    }>("bots.teachRecordControl", { action }),
  captureScreenContext: () =>
    botsCall<{
      ok: boolean;
      blocked?: boolean;
      packageName?: string;
      nodeCount?: number;
      prompt?: string;
      error?: string;
    }>("bots.captureScreenContext"),
  listAvailableModels: () =>
    botsCall<AvailableModelsCatalogResponse>("bots.listAvailableModels"),
  getRoutineSuggestions: (botId: string) =>
    botsCall<{
      presets: RoutinePreset[];
      usageSavingTips: Array<{ scheduleId: string; title: string; tip: string }>;
    }>("bots.getRoutineSuggestions", { botId }),
  listTeamWizardPacks: () =>
    botsCall<{ packs: TeamWizardPack[] }>("bots.listTeamWizardPacks"),
  launchTeamWizardPack: (packId: string) =>
    botsCall<BotListResponse & { createdBotIds?: string[]; createdGroupId?: string }>(
      "bots.launchTeamWizardPack",
      { packId },
    ),
  globalSearch: (query: string) =>
    botsCall<{
      query: string;
      bots: Array<{
        id: string;
        botKey?: string;
        name: string;
        description: string;
        avatarShape: MascotShape;
        avatarColor: string;
        paused: boolean;
      }>;
      groups?: Array<{
        id: string;
        title: string;
        memberBotIds: string[];
        updatedAtMs: number;
      }>;
      messages: Array<{
        msgId: string;
        botId: string;
        botName: string;
        avatarShape?: MascotShape;
        avatarColor?: string;
        role: string;
        snippet: string;
        createdAtMs: number;
      }>;
      files?: Array<{
        id: string;
        botId: string;
        botName: string;
        kind: string;
        title: string;
        pathOrRef: string;
        summary: string;
        createdAtMs: number;
      }>;
      schedules: Array<{
        id: string;
        botId: string;
        botName: string;
        title: string;
        cronExpr: string;
        enabled?: boolean;
      }>;
      sharedMemories: Array<{ id: string; category: string; content: string }>;
    }>("bots.globalSearch", { query }),
  exportAuditLog: (limit = 200) =>
    botsCall<{ count: number; csv: string; records: unknown[] }>("bots.exportAuditLog", {
      limit,
    }),
  reactToMessage: (params: {
    botId: string;
    messageId: string;
    emoji: string;
    triggerBotFollowup?: boolean;
  }) =>
    botsCall<
      BotDetailResponse & {
        reactionResult?: {
          added: boolean;
          emoji: string;
          emotionHint: string;
          triggeredFollowup: boolean;
          followupMessageId?: string | null;
        };
      }
    >("bots.reactToMessage", params),
  addBotReaction: (botId: string, messageId: string, emoji: string) =>
    botsCall<{ ok: boolean; messageId: string; emoji: string; reactions: string[] }>(
      "bots.addBotReaction",
      { botId, messageId, emoji },
    ),
  getLiveStatus: (botId: string) =>
    botsCall<BotLiveStatusResponse>("bots.getLiveStatus", { botId }),
  readWorkspaceFile: (botId: string, path: string) =>
    botsCall<BotWorkspaceFileReadResponse>("bots.readWorkspaceFile", { botId, path }),
  saveWorkspaceFile: (params: {
    botId: string;
    name: string;
    subDir?: string;
    mimeType?: string;
    dataBase64?: string;
    textContent?: string;
  }) => botsCall<BotWorkspaceFileSaveResponse>("bots.saveWorkspaceFile", params),
  listConnectorsCatalog: async (): Promise<ConnectorCatalogMini[]> => {
    const res = (await botsCall<{
      connectors?: Array<{
        id: string;
        name: string;
        category: string;
        authStatus?: string;
        enabled?: boolean;
      }>;
    }>("connectors.listCatalog")) || { connectors: [] };
    return (res.connectors ?? []).map((c) => ({
      id: c.id,
      name: c.name,
      category: c.category,
      enabled: !!c.enabled,
      connected: !!c.enabled && c.authStatus === "connected",
    }));
  },
};

export function formatRelativeTimeVi(tsMs: number): string {
  if (!tsMs) return "";
  const now = new Date();
  const d = new Date(tsMs);
  const diffMs = now.getTime() - d.getTime();
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startYesterday = startToday - 86_400_000;

  if (tsMs >= startToday) {
    return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  }
  if (tsMs >= startYesterday) {
    return "Yesterday";
  }
  if (diffMs < 6 * 86_400_000) {
    const days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    return days[d.getDay()] ?? "";
  }
  const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  return `${months[d.getMonth()] ?? ""} ${d.getDate()}`;
}

export function formatChatTimestampVi(tsMs: number): string {
  const d = new Date(tsMs);
  const hm = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  const now = new Date();
  if (
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate()
  ) {
    return `Today ${hm}`;
  }
  const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  return `${months[d.getMonth()] ?? ""} ${d.getDate()}, ${hm}`;
}
