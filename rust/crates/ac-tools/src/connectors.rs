//! Unified App Connectors catalog, 4-level security policy, Turn Taint Tracker,
//! hard OTP/2FA blocker, `DeviceBridge` abstraction, and pure-Rust Microsoft Graph client.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::ToolDefinition;

/// 4-level risk classification for every connector action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorRisk {
    /// Pure read-only query; auto-runs when connector is enabled.
    Read,
    /// Reversible state write (create event, draft email, set alarm, create task).
    Write,
    /// Outbound side-effect or destructive action (send email/SMS, post, delete).
    External,
    /// Financial transaction, privilege escalation, or full UI automation (requires biometric).
    Money,
}

impl ConnectorRisk {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::External => "external",
            Self::Money => "money",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "write" => Self::Write,
            "external" => Self::External,
            "money" => Self::Money,
            _ => Self::Read,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorKind {
    OnDevice,
    GoogleWorkspaceMcp,
    MicrosoftGraph,
    SocialApi,
    RemoteMcp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorAuthMode {
    None,
    #[serde(rename = "mcp_oauth")]
    McpOAuth,
    #[serde(rename = "google_oauth")]
    GoogleOAuth,
    #[serde(rename = "microsoft_oauth")]
    MicrosoftOAuth,
    ApiKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorCategory {
    OnDevice,
    Social,
    Google,
    Microsoft,
    Productivity,
    Communication,
    Design,
    Developer,
    DataBusiness,
}

/// Static catalog metadata for a curated first-class connector.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorCatalogEntry {
    pub id: String,
    pub name: String,
    pub category: ConnectorCategory,
    pub kind: ConnectorKind,
    pub auth_mode: ConnectorAuthMode,
    pub description_en: String,
    pub description_vi: String,
    pub icon_key: String,
    pub accent_color: String,
    pub endpoint_url: String,
    pub default_scopes: Vec<String>,
    pub required_android_permissions: Vec<String>,
    pub default_risk: ConnectorRisk,
    pub sideload_only: bool,
    pub bundle_group: Option<String>,
    pub featured: bool,
}

/// Policy evaluation result for a connector tool invocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorPolicyDecision {
    AutoAllow,
    RequireApproval {
        risk: ConnectorRisk,
        require_biometric: bool,
        forced_by_taint: bool,
        reason: String,
    },
    Deny {
        reason: String,
    },
}

/// Evaluates whether a connector tool call may run automatically or must prompt the user.
///
/// Enforces the **Taint Rule**: once a turn has ingested untrusted content (email body,
/// push notification, scraped web page, or Accessibility UI tree), EVERY `External` or
/// `Money` action in that turn MUST ask explicit user confirmation — even in `full_access`
/// or when previously session-approved.
pub fn evaluate_connector_policy(
    risk: ConnectorRisk,
    tainted: bool,
    session_mode: &str,
    session_approved_write: bool,
) -> ConnectorPolicyDecision {
    let mode = session_mode.trim().to_ascii_lowercase();
    let is_plan = mode == "plan" || mode == "readonly" || mode == "read_only";
    let is_full =
        mode == "full" || mode == "full_access" || mode == "yolo" || mode == "bypasspermissions";

    if is_plan && risk != ConnectorRisk::Read {
        return ConnectorPolicyDecision::Deny {
            reason: "Plan / read-only mode blocks non-read connector actions.".to_string(),
        };
    }

    match risk {
        ConnectorRisk::Read => ConnectorPolicyDecision::AutoAllow,
        ConnectorRisk::Write => {
            if is_full || session_approved_write {
                ConnectorPolicyDecision::AutoAllow
            } else {
                ConnectorPolicyDecision::RequireApproval {
                    risk,
                    require_biometric: false,
                    forced_by_taint: false,
                    reason: "Write connector action requires confirmation.".to_string(),
                }
            }
        }
        ConnectorRisk::External => {
            if tainted {
                ConnectorPolicyDecision::RequireApproval {
                    risk,
                    require_biometric: false,
                    forced_by_taint: true,
                    reason: "Prompt-injection taint guard: untrusted data was read in this turn; external side-effect requires explicit confirmation.".to_string(),
                }
            } else {
                ConnectorPolicyDecision::RequireApproval {
                    risk,
                    require_biometric: false,
                    forced_by_taint: false,
                    reason: "External action (send/delete/publish) always requires explicit preview and confirmation.".to_string(),
                }
            }
        }
        ConnectorRisk::Money => ConnectorPolicyDecision::RequireApproval {
            risk,
            require_biometric: true,
            forced_by_taint: tainted,
            reason: if tainted {
                "Prompt-injection taint guard + Money/high-privilege action requires biometric confirmation.".to_string()
            } else {
                "Money or high-privilege system action requires explicit confirmation with biometric verification.".to_string()
            },
        },
    }
}

/// Tracks whether each agent turn has read untrusted external content (prompt injection defense).
#[derive(Debug, Default, Clone)]
pub struct TurnTaintTracker {
    tainted_turns: Arc<Mutex<HashSet<String>>>,
}

impl TurnTaintTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark_tainted(&self, turn_key: &str) {
        if let Ok(mut guard) = self.tainted_turns.lock() {
            if guard.len() > 256 {
                guard.clear();
            }
            guard.insert(turn_key.to_string());
        }
    }

    pub fn is_tainted(&self, turn_key: &str) -> bool {
        self.tainted_turns
            .lock()
            .map(|g| g.contains(turn_key))
            .unwrap_or(false)
    }

    pub fn clear_turn(&self, turn_key: &str) {
        if let Ok(mut guard) = self.tainted_turns.lock() {
            guard.remove(turn_key);
        }
    }
}

/// Returns true if a tool ingests untrusted external text (emails, push notifications, web pages, UI trees, social feeds).
pub fn tool_produces_untrusted_content(tool_name: &str) -> bool {
    let lower = tool_name.trim().to_ascii_lowercase();
    lower.starts_with("android.notifications.")
        || lower == "android.ui.snapshot"
        || lower == "android.clipboard.read"
        || lower.ends_with(".list_messages")
        || lower.ends_with(".read_messages")
        || lower.ends_with(".get_updates")
        || lower == "web_fetch"
        || lower == "web_search"
        || lower.starts_with("microsoft.outlook.list")
        || lower.starts_with("microsoft.outlook.read")
        || lower.starts_with("microsoft.teams.list")
        || lower.starts_with("social.x.search")
        || lower.starts_with("social.reddit.")
        || lower.starts_with("social.facebook.list")
        || lower.starts_with("social.instagram.list")
        || lower.starts_with("social.threads.list")
        || lower.contains("gmail")
        || lower.contains("firecrawl")
        || lower.contains("tavily")
        || lower.contains("apify")
        || lower.contains("exa")
        || lower.contains("slack")
        || lower.contains("intercom")
}

/// Classifies the security risk of any connector tool name.
pub fn classify_connector_tool_risk(tool_name: &str) -> ConnectorRisk {
    let lower = tool_name.trim().to_ascii_lowercase();

    // Money / financial / full device UI control
    if lower.starts_with("android.ui.") && lower != "android.ui.snapshot" {
        return ConnectorRisk::Money;
    }
    if (lower.contains("stripe") || lower.contains("paypal") || lower.contains("square"))
        && (lower.contains("charge")
            || lower.contains("refund")
            || lower.contains("transfer")
            || lower.contains("payout")
            || lower.contains("create_payment")
            || lower.contains("invoice")
            || lower.contains("delete"))
    {
        return ConnectorRisk::Money;
    }

    // External side effects (sending messages/emails/SMS, calling, sharing, deleting, publishing)
    if lower.contains("send_mail")
        || lower.contains("send_message")
        || lower.contains("send_business_message")
        || lower.contains("reply")
        || lower.contains("compose_sms")
        || lower.contains("phone.sms")
        || lower.contains("phone.dial")
        || lower.contains("open_chat")
        || lower.contains("share")
        || lower.contains("delete_")
        || lower.contains("remove_")
        || lower.contains("publish")
        || lower.contains("post_")
    {
        return ConnectorRisk::External;
    }

    // Reversible writes
    if lower.contains("create_")
        || lower.contains("append_")
        || lower.contains("set_alarm")
        || lower.contains("set_timer")
        || lower.contains("update_")
        || lower.contains("complete_")
        || lower.contains("draft")
        || lower.contains("open_map")
        || lower.contains("maps.")
        || lower.contains("youtube.open")
        || lower.contains("youtube.search")
        || lower.contains("app.open")
        || lower.contains("browser.open")
        || lower.contains("clipboard.write")
        || lower.contains("spotify.")
        || lower.contains("play_pause")
        || lower.contains("next")
        || lower.contains("previous")
    {
        return ConnectorRisk::Write;
    }

    // MCP tools act on external services and their names are chosen by the remote
    // server, so a neutral-looking name must never auto-run as Read.
    if lower.starts_with("mcp__") {
        return ConnectorRisk::Write;
    }

    ConnectorRisk::Read
}

/// Hard OTP / 2FA / security-code & bank-approval-link filter (defense in depth alongside Kotlin `OtpFilter.kt`).
/// Blocks Vietnamese and English verification codes and bank/3DS transaction approval URLs so agents
/// can never ingest banking/login OTPs or click-to-approve links (always on, not window-limited).
pub fn contains_otp_or_verification_code(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();

    // FX-G6 (RT-29h): Always block bank transaction approval / 3DS verification links
    // even when no explicit OTP keyword or digit code is present.
    let has_url = lower.contains("http://") || lower.contains("https://");
    if has_url
        && ["/3ds/", "/approve?", "ibanking", "xac-thuc", "confirm-tx"]
            .iter()
            .any(|marker| lower.contains(marker))
    {
        return true;
    }

    let keyword_hit = [
        "otp",
        "smartotp",
        "mã xác thực",
        "ma xac thuc",
        "mã xác minh",
        "ma xac minh",
        "mã bảo mật",
        "ma bao mat",
        "mã đăng nhập",
        "ma dang nhap",
        "mã kích hoạt",
        "ma kich hoat",
        "verification code",
        "security code",
        "passcode",
        "one-time password",
        "one time password",
        "login code",
        "2fa",
        "auth code",
        "do not share this code",
        "không chia sẻ mã",
        "khong chia se ma",
        "tuyệt đối không cung cấp mã",
    ]
    .iter()
    .any(|kw| lower.contains(kw));

    if !keyword_hit {
        return false;
    }

    // Confirm a 4–8 digit numeric or alphanumeric code token appears in the message
    if let Ok(re) = Regex::new(r"\b\d{4,8}\b") {
        if re.is_match(text) {
            return true;
        }
    }
    // Even without digits, explicit OTP/SmartOTP announcements should be withheld
    lower.contains("smartotp") || lower.contains("one-time password") || lower.contains("mã otp")
}

/// Computes SHA-256 hex digest of raw arguments for tamper-evident audit logging without storing secrets.
pub fn sha256_args_hex(raw_args: &str) -> String {
    let digest = Sha256::digest(raw_args.as_bytes());
    hex::encode(digest)
}

/// Redacts sensitive fields (body, content, token, secret, password, authorization) before writing audit logs.
pub fn redact_audit_args(args: &Value) -> String {
    fn walk(v: &Value) -> Value {
        match v {
            Value::Object(map) => {
                let mut out = serde_json::Map::new();
                for (k, val) in map {
                    let kl = k.to_ascii_lowercase();
                    if kl.contains("token")
                        || kl.contains("secret")
                        || kl.contains("password")
                        || kl.contains("authorization")
                        || kl == "body"
                        || kl == "html"
                        || kl == "text"
                        || kl == "message"
                        || kl == "content"
                    {
                        let len = val.as_str().map(|s| s.chars().count()).unwrap_or(0);
                        out.insert(k.clone(), json!(format!("[redacted:{len}ch]")));
                    } else {
                        out.insert(k.clone(), walk(val));
                    }
                }
                Value::Object(out)
            }
            Value::Array(arr) => Value::Array(arr.iter().take(20).map(walk).collect()),
            Value::String(s) => {
                if s.chars().count() > 160 {
                    let cut: String = s.chars().take(160).collect();
                    Value::String(format!("{cut}…"))
                } else {
                    Value::String(s.clone())
                }
            }
            other => other.clone(),
        }
    }
    serde_json::to_string(&walk(args)).unwrap_or_else(|_| "{}".to_string())
}

/// Errors returned by the Kotlin `DeviceConnectorHost` across JNI.
#[derive(Debug, Error, Clone, Serialize, Deserialize)]
pub enum DeviceBridgeError {
    #[error("Android permission required: {permission} ({rationale})")]
    NeedsPermission {
        permission: String,
        rationale: String,
    },
    #[error("Device connector unavailable: {reason}")]
    Unavailable { reason: String },
    #[error("Device connector failed: {message}")]
    Failed { message: String },
}

/// Synchronous bridge implemented by Android `:core` JNI (`DeviceConnectorHost`) and invoked
/// via `tokio::task::spawn_blocking` so async Tokio worker threads never stall.
pub trait DeviceBridge: Send + Sync {
    fn invoke_device_tool(
        &self,
        tool_name: &str,
        args_json: &str,
    ) -> Result<String, DeviceBridgeError>;
    fn check_permissions(&self, permissions: &[String]) -> BTreeMap<String, bool>;
    fn is_sideload_build(&self) -> bool {
        true
    }
    /// Hardware-encrypts and persists an OAuth credential blob into Android Keystore (`noBackupFilesDir`).
    fn persist_secret(&self, _credential_ref: &str, _value_json: &str) -> bool {
        false
    }
    /// Removes a persisted credential blob from Android Keystore.
    fn delete_persisted_secret(&self, _credential_ref: &str) -> bool {
        false
    }
}

/// Host fallback when running unit tests or desktop daemon without Android JNI attached.
#[derive(Debug, Default)]
pub struct UnavailableDeviceBridge;

impl DeviceBridge for UnavailableDeviceBridge {
    fn invoke_device_tool(
        &self,
        tool_name: &str,
        _args_json: &str,
    ) -> Result<String, DeviceBridgeError> {
        Err(DeviceBridgeError::Unavailable {
            reason: format!(
                "Android device bridge is not attached on this host (tool: {tool_name})"
            ),
        })
    }

    fn check_permissions(&self, permissions: &[String]) -> BTreeMap<String, bool> {
        permissions.iter().map(|p| (p.clone(), false)).collect()
    }
}

/// Curated catalog of 82 flagship real connectors (On-Device Android, Social & Messaging,
/// Google Suite, Microsoft 365, Official Remote MCP OAuth 2.1, and Zero-Auth Public MCPs).
pub fn builtin_connector_catalog() -> Vec<ConnectorCatalogEntry> {
    vec![
        // ── 1. On-Device Android Native Connectors (12 apps — 0 OAuth, offline-capable!) ──
        ConnectorCatalogEntry {
            id: "android.calendar".into(),
            name: "Lịch trên máy".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Read & create events directly from Android Calendar (includes synced Google/Outlook calendars, no OAuth needed).".into(),
            description_vi: "Đọc và tạo sự kiện trực tiếp trên Lịch Android (bao gồm cả lịch Google/Outlook đã đồng bộ, không cần OAuth).".into(),
            icon_key: "calendar".into(),
            accent_color: "#3B82F6".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![
                "android.permission.READ_CALENDAR".into(),
                "android.permission.WRITE_CALENDAR".into(),
            ],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "android.contacts".into(),
            name: "Danh bạ".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Search phone numbers and email addresses from your Android Contacts.".into(),
            description_vi: "Tìm nhanh số điện thoại và email từ Danh bạ trên điện thoại.".into(),
            icon_key: "contacts".into(),
            accent_color: "#10B981".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec!["android.permission.READ_CONTACTS".into()],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "android.alarm".into(),
            name: "Báo thức & Hẹn giờ".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Set alarms and countdown timers natively using Android Clock.".into(),
            description_vi: "Đặt báo thức và đồng hồ đếm ngược trực tiếp qua Đồng hồ Android.".into(),
            icon_key: "alarm".into(),
            accent_color: "#F59E0B".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "android.location".into(),
            name: "Vị trí GPS".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Read your current GPS coordinates on demand (works without Google Play Services).".into(),
            description_vi: "Lấy tọa độ vị trí hiện tại theo yêu cầu (chạy độc lập không cần Google Play Services).".into(),
            icon_key: "location".into(),
            accent_color: "#EF4444".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec!["android.permission.ACCESS_COARSE_LOCATION".into()],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "android.maps".into(),
            name: "Google Maps".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Search places and launch turn-by-turn navigation directly in Google Maps on your phone.".into(),
            description_vi: "Tìm địa điểm và mở chỉ đường trực tiếp trên ứng dụng Google Maps trên điện thoại.".into(),
            icon_key: "gmaps".into(),
            accent_color: "#34A853".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "android.youtube".into(),
            name: "YouTube".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Search tutorials, coding talks, or open videos directly in the YouTube Android app.".into(),
            description_vi: "Tìm kiếm video hoặc mở trực tiếp kênh & video trên ứng dụng YouTube Android.".into(),
            icon_key: "youtube".into(),
            accent_color: "#FF0000".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "android.phone".into(),
            name: "Điện thoại & SMS".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Prefill phone dialer or compose SMS messages (user always taps final Call / Send button).".into(),
            description_vi: "Mở sẵn bàn phím quay số hoặc soạn sẵn tin nhắn SMS (bạn luôn là người bấm Gọi / Gửi cuối cùng).".into(),
            icon_key: "phone".into(),
            accent_color: "#22C55E".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "android.clipboard".into(),
            name: "Bộ nhớ tạm & Chia sẻ".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Read/write Android clipboard (auto-redacts OTPs, bank cards & API tokens) and share text to any app.".into(),
            description_vi: "Đọc/ghi Clipboard Android (tự chặn mã OTP, thẻ ngân hàng & token) và chia sẻ sang bất kỳ app nào.".into(),
            icon_key: "clipboard".into(),
            accent_color: "#06B6D4".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "android.device".into(),
            name: "Thiết bị & Pin".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Inspect live battery level, charging state, Wi-Fi/5G network, free storage, and volume.".into(),
            description_vi: "Xem trực tiếp phần trăm pin, trạng thái sạc, mạng Wi-Fi/5G, dung lượng bộ nhớ và âm lượng.".into(),
            icon_key: "device".into(),
            accent_color: "#14B8A6".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "android.notifications".into(),
            name: "Thông báo & Trả lời nhanh".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Read/summarize notifications and quick-reply across messaging apps (hard OTP/2FA blocker always ON).".into(),
            description_vi: "Đọc, tóm tắt thông báo và trả lời nhanh mọi app nhắn tin (luôn chặn cứng 100% mã OTP/2FA).".into(),
            icon_key: "notifications".into(),
            accent_color: "#8B5CF6".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec!["special:notification_listener".into()],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "android.media".into(),
            name: "Trình phát nhạc".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Inspect now-playing track and control Spotify, YouTube Music, or any active Android media player.".into(),
            description_vi: "Xem bài hát đang phát và điều khiển Spotify, YouTube Music (Phát/Tạm dừng/Chuyển bài).".into(),
            icon_key: "media".into(),
            accent_color: "#22C55E".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec!["special:notification_listener".into()],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "android.ui".into(),
            name: "Tự động hóa giao diện (Accessibility)".into(),
            category: ConnectorCategory::OnDevice,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Sideload-only semantic UI control (snapshot/click/type/scroll) with allowlist, hard banking denylist, and emergency stop.".into(),
            description_vi: "Điều khiển giao diện app bất kỳ (chỉ bản Sideload), có allowlist, chặn cứng app ngân hàng/ví và nút dừng khẩn cấp.".into(),
            icon_key: "accessibility".into(),
            accent_color: "#F97316".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec!["special:accessibility".into()],
            default_risk: ConnectorRisk::Money,
            sideload_only: true,
            bundle_group: None,
            featured: false,
        },

        // ── 2. Social & Messaging (14 real apps — Native Android + Pure-Rust APIs + Remote MCP) ──
        ConnectorCatalogEntry {
            id: "social.telegram".into(),
            name: "Telegram".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::SocialApi,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "Read chats, check updates, and send Telegram messages via Bot API (@BotFather token).".into(),
            description_vi: "Đọc tin nhắn, xem cập nhật và gửi tin Telegram qua Bot API (dán token từ @BotFather).".into(),
            icon_key: "telegram".into(),
            accent_color: "#26A5E4".into(),
            endpoint_url: "https://api.telegram.org".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "android.whatsapp".into(),
            name: "WhatsApp".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Read & quick-reply WhatsApp notifications natively on Android, or open prefilled wa.me chats.".into(),
            description_vi: "Đọc & trả lời nhanh tin nhắn WhatsApp trên Android, hoặc mở thẳng khung chat wa.me điền sẵn nội dung.".into(),
            icon_key: "whatsapp".into(),
            accent_color: "#25D366".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec!["special:notification_listener".into()],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "android.messenger".into(),
            name: "Messenger".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Summarize unread Messenger chats and quick-reply directly via Android Notification RemoteInput.".into(),
            description_vi: "Tóm tắt tin chưa đọc và trả lời nhanh Messenger trực tiếp qua NotificationListener trên máy.".into(),
            icon_key: "messenger".into(),
            accent_color: "#0084FF".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec!["special:notification_listener".into()],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "android.zalo".into(),
            name: "Zalo".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Read Zalo message notifications, quick-reply directly, and open Zalo chats from AndroidCode.".into(),
            description_vi: "Đọc thông báo Zalo, trả lời nhanh trực tiếp và mở cuộc trò chuyện Zalo ngay từ AndroidCode.".into(),
            icon_key: "zalo".into(),
            accent_color: "#0068FF".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec!["special:notification_listener".into()],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "social.facebook".into(),
            name: "Facebook".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::SocialApi,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "Inspect Facebook Page posts and publish updates via Meta Graph API v21.0.".into(),
            description_vi: "Xem bài viết Fanpage Facebook và đăng bài có xác nhận qua Meta Graph API v21.0.".into(),
            icon_key: "facebook".into(),
            accent_color: "#1877F2".into(),
            endpoint_url: "https://graph.facebook.com/v21.0".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "social.instagram".into(),
            name: "Instagram".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::SocialApi,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "Browse Instagram Business/Creator posts, captions, and permalinks via Instagram Graph API.".into(),
            description_vi: "Xem bài đăng, caption và tương tác Instagram Business/Creator qua Instagram Graph API.".into(),
            icon_key: "instagram".into(),
            accent_color: "#E4405F".into(),
            endpoint_url: "https://graph.instagram.com/v21.0".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "social.x".into(),
            name: "X".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::SocialApi,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "Search recent posts, monitor trends, and publish tweets via official X API v2.".into(),
            description_vi: "Tìm bài đăng mới nhất, theo dõi xu hướng và đăng bài qua X (Twitter) API v2 chính thức.".into(),
            icon_key: "x".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: "https://api.x.com/2".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "social.discord".into(),
            name: "Discord".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::SocialApi,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "List servers, read channel history, and post updates via Discord REST API v10.".into(),
            description_vi: "Xem danh sách server, đọc lịch sử kênh và gửi tin nhắn qua Discord REST API v10.".into(),
            icon_key: "discord".into(),
            accent_color: "#5865F2".into(),
            endpoint_url: "https://discord.com/api/v10".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.slack".into(),
            name: "Slack".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Search channels, summarize threads, and post updates to Slack with preview approval.".into(),
            description_vi: "Tìm kênh, tóm tắt hội thoại và gửi tin nhắn lên Slack có xác nhận trước.".into(),
            icon_key: "slack".into(),
            accent_color: "#E01E5A".into(),
            endpoint_url: "https://mcp.slack.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "social.threads".into(),
            name: "Threads".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::SocialApi,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "Inspect your Meta Threads posts and conversations via official Threads Graph API.".into(),
            description_vi: "Đọc bài đăng và cuộc thảo luận trên Meta Threads qua Threads Graph API chính thức.".into(),
            icon_key: "threads".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: "https://graph.threads.net/v1.0".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "social.reddit".into(),
            name: "Reddit".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::SocialApi,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Search subreddits, tech discussions, and top threads instantly (zero login required).".into(),
            description_vi: "Tìm kiếm bài viết và thảo luận kỹ thuật trên mọi subreddit ngay lập tức (không cần đăng nhập).".into(),
            icon_key: "reddit".into(),
            accent_color: "#FF4500".into(),
            endpoint_url: "https://www.reddit.com".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "android.tiktok".into(),
            name: "TikTok".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Open TikTok search/profiles and share drafts directly to the TikTok Android app.".into(),
            description_vi: "Mở tìm kiếm, hồ sơ hoặc chia sẻ nội dung trực tiếp sang ứng dụng TikTok trên máy.".into(),
            icon_key: "tiktok".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "social.linkedin".into(),
            name: "LinkedIn".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::SocialApi,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "Inspect LinkedIn profile identity and professional updates via LinkedIn REST API.".into(),
            description_vi: "Xem thông tin hồ sơ và hoạt động chuyên môn qua LinkedIn REST API.".into(),
            icon_key: "linkedin".into(),
            accent_color: "#0A66C2".into(),
            endpoint_url: "https://api.linkedin.com/v2".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.intercom".into(),
            name: "Intercom".into(),
            category: ConnectorCategory::Social,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Search customer conversations, support tickets, and help articles via official Intercom MCP.".into(),
            description_vi: "Tìm kiếm hội thoại khách hàng và ticket hỗ trợ qua Intercom MCP chính thức.".into(),
            icon_key: "intercom".into(),
            accent_color: "#286EFA".into(),
            endpoint_url: "https://mcp.intercom.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },

        // ── 3. Google Suite Bundle (10 apps — Unified 1-Tap Google OAuth + Pure-Rust REST) ──
        ConnectorCatalogEntry {
            id: "google.gmail".into(),
            name: "Gmail".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Search, read, draft, and manage email via Google Workspace MCP & Gmail REST API.".into(),
            description_vi: "Tìm kiếm, đọc, soạn nháp và quản lý Gmail qua Google Workspace MCP & Gmail API.".into(),
            icon_key: "gmail".into(),
            accent_color: "#EA4335".into(),
            endpoint_url: "https://gmailmcp.googleapis.com/mcp/v1".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/gmail.readonly".into(),
                "https://www.googleapis.com/auth/gmail.compose".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "google.drive".into(),
            name: "Google Drive".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Search, list, read, and organize files across Google Drive.".into(),
            description_vi: "Tìm kiếm, đọc và quản lý tệp tin trên Google Drive.".into(),
            icon_key: "gdrive".into(),
            accent_color: "#34A853".into(),
            endpoint_url: "https://drivemcp.googleapis.com/mcp/v1".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/drive.file".into(),
                "https://www.googleapis.com/auth/drive.readonly".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "google.calendar".into(),
            name: "Google Calendar".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Search cloud events, check availability, and schedule meetings in Google Calendar.".into(),
            description_vi: "Tìm sự kiện cloud, kiểm tra lịch trống và đặt lịch họp trên Google Calendar.".into(),
            icon_key: "gcalendar".into(),
            accent_color: "#4285F4".into(),
            endpoint_url: "https://calendarmcp.googleapis.com/mcp/v1".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/calendar".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "google.docs".into(),
            name: "Google Docs".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Read document contents and create new Google Docs directly from your sessions.".into(),
            description_vi: "Đọc nội dung tài liệu và tạo mới văn bản Google Docs trực tiếp từ AndroidCode.".into(),
            icon_key: "gdocs".into(),
            accent_color: "#4285F4".into(),
            endpoint_url: "https://docs.googleapis.com/v1".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/documents".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "google.sheets".into(),
            name: "Google Sheets".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Read spreadsheet ranges and append structured rows to Google Sheets.".into(),
            description_vi: "Đọc vùng dữ liệu và ghi thêm dòng mới vào bảng tính Google Sheets.".into(),
            icon_key: "gsheets".into(),
            accent_color: "#0F9D58".into(),
            endpoint_url: "https://sheets.googleapis.com/v4".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/spreadsheets".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "google.slides".into(),
            name: "Google Slides".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Inspect presentation decks, titles, and slide structure in Google Slides.".into(),
            description_vi: "Đọc cấu trúc trang trình bày và nội dung slide trên Google Slides.".into(),
            icon_key: "gslides".into(),
            accent_color: "#F4B400".into(),
            endpoint_url: "https://slides.googleapis.com/v1".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/presentations.readonly".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "google.tasks".into(),
            name: "Google Tasks".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Create, complete, and organize task lists in Google Tasks.".into(),
            description_vi: "Tạo, hoàn thành và sắp xếp danh sách việc cần làm trên Google Tasks.".into(),
            icon_key: "gtasks".into(),
            accent_color: "#2563EB".into(),
            endpoint_url: "https://tasksmcp.googleapis.com/mcp/v1".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/tasks".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "google.youtube_api".into(),
            name: "YouTube Data".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Search YouTube videos, channels, and metadata via official YouTube Data API v3.".into(),
            description_vi: "Tìm kiếm video, kênh và dữ liệu YouTube qua YouTube Data API v3 chính thức.".into(),
            icon_key: "youtube".into(),
            accent_color: "#FF0000".into(),
            endpoint_url: "https://www.googleapis.com/youtube/v3".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/youtube.readonly".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "google.analytics".into(),
            name: "Google Analytics".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Run GA4 active-user and pageview reports via Google Analytics Data API.".into(),
            description_vi: "Chạy báo cáo lượt truy cập & người dùng GA4 qua Google Analytics Data API.".into(),
            icon_key: "ganalytics".into(),
            accent_color: "#F9AB00".into(),
            endpoint_url: "https://analyticsdata.googleapis.com/v1beta".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/analytics.readonly".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "google.search_console".into(),
            name: "Google Search Console".into(),
            category: ConnectorCategory::Google,
            kind: ConnectorKind::GoogleWorkspaceMcp,
            auth_mode: ConnectorAuthMode::GoogleOAuth,
            description_en: "Inspect verified sites and query top SEO search keywords & clicks.".into(),
            description_vi: "Kiểm tra website và truy vấn từ khóa SEO, lượt click từ Google Search Console.".into(),
            icon_key: "gsearchconsole".into(),
            accent_color: "#4285F4".into(),
            endpoint_url: "https://www.googleapis.com/webmasters/v3".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "https://www.googleapis.com/auth/webmasters.readonly".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: Some("google_workspace".into()),
            featured: false,
        },

        // ── 4. Microsoft 365 Bundle (5 apps — Pure-Rust Microsoft Graph + OAuth 2.0 PKCE!) ──
        ConnectorCatalogEntry {
            id: "microsoft.outlook".into(),
            name: "Microsoft Outlook".into(),
            category: ConnectorCategory::Microsoft,
            kind: ConnectorKind::MicrosoftGraph,
            auth_mode: ConnectorAuthMode::MicrosoftOAuth,
            description_en: "Search, read, send Outlook email and manage Calendar events (personal & work accounts).".into(),
            description_vi: "Tìm, đọc, gửi email và quản lý lịch Outlook (hỗ trợ cả tài khoản cá nhân lẫn công ty).".into(),
            icon_key: "outlook".into(),
            accent_color: "#0078D4".into(),
            endpoint_url: "https://graph.microsoft.com/v1.0".into(),
            default_scopes: vec![
                "openid".into(),
                "profile".into(),
                "email".into(),
                "offline_access".into(),
                "Mail.Read".into(),
                "Mail.Send".into(),
                "Calendars.ReadWrite".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: Some("microsoft_365".into()),
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "microsoft.onedrive".into(),
            name: "OneDrive".into(),
            category: ConnectorCategory::Microsoft,
            kind: ConnectorKind::MicrosoftGraph,
            auth_mode: ConnectorAuthMode::MicrosoftOAuth,
            description_en: "Search, list, and read documents across OneDrive and SharePoint.".into(),
            description_vi: "Tìm kiếm, liệt kê và đọc tài liệu trên OneDrive và SharePoint.".into(),
            icon_key: "onedrive".into(),
            accent_color: "#0364B8".into(),
            endpoint_url: "https://graph.microsoft.com/v1.0".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "offline_access".into(),
                "Files.Read.All".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: Some("microsoft_365".into()),
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "microsoft.todo".into(),
            name: "Microsoft To Do".into(),
            category: ConnectorCategory::Microsoft,
            kind: ConnectorKind::MicrosoftGraph,
            auth_mode: ConnectorAuthMode::MicrosoftOAuth,
            description_en: "List, create, and complete personal or work tasks in Microsoft To Do.".into(),
            description_vi: "Xem, tạo và đánh dấu hoàn thành công việc trên Microsoft To Do.".into(),
            icon_key: "mstodo".into(),
            accent_color: "#2564CF".into(),
            endpoint_url: "https://graph.microsoft.com/v1.0".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "offline_access".into(),
                "Tasks.ReadWrite".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: Some("microsoft_365".into()),
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "microsoft.onenote".into(),
            name: "Microsoft OneNote".into(),
            category: ConnectorCategory::Microsoft,
            kind: ConnectorKind::MicrosoftGraph,
            auth_mode: ConnectorAuthMode::MicrosoftOAuth,
            description_en: "Browse notebooks and read pages from Microsoft OneNote.".into(),
            description_vi: "Duyệt sổ tay và đọc các trang ghi chú từ Microsoft OneNote.".into(),
            icon_key: "onenote".into(),
            accent_color: "#7719AA".into(),
            endpoint_url: "https://graph.microsoft.com/v1.0".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "offline_access".into(),
                "Notes.Read".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: Some("microsoft_365".into()),
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "microsoft.teams".into(),
            name: "Microsoft Teams".into(),
            category: ConnectorCategory::Microsoft,
            kind: ConnectorKind::MicrosoftGraph,
            auth_mode: ConnectorAuthMode::MicrosoftOAuth,
            description_en: "Read chats and send messages in Microsoft Teams (work/school Entra ID accounts).".into(),
            description_vi: "Đọc đoạn chat và gửi tin nhắn trên Microsoft Teams (dành cho tài khoản công ty/trường học).".into(),
            icon_key: "teams".into(),
            accent_color: "#5059C9".into(),
            endpoint_url: "https://graph.microsoft.com/v1.0".into(),
            default_scopes: vec![
                "openid".into(),
                "email".into(),
                "offline_access".into(),
                "Chat.ReadWrite".into(),
            ],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: Some("microsoft_365".into()),
            featured: false,
        },

        // ── 5. Productivity & Docs (13 Official Live-Verified Remote MCPs) ───────────────
        ConnectorCatalogEntry {
            id: "mcp.notion".into(),
            name: "Notion".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Search Notion pages and databases, create and update records via official Notion MCP.".into(),
            description_vi: "Tìm trang & database Notion, tạo và cập nhật tài liệu qua Notion MCP chính thức.".into(),
            icon_key: "notion".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: "https://mcp.notion.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.atlassian".into(),
            name: "Atlassian".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Official Atlassian Rovo MCP v2 for Jira issues, sprints, Confluence docs, and Bitbucket.".into(),
            description_vi: "Atlassian MCP v2 chính thức cho Jira, Confluence và Bitbucket.".into(),
            icon_key: "atlassian".into(),
            accent_color: "#0052CC".into(),
            endpoint_url: "https://mcp.atlassian.com/v2/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.linear".into(),
            name: "Linear".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Manage Linear issues, cycles, projects, and roadmaps directly from AndroidCode.".into(),
            description_vi: "Quản lý issue, sprint và roadmap trên Linear trực tiếp từ AndroidCode.".into(),
            icon_key: "linear".into(),
            accent_color: "#5E6AD2".into(),
            endpoint_url: "https://mcp.linear.app/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.asana".into(),
            name: "Asana".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Track Asana projects, tasks, milestones, and team updates via Asana MCP v2.".into(),
            description_vi: "Theo dõi dự án, công việc và tiến độ đội nhóm trên Asana qua Asana MCP v2.".into(),
            icon_key: "asana".into(),
            accent_color: "#F06A6A".into(),
            endpoint_url: "https://mcp.asana.com/v2/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.monday".into(),
            name: "Monday.com".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Query boards, update items, and automate CRM/project workflows on Monday.com.".into(),
            description_vi: "Xem bảng công việc, cập nhật item và tự động hóa quy trình trên Monday.com.".into(),
            icon_key: "monday".into(),
            accent_color: "#FF3D57".into(),
            endpoint_url: "https://mcp.monday.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.clickup".into(),
            name: "ClickUp".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Create tasks, inspect lists, and manage docs in ClickUp via official ClickUp MCP.".into(),
            description_vi: "Tạo công việc, theo dõi danh sách và quản lý tài liệu trên ClickUp MCP.".into(),
            icon_key: "clickup".into(),
            accent_color: "#7B68EE".into(),
            endpoint_url: "https://mcp.clickup.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.todoist".into(),
            name: "Todoist".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Capture tasks, organize projects, and complete daily checklists via official Todoist MCP.".into(),
            description_vi: "Thêm việc cần làm, sắp xếp dự án và hoàn thành checklist hằng ngày trên Todoist.".into(),
            icon_key: "todoist".into(),
            accent_color: "#E44332".into(),
            endpoint_url: "https://ai.todoist.net/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.airtable".into(),
            name: "Airtable".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Query Airtable bases, inspect schemas, and create or update structured records.".into(),
            description_vi: "Truy vấn bảng dữ liệu Airtable, xem schema và thêm/sửa bản ghi trực tiếp.".into(),
            icon_key: "airtable".into(),
            accent_color: "#18BFFF".into(),
            endpoint_url: "https://mcp.airtable.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.miro".into(),
            name: "Miro".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Read whiteboards, sticky notes, and architecture diagrams via official Miro MCP.".into(),
            description_vi: "Đọc bảng trắng, ghi chú và sơ đồ kiến trúc trực tiếp từ Miro MCP chính thức.".into(),
            icon_key: "miro".into(),
            accent_color: "#FFD02F".into(),
            endpoint_url: "https://mcp.miro.com/".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.dropbox".into(),
            name: "Dropbox".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Search cloud files, read shared folders, and organize documents in Dropbox.".into(),
            description_vi: "Tìm kiếm tệp, đọc thư mục chia sẻ và quản lý tài liệu trên Dropbox.".into(),
            icon_key: "dropbox".into(),
            accent_color: "#0061FF".into(),
            endpoint_url: "https://mcp.dropbox.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.box".into(),
            name: "Box".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Search enterprise files, read documents, and organize folders in Box.".into(),
            description_vi: "Tìm kiếm và đọc tài liệu lưu trữ trên Box.".into(),
            icon_key: "box".into(),
            accent_color: "#0061D5".into(),
            endpoint_url: "https://mcp.box.com".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.docusign".into(),
            name: "DocuSign".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "Inspect envelopes, agreement status, and templates via official DocuSign MCP.".into(),
            description_vi: "Kiểm tra hợp đồng, trạng thái ký số và mẫu tài liệu trên DocuSign MCP.".into(),
            icon_key: "docusign".into(),
            accent_color: "#4C00FF".into(),
            endpoint_url: "https://mcp.docusign.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.zapier".into(),
            name: "Zapier".into(),
            category: ConnectorCategory::Productivity,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Bridge 7,000+ apps and trigger automated multi-step Zaps via official Zapier MCP.".into(),
            description_vi: "Kết nối hơn 7.000 ứng dụng và kích hoạt luồng tự động hóa qua Zapier MCP chính thức.".into(),
            icon_key: "zapier".into(),
            accent_color: "#FF4F00".into(),
            endpoint_url: "https://mcp.zapier.com/api/mcp/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::External,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },

        // ── 6. Design & Media (5 real apps) ─────────────────────────────────────────────
        ConnectorCatalogEntry {
            id: "mcp.figma".into(),
            name: "Figma".into(),
            category: ConnectorCategory::Design,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Inspect Figma frames, design tokens, and convert UI mockups directly into production code.".into(),
            description_vi: "Đọc frame, design token từ Figma và chuyển thẳng thiết kế thành code.".into(),
            icon_key: "figma".into(),
            accent_color: "#A259FF".into(),
            endpoint_url: "https://mcp.figma.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.canva".into(),
            name: "Canva".into(),
            category: ConnectorCategory::Design,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Create, edit, resize, and brand-check Canva designs via Canva AI Connector MCP.".into(),
            description_vi: "Tạo, chỉnh sửa, đổi cỡ và xuất thiết kế Canva qua Canva MCP.".into(),
            icon_key: "canva".into(),
            accent_color: "#00C4CC".into(),
            endpoint_url: "https://mcp.canva.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.webflow".into(),
            name: "Webflow".into(),
            category: ConnectorCategory::Design,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Inspect Webflow sites, CMS collections, and publish visual web updates via Webflow MCP.".into(),
            description_vi: "Quản lý website Webflow, dữ liệu CMS và xuất bản trang qua Webflow MCP.".into(),
            icon_key: "webflow".into(),
            accent_color: "#146EF5".into(),
            endpoint_url: "https://mcp.webflow.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.wix".into(),
            name: "Wix".into(),
            category: ConnectorCategory::Design,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Manage Wix sites, storefronts, bookings, and content via official Wix MCP.".into(),
            description_vi: "Quản lý website, cửa hàng và nội dung Wix qua Wix MCP chính thức.".into(),
            icon_key: "wix".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: "https://mcp.wix.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "android.spotify".into(),
            name: "Spotify".into(),
            category: ConnectorCategory::Design,
            kind: ConnectorKind::OnDevice,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Search tracks/playlists and control Spotify playback directly on your Android phone.".into(),
            description_vi: "Tìm kiếm bài hát, playlist và điều khiển phát nhạc Spotify trực tiếp trên điện thoại.".into(),
            icon_key: "spotify".into(),
            accent_color: "#1DB954".into(),
            endpoint_url: String::new(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },

        // ── 7. Developer & AI Tools (13 Live-Verified Remote MCPs including 3 Zero-Auth Public MCPs!) ──
        ConnectorCatalogEntry {
            id: "mcp.github".into(),
            name: "GitHub".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Inspect repositories, PRs, issues, CI runs, and code search via GitHub Remote MCP.".into(),
            description_vi: "Xem repo, PR, issues, tiến trình CI và tìm code qua GitHub Remote MCP.".into(),
            icon_key: "github".into(),
            accent_color: "#E4E4E7".into(),
            endpoint_url: "https://api.githubcopilot.com/mcp/".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.context7".into(),
            name: "Context7".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Pull up-to-date official library docs & code examples for any framework (instant, zero login).".into(),
            description_vi: "Tra cứu tài liệu & ví dụ code mới nhất của mọi thư viện lập trình (bật dùng ngay, không cần đăng nhập).".into(),
            icon_key: "context7".into(),
            accent_color: "#10B981".into(),
            endpoint_url: "https://mcp.context7.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.deepwiki".into(),
            name: "DeepWiki".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Ask architecture questions and browse AI wikis for any public GitHub repo (instant, zero login).".into(),
            description_vi: "Hỏi đáp kiến trúc & đọc tài liệu tự động của mọi repo GitHub công khai (bật dùng ngay, không cần đăng nhập).".into(),
            icon_key: "deepwiki".into(),
            accent_color: "#38BDF8".into(),
            endpoint_url: "https://mcp.deepwiki.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.huggingface".into(),
            name: "Hugging Face".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Search AI models, datasets, research papers, and Spaces via official Hugging Face MCP (zero login).".into(),
            description_vi: "Tìm mô hình AI, dataset, bài báo khoa học và Spaces qua Hugging Face MCP (bật dùng ngay).".into(),
            icon_key: "huggingface".into(),
            accent_color: "#FFD21E".into(),
            endpoint_url: "https://huggingface.co/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.vercel".into(),
            name: "Vercel".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Monitor deployments, inspect build logs, and manage Vercel web apps & domains.".into(),
            description_vi: "Theo dõi deploy, xem log build và quản lý dự án web trên Vercel.".into(),
            icon_key: "vercel".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: "https://mcp.vercel.com".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.cloudflare".into(),
            name: "Cloudflare".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Build, inspect, and deploy Cloudflare Workers, KV, D1, R2, and DNS.".into(),
            description_vi: "Quản lý và triển khai Cloudflare Workers, KV, D1, R2 và DNS.".into(),
            icon_key: "cloudflare".into(),
            accent_color: "#F38020".into(),
            endpoint_url: "https://bindings.mcp.cloudflare.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.supabase".into(),
            name: "Supabase".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Query Postgres schemas, run migrations, inspect logs, and manage Edge Functions.".into(),
            description_vi: "Truy vấn Postgres, chạy migration, xem log và quản lý Supabase Edge Functions.".into(),
            icon_key: "supabase".into(),
            accent_color: "#3ECF8E".into(),
            endpoint_url: "https://mcp.supabase.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.neon".into(),
            name: "Neon".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Manage serverless Postgres branches, run SQL queries, and tune indexes via Neon MCP.".into(),
            description_vi: "Quản lý nhánh Postgres serverless, chạy SQL và tối ưu hiệu năng qua Neon MCP.".into(),
            icon_key: "neon".into(),
            accent_color: "#00E599".into(),
            endpoint_url: "https://mcp.neon.tech/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.prisma".into(),
            name: "Prisma".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Provision Prisma Postgres databases, inspect schemas, and manage backups via Prisma MCP.".into(),
            description_vi: "Khởi tạo cơ sở dữ liệu Prisma Postgres, xem schema và quản lý backup qua Prisma MCP.".into(),
            icon_key: "prisma".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: "https://mcp.prisma.io/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.netlify".into(),
            name: "Netlify".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Deploy web projects, inspect build logs, and configure environment variables on Netlify.".into(),
            description_vi: "Triển khai web, xem nhật ký build và cấu hình biến môi trường trên Netlify.".into(),
            icon_key: "netlify".into(),
            accent_color: "#00C7B7".into(),
            endpoint_url: "https://netlify-mcp.netlify.app/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.render".into(),
            name: "Render".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::ApiKey,
            description_en: "Inspect Render web services, deploy status, metrics, and runtime logs with a Render API key.".into(),
            description_vi: "Xem dịch vụ web, trạng thái deploy, thông số và log hệ thống qua Render MCP API key.".into(),
            icon_key: "render".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: "https://mcp.render.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.sentry".into(),
            name: "Sentry".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Pull crash stack traces, triage production errors, and trace root causes via Sentry MCP.".into(),
            description_vi: "Đọc crash log production, phân tích stack trace và tìm nguyên nhân lỗi qua Sentry MCP.".into(),
            icon_key: "sentry".into(),
            accent_color: "#6C5FC7".into(),
            endpoint_url: "https://mcp.sentry.dev/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.datadog".into(),
            name: "Datadog".into(),
            category: ConnectorCategory::Developer,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Query production logs, APM traces, metrics, monitors, and dashboards via Datadog MCP.".into(),
            description_vi: "Truy vấn log production, APM trace, chỉ số cảnh báo và dashboard qua Datadog MCP.".into(),
            icon_key: "datadog".into(),
            accent_color: "#632CA6".into(),
            endpoint_url: "https://mcp.datadoghq.com/api/unstable/mcp-server/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },

        // ── 8. Research, Analytics & Finance (10 Live-Verified Remote MCPs) ──────────────
        ConnectorCatalogEntry {
            id: "mcp.firecrawl".into(),
            name: "Firecrawl".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Search the live web, scrape dynamic pages into clean Markdown, and crawl sites with browser sign-in.".into(),
            description_vi: "Tìm kiếm web thời gian thực, cào trang web động sang Markdown sạch không cần dán API key.".into(),
            icon_key: "firecrawl".into(),
            accent_color: "#FF5A1F".into(),
            endpoint_url: "https://mcp.firecrawl.dev/v2/mcp-oauth".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.exa".into(),
            name: "Exa Search".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::None,
            description_en: "Neural web & code search engine built for AI research (instant 1-tap toggle, zero login).".into(),
            description_vi: "Công cụ tìm kiếm web & mã nguồn bằng AI (bật dùng ngay trong 1 chạm, không cần đăng nhập).".into(),
            icon_key: "exa".into(),
            accent_color: "#2563EB".into(),
            endpoint_url: "https://mcp.exa.ai/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: true,
        },
        ConnectorCatalogEntry {
            id: "mcp.tavily".into(),
            name: "Tavily".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Real-time AI web search, page extraction, and deep research via official Tavily MCP.".into(),
            description_vi: "Tìm kiếm web thời gian thực, trích xuất nội dung và nghiên cứu sâu qua Tavily MCP.".into(),
            icon_key: "tavily".into(),
            accent_color: "#3B82F6".into(),
            endpoint_url: "https://mcp.tavily.com/mcp/".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.apify".into(),
            name: "Apify".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Run thousands of web scrapers, social/e-commerce extractors, and Actors via Apify MCP.".into(),
            description_vi: "Chạy hàng nghìn bot cào dữ liệu web, mạng xã hội & thương mại điện tử qua Apify MCP.".into(),
            icon_key: "apify".into(),
            accent_color: "#00B67A".into(),
            endpoint_url: "https://mcp.apify.com".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.posthog".into(),
            name: "PostHog".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Inspect product analytics, funnels, feature flags, and session error tracking.".into(),
            description_vi: "Xem chỉ số phân tích sản phẩm, feature flags và theo dõi lỗi trên PostHog.".into(),
            icon_key: "posthog".into(),
            accent_color: "#1D4AFF".into(),
            endpoint_url: "https://mcp.posthog.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.amplitude".into(),
            name: "Amplitude".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Query product funnels, retention charts, and user cohorts via official Amplitude MCP.".into(),
            description_vi: "Truy vấn phễu chuyển đổi, tỷ lệ giữ chân và nhóm người dùng qua Amplitude MCP.".into(),
            icon_key: "amplitude".into(),
            accent_color: "#1E61F0".into(),
            endpoint_url: "https://mcp.amplitude.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Read,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.hubspot".into(),
            name: "HubSpot".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Search and update CRM contacts, companies, deals, and support tickets.".into(),
            description_vi: "Tìm và cập nhật khách hàng, hợp đồng và ticket chăm sóc trên HubSpot CRM.".into(),
            icon_key: "hubspot".into(),
            accent_color: "#FF7A59".into(),
            endpoint_url: "https://mcp.hubspot.com".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Write,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.stripe".into(),
            name: "Stripe".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Inspect customers, revenue, and subscriptions (write/refund actions enforce Money biometric gate).".into(),
            description_vi: "Xem doanh thu, khách hàng & gói cước Stripe (mọi thao tác ghi/hoàn tiền bắt buộc xác thực sinh trắc học).".into(),
            icon_key: "stripe".into(),
            accent_color: "#635BFF".into(),
            endpoint_url: "https://mcp.stripe.com".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Money,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.paypal".into(),
            name: "PayPal".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Inspect invoices, orders, and transactions via official PayPal MCP (Money biometric gate enforced).".into(),
            description_vi: "Kiểm tra hóa đơn, đơn hàng và giao dịch PayPal MCP (bắt buộc sinh trắc học khi thanh toán/hoàn tiền).".into(),
            icon_key: "paypal".into(),
            accent_color: "#003087".into(),
            endpoint_url: "https://mcp.paypal.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Money,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
        ConnectorCatalogEntry {
            id: "mcp.square".into(),
            name: "Square".into(),
            category: ConnectorCategory::DataBusiness,
            kind: ConnectorKind::RemoteMcp,
            auth_mode: ConnectorAuthMode::McpOAuth,
            description_en: "Inspect POS orders, catalog items, and sales summaries via official Square MCP (Money gate).".into(),
            description_vi: "Xem đơn hàng POS, kho hàng và doanh số trên Square MCP (có lớp bảo vệ giao dịch tiền).".into(),
            icon_key: "square".into(),
            accent_color: "#FFFFFF".into(),
            endpoint_url: "https://mcp.squareup.com/mcp".into(),
            default_scopes: vec![],
            required_android_permissions: vec![],
            default_risk: ConnectorRisk::Money,
            sideload_only: false,
            bundle_group: None,
            featured: false,
        },
    ]
}

/// Generates agent-facing tool definitions for all currently enabled on-device Android & Microsoft Graph connectors.
pub fn connector_tool_definitions_for_enabled(
    enabled_connectors: &HashSet<String>,
) -> Vec<ToolDefinition> {
    let mut out = Vec::new();

    if enabled_connectors.contains("android.calendar") {
        out.push(ToolDefinition {
            name: "android.calendar.list_events".into(),
            description: "List upcoming or past events from the user's Android Calendar (includes synced Google and Outlook calendars).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "from_ms": { "type": "integer", "description": "Start timestamp in Unix milliseconds (defaults to start of today)" },
                    "to_ms": { "type": "integer", "description": "End timestamp in Unix milliseconds (defaults to +7 days)" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.calendar.create_event".into(),
            description: "Create a calendar event on the user's Android device.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "begin_ms": { "type": "integer", "description": "Event start time in Unix milliseconds" },
                    "end_ms": { "type": "integer", "description": "Event end time in Unix milliseconds" },
                    "location": { "type": "string" },
                    "description": { "type": "string" }
                },
                "required": ["title", "begin_ms", "end_ms"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.contacts") {
        out.push(ToolDefinition {
            name: "android.contacts.search".into(),
            description: "Search contacts on the user's Android phone by name, phone number, or email.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Name or partial phone/email query" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.alarm") {
        out.push(ToolDefinition {
            name: "android.alarm.set_alarm".into(),
            description: "Set an alarm on the user's Android Clock app.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "hour": { "type": "integer", "minimum": 0, "maximum": 23 },
                    "minutes": { "type": "integer", "minimum": 0, "maximum": 59 },
                    "message": { "type": "string" }
                },
                "required": ["hour", "minutes"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.alarm.set_timer".into(),
            description: "Start a countdown timer on the user's Android Clock app.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "seconds": { "type": "integer", "minimum": 1, "maximum": 86400 },
                    "message": { "type": "string" }
                },
                "required": ["seconds"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.location") {
        out.push(ToolDefinition {
            name: "android.location.get_current".into(),
            description: "Get the device's current GPS/network latitude, longitude, and accuracy."
                .into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.intent") {
        out.push(ToolDefinition {
            name: "android.intent.open_map".into(),
            description: "Open Google Maps or default map app to search or navigate to a location."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Place name, address, or lat,lng" }
                },
                "required": ["query"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.intent.share_text".into(),
            description:
                "Open Android share sheet with prefilled text for the user to send to any app."
                    .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.intent.compose_sms".into(),
            description: "Open the SMS app prefilled with recipient phone number and draft text (user taps Send).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "phone": { "type": "string" },
                    "body": { "type": "string" }
                },
                "required": ["phone", "body"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.notifications") {
        out.push(ToolDefinition {
            name: "android.notifications.list_recent".into(),
            description: "List recent non-OTP notifications received on the phone (OTP/2FA security codes are strictly filtered out).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "package_filter": { "type": "string", "description": "Optional app package name substring (e.g. zalo, messenger, telegram)" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.notifications.reply".into(),
            description: "Send a quick reply to an active messaging notification (Zalo, Messenger, Telegram, SMS) via Android RemoteInput.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "notification_key": { "type": "string" },
                    "reply_text": { "type": "string" }
                },
                "required": ["notification_key", "reply_text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.media") {
        out.push(ToolDefinition {
            name: "android.media.status".into(),
            description: "Get the currently playing track title, artist, album, and playback state from active Android media players.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.media.control".into(),
            description: "Control active Android media playback (play_pause, next, previous, stop).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["play_pause", "play", "pause", "next", "previous", "stop"] }
                },
                "required": ["action"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.ui") {
        out.push(ToolDefinition {
            name: "android.ui.snapshot".into(),
            description: "Capture a compact semantic accessibility tree (node IDs, text, clickable flags) of the active foreground app (blocked on banking/wallet/password apps).".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.ui.click".into(),
            description: "Click a UI node by its node_id from the latest android.ui.snapshot."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "node_id": { "type": "string" } },
                "required": ["node_id"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.ui.type".into(),
            description: "Set text into an editable UI node by node_id.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "node_id": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["node_id", "text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.ui.scroll".into(),
            description: "Scroll forward or backward on a scrollable container node.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "node_id": { "type": "string" },
                    "direction": { "type": "string", "enum": ["forward", "backward"] }
                },
                "required": ["node_id", "direction"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.ui.back".into(),
            description: "Perform global Android Back navigation.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    // ── Microsoft 365 Graph Native Rust Tools ───────────────────────────────────────────
    if enabled_connectors.contains("microsoft.outlook") {
        out.push(ToolDefinition {
            name: "microsoft.outlook.list_messages".into(),
            description: "List or search recent emails from the user's Microsoft Outlook mailbox."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "search": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 25 }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "microsoft.outlook.read_message".into(),
            description: "Read full details of a Microsoft Outlook email by message_id.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "message_id": { "type": "string" } },
                "required": ["message_id"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "microsoft.outlook.send_mail".into(),
            description: "Send an email from the user's Microsoft Outlook account (requires explicit user confirmation).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "to": { "type": "string", "description": "Recipient email address" },
                    "subject": { "type": "string" },
                    "body": { "type": "string" }
                },
                "required": ["to", "subject", "body"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "microsoft.outlook.list_events".into(),
            description: "List upcoming Microsoft Outlook Calendar events.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 30 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "microsoft.outlook.create_event".into(),
            description: "Create a calendar event in Microsoft Outlook Calendar.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "subject": { "type": "string" },
                    "start_iso": { "type": "string", "description": "ISO-8601 datetime e.g. 2026-12-15T09:00:00" },
                    "end_iso": { "type": "string", "description": "ISO-8601 datetime e.g. 2026-12-15T10:00:00" },
                    "time_zone": { "type": "string", "description": "IANA or Windows time zone, default Asia/Ho_Chi_Minh" },
                    "body": { "type": "string" }
                },
                "required": ["subject", "start_iso", "end_iso"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("microsoft.onedrive") {
        out.push(ToolDefinition {
            name: "microsoft.onedrive.search_files".into(),
            description: "Search files and folders in Microsoft OneDrive.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 30 }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "microsoft.onedrive.list_files".into(),
            description: "List root files and folders in Microsoft OneDrive.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 50 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("microsoft.todo") {
        out.push(ToolDefinition {
            name: "microsoft.todo.list_tasks".into(),
            description: "List tasks from the user's default Microsoft To Do list.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 50 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "microsoft.todo.create_task".into(),
            description: "Create a new task in Microsoft To Do.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "body": { "type": "string" }
                },
                "required": ["title"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("microsoft.onenote") {
        out.push(ToolDefinition {
            name: "microsoft.onenote.list_pages".into(),
            description: "List recent Microsoft OneNote pages.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 30 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("microsoft.teams") {
        out.push(ToolDefinition {
            name: "microsoft.teams.list_chats".into(),
            description: "List recent Microsoft Teams chats (work/school accounts).".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 30 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }

    // ── Expanded On-Device Android Native Tools ─────────────────────────────────────────
    if enabled_connectors.contains("android.maps") {
        out.push(ToolDefinition {
            name: "android.maps.search".into(),
            description:
                "Search for a place, restaurant, or address in Google Maps on the user's phone."
                    .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": ["query"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.maps.directions".into(),
            description: "Launch Google Maps turn-by-turn navigation to a destination.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "destination": { "type": "string" },
                    "mode": { "type": "string", "enum": ["driving", "walking", "bicycling", "two_wheeler"] }
                },
                "required": ["destination"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.youtube") {
        out.push(ToolDefinition {
            name: "android.youtube.search".into(),
            description: "Open the YouTube Android app and play or search for a video/song query.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "auto_play": { "type": "boolean", "description": "Automatically play the best matching result in YouTube (default true)." }
                },
                "required": ["query"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.youtube.open".into(),
            description: "Open a YouTube video URL or video_id in the YouTube Android app.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "url_or_id": { "type": "string" } },
                "required": ["url_or_id"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.device") || enabled_connectors.contains("android.youtube") {
        out.push(ToolDefinition {
            name: "android.app.open".into(),
            description: "Launch any installed Android app by name or package name (e.g., YouTube, Spotify, TikTok, Maps, Zalo, Settings, Chrome) with optional search query or URL.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "app_name": { "type": "string" },
                    "package_name": { "type": "string" },
                    "query": { "type": "string" },
                    "url": { "type": "string" }
                }
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.browser.open_external".into(),
            description: "Open an https:// URL in the phone's external default browser.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "url": { "type": "string" } },
                "required": ["url"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.phone") {
        out.push(ToolDefinition {
            name: "android.phone.dial".into(),
            description:
                "Open Android phone dialer prefilled with a phone number (user taps Call).".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "phone": { "type": "string" } },
                "required": ["phone"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.phone.sms".into(),
            description:
                "Open SMS composer prefilled with recipient and message draft (user taps Send)."
                    .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "phone": { "type": "string" },
                    "body": { "type": "string" }
                },
                "required": ["phone", "body"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.clipboard") {
        out.push(ToolDefinition {
            name: "android.clipboard.read".into(),
            description: "Read current plain-text Android clipboard (OTPs, bank cards & API tokens are automatically redacted).".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.clipboard.write".into(),
            description: "Copy text to the Android system clipboard.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "label": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.clipboard.share".into(),
            description: "Open the Android system Share sheet with prefilled text.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.device") {
        out.push(ToolDefinition {
            name: "android.device.status".into(),
            description: "Read live Android battery percentage, charging status, Wi-Fi/cellular network type, free storage, and audio volume.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.whatsapp") {
        out.push(ToolDefinition {
            name: "android.whatsapp.list_messages".into(),
            description:
                "List recent WhatsApp message notifications on this Android device (OTPs filtered)."
                    .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 30 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.whatsapp.open_chat".into(),
            description: "Open a WhatsApp chat prefilled with phone number and message text via wa.me deep link.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "phone": { "type": "string", "description": "Phone number with country code, e.g. 84901234567" },
                    "text": { "type": "string" }
                },
                "required": ["phone"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.whatsapp.reply".into(),
            description: "Quick-reply to an active WhatsApp notification by notification_key."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "notification_key": { "type": "string" },
                    "reply_text": { "type": "string" }
                },
                "required": ["notification_key", "reply_text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.messenger") {
        out.push(ToolDefinition {
            name: "android.messenger.list_messages".into(),
            description: "List recent Facebook Messenger notifications on this Android device."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 30 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.messenger.reply".into(),
            description: "Quick-reply to an active Messenger notification by notification_key."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "notification_key": { "type": "string" },
                    "reply_text": { "type": "string" }
                },
                "required": ["notification_key", "reply_text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.zalo") {
        out.push(ToolDefinition {
            name: "android.zalo.list_messages".into(),
            description:
                "List recent Zalo notifications on this Android device (OTPs strictly filtered)."
                    .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 30 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.zalo.reply".into(),
            description: "Quick-reply to an active Zalo notification by notification_key.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "notification_key": { "type": "string" },
                    "reply_text": { "type": "string" }
                },
                "required": ["notification_key", "reply_text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.zalo.open_chat".into(),
            description: "Open a Zalo chat by phone number or username using zalo.me deep link."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "phone_or_handle": { "type": "string" } },
                "required": ["phone_or_handle"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.tiktok") {
        out.push(ToolDefinition {
            name: "android.tiktok.open".into(),
            description:
                "Open TikTok search query or creator handle (@username) in the TikTok app.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "query_or_handle": { "type": "string" } },
                "required": ["query_or_handle"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    if enabled_connectors.contains("android.spotify") {
        out.push(ToolDefinition {
            name: "android.spotify.search".into(),
            description: "Search and open a song, artist, or playlist in the Spotify Android app."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": ["query"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "android.spotify.control".into(),
            description: "Control Spotify playback (play_pause, next, previous, stop).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["play_pause", "play", "pause", "next", "previous", "stop"] }
                },
                "required": ["action"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }

    // ── Google Workspace & Cloud Pure-Rust REST Tools ───────────────────────────────────
    if enabled_connectors.contains("google.gmail") {
        out.push(ToolDefinition {
            name: "google.gmail.list_messages".into(),
            description: "Search or list recent Gmail messages via Google Gmail REST API.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 25 }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.drive") {
        out.push(ToolDefinition {
            name: "google.drive.list_files".into(),
            description: "Search or list files in Google Drive via Google Drive REST API v3."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.calendar") {
        out.push(ToolDefinition {
            name: "google.calendar.list_events".into(),
            description: "List upcoming events from primary Google Calendar via Calendar REST API v3.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 50 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.tasks") {
        out.push(ToolDefinition {
            name: "google.tasks.list_tasks".into(),
            description: "List Google Tasks task lists via Google Tasks REST API v1.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.docs") {
        out.push(ToolDefinition {
            name: "google.docs.get_document".into(),
            description: "Read the text content and title of a Google Doc by document_id.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "document_id": { "type": "string" } },
                "required": ["document_id"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "google.docs.create_document".into(),
            description: "Create a new empty Google Document with a title.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "title": { "type": "string" } },
                "required": ["title"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.sheets") {
        out.push(ToolDefinition {
            name: "google.sheets.read_range".into(),
            description: "Read cell values from a Google Sheet range (e.g. Sheet1!A1:D20).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "spreadsheet_id": { "type": "string" },
                    "range": { "type": "string" }
                },
                "required": ["spreadsheet_id"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "google.sheets.append_row".into(),
            description: "Append a row of cell values to a Google Sheet.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "spreadsheet_id": { "type": "string" },
                    "range": { "type": "string" },
                    "values": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["spreadsheet_id", "values"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.slides") {
        out.push(ToolDefinition {
            name: "google.slides.get_presentation".into(),
            description: "Read metadata and slide count of a Google Slides presentation.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "presentation_id": { "type": "string" } },
                "required": ["presentation_id"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.youtube_api") {
        out.push(ToolDefinition {
            name: "google.youtube.search".into(),
            description: "Search YouTube videos via official YouTube Data API v3.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 20 }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.analytics") {
        out.push(ToolDefinition {
            name: "google.analytics.run_report".into(),
            description:
                "Run a GA4 activeUsers and screenPageViews report for a numeric GA4 property_id."
                    .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "property_id": { "type": "string" },
                    "days": { "type": "integer", "minimum": 1, "maximum": 90 }
                },
                "required": ["property_id"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("google.search_console") {
        out.push(ToolDefinition {
            name: "google.search_console.list_sites".into(),
            description: "List verified websites in Google Search Console.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "google.search_console.query".into(),
            description:
                "Query top 20 Google search queries for a verified site_url over the last 28 days."
                    .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "site_url": { "type": "string" } },
                "required": ["site_url"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }

    // ── Social & Messaging Pure-Rust REST API Tools ─────────────────────────────────────
    if enabled_connectors.contains("social.telegram") {
        out.push(ToolDefinition {
            name: "social.telegram.get_me".into(),
            description: "Verify connected Telegram Bot identity via Bot API getMe.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "social.telegram.get_updates".into(),
            description: "Read recent incoming Telegram messages/updates for your Bot.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 50 } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "social.telegram.send_message".into(),
            description:
                "Send a Telegram message to a chat_id via Bot API (requires explicit confirmation)."
                    .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "chat_id": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["chat_id", "text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("social.discord") {
        out.push(ToolDefinition {
            name: "social.discord.list_guilds".into(),
            description: "List Discord servers accessible to the connected Discord token.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "social.discord.read_messages".into(),
            description: "Read recent messages from a Discord channel_id.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "channel_id": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                },
                "required": ["channel_id"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "social.discord.send_message".into(),
            description: "Post a message to a Discord channel_id (requires explicit confirmation)."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "channel_id": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["channel_id", "content"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("social.x") {
        out.push(ToolDefinition {
            name: "social.x.search_recent".into(),
            description: "Search recent posts on X (Twitter) API v2.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 10, "maximum": 50 }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "social.x.post_tweet".into(),
            description: "Publish a post on X (Twitter) API v2 (requires explicit confirmation)."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("social.facebook") {
        out.push(ToolDefinition {
            name: "social.facebook.list_posts".into(),
            description: "List recent posts from a Facebook Page via Meta Graph API v21.0.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "page_id": { "type": "string" } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
        out.push(ToolDefinition {
            name: "social.facebook.publish_post".into(),
            description: "Publish a text post to a Facebook Page (requires explicit confirmation)."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "page_id": { "type": "string" },
                    "message": { "type": "string" }
                },
                "required": ["message"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("social.instagram") {
        out.push(ToolDefinition {
            name: "social.instagram.list_media".into(),
            description: "List recent Instagram Business/Creator media posts via Instagram Graph API.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "ig_user_id": { "type": "string" } }
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("social.threads") {
        out.push(ToolDefinition {
            name: "social.threads.list_posts".into(),
            description: "List recent posts on Meta Threads via Threads Graph API.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("social.reddit") {
        out.push(ToolDefinition {
            name: "social.reddit.search".into(),
            description: "Search Reddit posts across all of Reddit or a specific subreddit (works without login).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "subreddit": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 25 }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }
    if enabled_connectors.contains("social.linkedin") {
        out.push(ToolDefinition {
            name: "social.linkedin.get_profile".into(),
            description: "Read the connected LinkedIn user profile identity.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        });
    }

    out
}

/// Pure-Rust Microsoft Graph API v1.0 executor using the user's OAuth 2.0 Bearer token.
pub async fn execute_microsoft_graph_tool(
    tool_name: &str,
    args: &Value,
    access_token: &str,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(25))
        .use_rustls_tls()
        .build()
        .map_err(|e| format!("Microsoft Graph HTTP client init failed: {e}"))?;

    let base = "https://graph.microsoft.com/v1.0";
    match tool_name {
        "microsoft.outlook.list_messages" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(10)
                .clamp(1, 25);
            let mut req = client
                .get(format!("{base}/me/messages"))
                .bearer_auth(access_token)
                .query(&[
                    ("$top", limit.to_string()),
                    (
                        "$select",
                        "id,subject,from,receivedDateTime,bodyPreview,isRead".to_string(),
                    ),
                ]);
            if let Some(q) = args
                .get("search")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                req = req.query(&[("$search", format!("\"{q}\""))]);
            }
            send_graph_json(req).await
        }
        "microsoft.outlook.read_message" => {
            let id = args
                .get("message_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("message_id is required".into());
            }
            let req = client
                .get(format!("{base}/me/messages/{id}"))
                .bearer_auth(access_token)
                .query(&[(
                    "$select",
                    "id,subject,from,toRecipients,receivedDateTime,body",
                )]);
            send_graph_json(req).await
        }
        "microsoft.outlook.send_mail" => {
            let to = args.get("to").and_then(Value::as_str).unwrap_or("").trim();
            let subject = args.get("subject").and_then(Value::as_str).unwrap_or("");
            let body = args.get("body").and_then(Value::as_str).unwrap_or("");
            if to.is_empty() {
                return Err("recipient 'to' is required".into());
            }
            let payload = json!({
                "message": {
                    "subject": subject,
                    "body": { "contentType": "Text", "content": body },
                    "toRecipients": [{ "emailAddress": { "address": to } }]
                },
                "saveToSentItems": true
            });
            let resp = client
                .post(format!("{base}/me/sendMail"))
                .bearer_auth(access_token)
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("Microsoft Graph sendMail error: {e}"))?;
            if resp.status().is_success() {
                Ok(json!({ "ok": true, "sent_to": to, "subject": subject }).to_string())
            } else {
                let status = resp.status();
                let txt = resp.text().await.unwrap_or_default();
                Err(format!("Microsoft Graph sendMail HTTP {status}: {txt}"))
            }
        }
        "microsoft.outlook.list_events" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(15)
                .clamp(1, 30);
            let req = client
                .get(format!("{base}/me/events"))
                .bearer_auth(access_token)
                .query(&[
                    ("$top", limit.to_string()),
                    (
                        "$select",
                        "id,subject,start,end,location,organizer".to_string(),
                    ),
                ]);
            send_graph_json(req).await
        }
        "microsoft.outlook.create_event" => {
            let subject = args
                .get("subject")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let start_iso = args
                .get("start_iso")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let end_iso = args
                .get("end_iso")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let tz = args
                .get("time_zone")
                .and_then(Value::as_str)
                .unwrap_or("Asia/Ho_Chi_Minh");
            let body = args.get("body").and_then(Value::as_str).unwrap_or("");
            let payload = json!({
                "subject": subject,
                "body": { "contentType": "Text", "content": body },
                "start": { "dateTime": start_iso, "timeZone": tz },
                "end": { "dateTime": end_iso, "timeZone": tz }
            });
            let req = client
                .post(format!("{base}/me/events"))
                .bearer_auth(access_token)
                .json(&payload);
            send_graph_json(req).await
        }
        "microsoft.onedrive.search_files" => {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(15)
                .clamp(1, 30);
            let escaped = query.replace('\'', "''");
            let req = client
                .get(format!("{base}/me/drive/root/search(q='{escaped}')"))
                .bearer_auth(access_token)
                .query(&[
                    ("$top", limit.to_string()),
                    (
                        "$select",
                        "id,name,size,lastModifiedDateTime,webUrl".to_string(),
                    ),
                ]);
            send_graph_json(req).await
        }
        "microsoft.onedrive.list_files" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 50);
            let req = client
                .get(format!("{base}/me/drive/root/children"))
                .bearer_auth(access_token)
                .query(&[
                    ("$top", limit.to_string()),
                    (
                        "$select",
                        "id,name,size,lastModifiedDateTime,webUrl,folder,file".to_string(),
                    ),
                ]);
            send_graph_json(req).await
        }
        "microsoft.todo.list_tasks" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(25)
                .clamp(1, 50);
            let lists_resp = client
                .get(format!("{base}/me/todo/lists"))
                .bearer_auth(access_token)
                .send()
                .await
                .map_err(|e| format!("Microsoft To Do lists error: {e}"))?;
            let lists_json: Value = lists_resp
                .json()
                .await
                .map_err(|e| format!("parse To Do lists: {e}"))?;
            let list_id = lists_json
                .get("value")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|l| l.get("id"))
                .and_then(Value::as_str)
                .ok_or_else(|| "No Microsoft To Do list found".to_string())?;
            let req = client
                .get(format!("{base}/me/todo/lists/{list_id}/tasks"))
                .bearer_auth(access_token)
                .query(&[("$top", limit.to_string())]);
            send_graph_json(req).await
        }
        "microsoft.todo.create_task" => {
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let body = args.get("body").and_then(Value::as_str).unwrap_or("");
            let lists_resp = client
                .get(format!("{base}/me/todo/lists"))
                .bearer_auth(access_token)
                .send()
                .await
                .map_err(|e| format!("Microsoft To Do lists error: {e}"))?;
            let lists_json: Value = lists_resp
                .json()
                .await
                .map_err(|e| format!("parse To Do lists: {e}"))?;
            let list_id = lists_json
                .get("value")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|l| l.get("id"))
                .and_then(Value::as_str)
                .ok_or_else(|| "No Microsoft To Do list found".to_string())?;
            let payload = json!({
                "title": title,
                "body": { "contentType": "text", "content": body }
            });
            let req = client
                .post(format!("{base}/me/todo/lists/{list_id}/tasks"))
                .bearer_auth(access_token)
                .json(&payload);
            send_graph_json(req).await
        }
        "microsoft.onenote.list_pages" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(15)
                .clamp(1, 30);
            let req = client
                .get(format!("{base}/me/onenote/pages"))
                .bearer_auth(access_token)
                .query(&[
                    ("$top", limit.to_string()),
                    ("$select", "id,title,lastModifiedDateTime,links".to_string()),
                ]);
            send_graph_json(req).await
        }
        "microsoft.teams.list_chats" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(15)
                .clamp(1, 30);
            let req = client
                .get(format!("{base}/me/chats"))
                .bearer_auth(access_token)
                .query(&[("$top", limit.to_string())]);
            send_graph_json(req).await
        }
        other => Err(format!("Unsupported Microsoft Graph tool: {other}")),
    }
}

async fn send_graph_json(req: reqwest::RequestBuilder) -> Result<String, String> {
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Microsoft Graph network error: {e}"))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Microsoft Graph body read error: {e}"))?;
    if !status.is_success() {
        return Err(format!("Microsoft Graph HTTP {status}: {text}"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_covers_on_device_social_google_microsoft_and_remote_mcp() {
        let cat = builtin_connector_catalog();
        assert!(
            cat.len() >= 80,
            "expected >= 80 curated apps, got {}",
            cat.len()
        );
        let unique_ids: HashSet<&str> = cat.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(unique_ids.len(), cat.len(), "duplicate connector IDs found");
        assert!(cat.iter().any(|c| c.id == "android.calendar"));
        assert!(cat.iter().any(|c| c.id == "android.maps"));
        assert!(cat.iter().any(|c| c.id == "android.device"));
        assert!(cat.iter().any(|c| c.id == "android.notifications"));
        assert!(cat.iter().any(|c| c.id == "android.ui" && c.sideload_only));
        assert!(cat.iter().any(|c| c.id == "social.telegram"));
        assert!(cat.iter().any(|c| c.id == "android.whatsapp"));
        assert!(cat.iter().any(|c| c.id == "android.zalo"));
        assert!(cat.iter().any(|c| c.id == "social.x"));
        assert!(cat
            .iter()
            .any(|c| c.id == "social.reddit" && c.auth_mode == ConnectorAuthMode::None));
        assert!(cat.iter().any(|c| c.id == "google.gmail"));
        assert!(cat.iter().any(|c| c.id == "google.docs"));
        assert!(cat.iter().any(|c| c.id == "google.sheets"));
        assert!(cat.iter().any(|c| c.id == "google.analytics"));
        assert!(cat.iter().any(|c| c.id == "microsoft.outlook"));
        assert!(cat.iter().any(|c| c.id == "mcp.notion"));
        assert!(cat
            .iter()
            .any(|c| c.id == "mcp.context7" && c.auth_mode == ConnectorAuthMode::None));
        assert!(cat
            .iter()
            .any(|c| c.id == "mcp.deepwiki" && c.auth_mode == ConnectorAuthMode::None));
        assert!(cat
            .iter()
            .any(|c| c.id == "mcp.huggingface" && c.auth_mode == ConnectorAuthMode::None));
        assert!(cat
            .iter()
            .any(|c| c.id == "mcp.exa" && c.auth_mode == ConnectorAuthMode::None));
        assert!(cat.iter().any(|c| c.id == "mcp.firecrawl"));
        assert!(cat
            .iter()
            .any(|c| c.id == "mcp.stripe" && c.default_risk == ConnectorRisk::Money));
        assert!(cat
            .iter()
            .any(|c| c.id == "mcp.paypal" && c.default_risk == ConnectorRisk::Money));
    }

    #[test]
    fn mcp_tools_are_never_classified_read_only() {
        // MCP tool names are chosen by the remote server, so a neutral name must not
        // auto-run: floor is Write (ask in build, auto in full, deny in plan).
        assert_eq!(
            classify_connector_tool_risk("mcp__math__calc_sum"),
            ConnectorRisk::Write
        );
        assert_eq!(
            classify_connector_tool_risk("mcp__github__list_issues"),
            ConnectorRisk::Write
        );
        assert_eq!(
            classify_connector_tool_risk("mcp__slack__send_message"),
            ConnectorRisk::External
        );
        let risk = classify_connector_tool_risk("mcp__math__calc_sum");
        assert!(matches!(
            evaluate_connector_policy(risk, false, "build", false),
            ConnectorPolicyDecision::RequireApproval { .. }
        ));
        assert!(matches!(
            evaluate_connector_policy(risk, false, "build", true),
            ConnectorPolicyDecision::AutoAllow
        ));
        assert!(matches!(
            evaluate_connector_policy(risk, false, "full", false),
            ConnectorPolicyDecision::AutoAllow
        ));
        assert!(matches!(
            evaluate_connector_policy(risk, false, "plan", false),
            ConnectorPolicyDecision::Deny { .. }
        ));
    }

    #[test]
    fn taint_rule_forces_approval_for_external_and_money_even_in_full_access() {
        let ext = evaluate_connector_policy(ConnectorRisk::External, true, "full_access", true);
        assert!(matches!(
            ext,
            ConnectorPolicyDecision::RequireApproval {
                risk: ConnectorRisk::External,
                forced_by_taint: true,
                ..
            }
        ));
        let money = evaluate_connector_policy(ConnectorRisk::Money, true, "full_access", true);
        assert!(matches!(
            money,
            ConnectorPolicyDecision::RequireApproval {
                risk: ConnectorRisk::Money,
                require_biometric: true,
                forced_by_taint: true,
                ..
            }
        ));
        let read = evaluate_connector_policy(ConnectorRisk::Read, true, "plan", false);
        assert_eq!(read, ConnectorPolicyDecision::AutoAllow);
    }

    #[test]
    fn hard_otp_blocker_catches_vietnamese_and_english_codes_without_false_positives() {
        assert!(contains_otp_or_verification_code(
            "Ma xac thuc OTP cua ban la 482910. Khong chia se."
        ));
        assert!(contains_otp_or_verification_code(
            "Your Google verification code is 739201"
        ));
        assert!(contains_otp_or_verification_code(
            "VCB SmartOTP giao dịch thành công"
        ));
        assert!(!contains_otp_or_verification_code(
            "Hop team luc 14:30 tai phong 204 nhe"
        ));
        assert!(!contains_otp_or_verification_code(
            "Don hang #884120 dang giao toi ban"
        ));
    }

    #[test]
    fn redact_audit_args_masks_message_body_and_tokens() {
        let redacted = redact_audit_args(&json!({
            "to": "alice@example.com",
            "subject": "Hi",
            "body": "Secret email content 12345",
            "access_token": "ya29.supersecret"
        }));
        assert!(!redacted.contains("Secret email content"));
        assert!(!redacted.contains("ya29.supersecret"));
        assert!(redacted.contains("alice@example.com"));
        assert_eq!(sha256_args_hex("test").len(), 64);
    }
}
