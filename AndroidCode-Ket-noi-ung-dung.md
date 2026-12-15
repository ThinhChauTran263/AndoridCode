# AndroidCode — Kế hoạch triển khai kết nối ứng dụng và tự động hóa

> Cách để agent trong AndroidCode điều khiển app trên điện thoại và dịch vụ cloud: một registry tool trong lõi Rust, kết nối trên máy bằng Kotlin, Google qua Workspace MCP, app cloud qua MCP, và lộ trình theo giai đoạn. Cập nhật 14/12/2026.

Bản Page tương ứng: [AndroidCode — Kế hoạch triển khai kết nối ứng dụng và tự động hóa](https://cursor.com/canvas/store-8cb46433-5d02-42da-8b1c-335118fc0a3d/e3979ccd-e14a-4fbe-8016-c46af1cca2fe)

Kiến trúc nền tảng: [AndroidCode — Nghiên cứu kiến trúc kỹ thuật](https://cursor.com/canvas/store-8cb46433-5d02-42da-8b1c-335118fc0a3d/2d0b3344-2cba-4b48-8719-c23b97eb81c2)

## Kết luận nhanh

> **Khuyến nghị:** Mọi kết nối là một tool trong cùng một registry của lõi Rust, đi qua cùng một cổng chính sách: quyền, xác nhận, nhật ký. Thứ tự làm: kết nối trên máy, rồi Google qua Workspace MCP, rồi MCP của các hãng, cuối cùng là tự động hóa giao diện bằng Accessibility.

- Thay đổi lớn so với bản trước: ngày 24/11/2026 Google cho Workspace MCP servers (Gmail, Drive, Calendar, Tasks, Docs, Sheets...) ra mắt chính thức, và từ 01/02/2027 bắt đầu thực thi việc agent AI phải dùng MCP hoặc CLI thay vì gọi REST trực tiếp. Vì vậy Gmail, Drive, Tasks nên đi qua MCP của Google, không đi đường REST với AuthorizationClient như mình gợi ý trước đó.
- Calendar, Contacts, Báo thức, Vị trí đọc thẳng trên máy bằng content provider và intent: không cần OAuth, không cần verification, không bị chính sách Workspace chi phối.
- AppFunctions chưa dùng được cho AndroidCode: quyền `EXECUTE_APP_FUNCTIONS` chỉ được cấp cho trợ lý hệ thống, nên app sideload không gọi được hàm của app khác.
- `rmcp` có sẵn feature `auth` (OAuth 2.1, PKCE, khám phá RFC 9728, đăng ký client động, Client ID Metadata Documents, tự làm mới token) và trait `CredentialStore`, nên cắm được vào Keystore.
- Smithery Connect (proxy và quản lý OAuth) ngừng hoạt động từ 31/10/2026 theo một bài tổng hợp trích thông báo của Smithery. Đừng xây phụ thuộc vào nó.
- Accessibility để cuối và mặc định tắt: app sideload bị chặn bởi “restricted settings” và người dùng phải bật tay. Nếu sau này lên Google Play thì chính sách Play cấm dùng nó cho tự động hóa tự chủ.

## 1. Thiết kế thống nhất

### Một registry, bốn nguồn tool

Agent chỉ biết một khái niệm: tool có tên, mô tả, JSON schema và mức rủi ro. Khác nhau chỉ ở nơi chạy. Mình đề xuất đặt tên theo `nguồn.dịch_vụ.hành_động`.

| Nguồn | Chạy ở đâu | Cách Rust gọi | Ví dụ tên tool |
| --- | --- | --- | --- |
| Trên máy (Android API) | Kotlin trong APK | UniFFI foreign trait `AndroidBridge` | `android.calendar.list_events` |
| Google Workspace MCP | Máy chủ của Google | `rmcp` Streamable HTTP + OAuth | `google.calendar.create_event` |
| MCP của hãng | Máy chủ của hãng | `rmcp` Streamable HTTP + OAuth | `mcp.notion.*`, `mcp.github.*` |
| Tự động hóa giao diện | Kotlin AccessibilityService | `AndroidBridge` | `android.ui.click` |

Về “MCP-style tool registry trong tiến trình”: `rmcp` có transport `transport-worker` dành cho nhúng hoặc kiểm thử không cần I/O thật, nên có thể bọc cả tool trên máy thành một server MCP nội bộ để agent loop thấy mọi thứ đồng nhất. Ý kiến của mình: giai đoạn đầu dùng struct `ToolSpec` riêng có hình dạng giống MCP (name, description, inputSchema, annotations) là đủ và ít phụ thuộc hơn; chỉ bọc bằng `transport-worker` nếu sau này muốn mở registry cho tiến trình khác.

```rust
// Phác thảo, chưa biên dịch.
#[derive(Clone, serde::Serialize)]
pub struct ToolSpec {
    pub name: String,                // "android.calendar.list_events"
    pub description: String,
    pub input_schema: serde_json::Value,
    pub risk: Risk,                  // Read | Write | External | Money
    pub android_permissions: Vec<String>,
}

#[async_trait::async_trait]
pub trait Connector: Send + Sync {
    fn id(&self) -> &str;
    fn tools(&self) -> Vec<ToolSpec>;
    async fn call(&self, tool: &str, args: serde_json::Value, ctx: &CallCtx)
        -> Result<serde_json::Value, ToolError>;
}

// Kotlin implement trait này. Mọi tham số truyền theo giá trị, mọi hàm trả Result.
#[uniffi::export(foreign)]
pub trait AndroidBridge: Send + Sync {
    fn invoke(&self, tool: String, args_json: String) -> Result<String, BridgeError>;
    fn permission_granted(&self, permission: String) -> bool;
    fn confirm(&self, request_json: String) -> Result<bool, BridgeError>;
}

#[derive(Debug, uniffi::Error)]
pub enum BridgeError {
    NeedsPermission { permission: String },
    UnknownTool { name: String },
    Failed { message: String },
}
```

Theo tài liệu UniFFI, trait do ngôn ngữ ngoài cài đặt cho phép Rust dùng các khả năng như API thiết bị mà Rust không có sẵn; tham số phải truyền theo giá trị, mọi hàm nên trả `Result` với kiểu lỗi tương thích, và cần tránh vòng tham chiếu giữa đối tượng Kotlin và Rust. Chưa xác minh: hàm `async` của foreign trait. Ý kiến: gọi `AndroidBridge` từ `spawn_blocking` để không chặn runtime async.

### Mô hình quyền ba lớp

| Lớp | Ai quyết định | Ví dụ |
| --- | --- | --- |
| 1. Quyền của Android | Hệ điều hành và người dùng | `READ_CALENDAR`, quyền truy cập thông báo, dịch vụ trợ năng |
| 2. Bật connector | Người dùng, ở màn “Kết nối” có nút Cho phép như màn của Grok Bot | Bật Calendar nhưng tắt Contacts; bật theo từng workspace |
| 3. Chính sách từng tool | Mặc định theo mức rủi ro, người dùng chỉnh được | Read tự chạy; Write hỏi lần đầu; External và Money luôn hỏi |

Trải nghiệm xin quyền runtime theo hướng dẫn của Android: xin đúng lúc người dùng bắt đầu dùng tính năng, không chặn người dùng, và hạ cấp nhẹ nhàng nếu bị từ chối. Cách làm: tool ném `NeedsPermission`, lõi Rust trả về agent một kết quả có cấu trúc, UI hiện lời giải thích ngắn rồi mới gọi hộp thoại hệ thống, xong agent thử lại. Nếu người dùng chọn không hỏi lại, nút dẫn thẳng tới Cài đặt của app.

### Xác nhận hành động rủi ro

| Mức | Ý nghĩa | Hành vi mặc định | Ví dụ |
| --- | --- | --- | --- |
| Read | Chỉ đọc | Tự chạy khi connector đã bật | Liệt kê sự kiện, tìm thư |
| Write | Ghi, hoàn tác được | Hỏi lần đầu, cho nhớ trong phiên | Tạo sự kiện, đặt báo thức, tạo draft |
| External | Có tác động ra ngoài hoặc xóa | Luôn hỏi, hiện bản xem trước | Gửi email, gửi tin, xóa file, đăng bài |
| Money | Tiền hoặc quyền quản trị | Luôn hỏi, kèm sinh trắc học | Thanh toán, hoàn tiền, đổi quyền |

Đặc tả MCP viết rằng nên luôn có con người trong vòng lặp để từ chối lệnh gọi tool, cùng giao diện báo rõ tool nào đang chạy và hộp xác nhận. Stripe cũng khuyên bật chế độ phê duyệt tool để xem lại từng lệnh trước khi chạy. Máy chủ MCP của Google còn có sẵn cơ chế này: endpoint `/mcp/v1` đòi xác nhận qua form elicitation với các thao tác nhạy cảm, còn `/mcp/v1self` là bản bỏ các tool phải xác nhận dành cho client không hỗ trợ elicitation. `rmcp` có mục Elicitation trong README, nên bottom sheet xác nhận của AndroidCode nên dùng chung cho cả tool trên máy lẫn elicitation từ máy chủ.

- Bottom sheet hiển thị: connector, tên tool, người nhận hoặc đối tượng bị tác động, nội dung bản nháp, tham số đã che dữ liệu nhạy cảm. Ba nút: Cho phép một lần, Luôn cho phép trong phiên (chỉ với Write), Từ chối.
- Quy tắc “nhiễm bẩn” (ý kiến của mình): nội dung email, thông báo, trang web là dữ liệu không tin cậy và có thể chứa chỉ dẫn độc hại. Sau khi agent đọc dữ liệu loại này, mọi tool External hoặc Money trong cùng lượt bắt buộc hỏi, kể cả khi người dùng đã chọn “luôn cho phép”.
- Không bao giờ để agent tự đọc OTP hay mã xác thực từ SMS và thông báo (ý kiến của mình): chặn bằng bộ lọc trong connector.

### Nhật ký kiểm toán

Ghi vào SQLite do lõi Rust quản lý, mỗi lệnh gọi tool một dòng, hiển thị ở màn “Hoạt động” cho người dùng xem và xuất ra. Mặc định không lưu nội dung dữ liệu, chỉ lưu băm và bản đã che, vì chính sách của Google cho Workspace hạn chế lưu dữ liệu lấy từ API trong thời gian dài (xem mục 3).

```sql
CREATE TABLE audit_log (
  id          INTEGER PRIMARY KEY,
  ts_ms       INTEGER NOT NULL,
  session_id  TEXT NOT NULL,
  connector   TEXT NOT NULL,   -- android.calendar | google.gmail | mcp.notion ...
  tool        TEXT NOT NULL,
  risk        TEXT NOT NULL,   -- read | write | external | money
  args_redacted TEXT,          -- JSON đã che; không chứa nội dung thư
  args_sha256 TEXT NOT NULL,
  decision    TEXT NOT NULL,   -- auto | user_allowed | user_denied | policy_denied
  result      TEXT NOT NULL,   -- ok | error | needs_permission
  duration_ms INTEGER
);
```

**Nguồn mục 1**

- [UniFFI: Foreign traits](https://mozilla.github.io/uniffi-rs/latest/foreign_traits.html) (mozilla.github.io)
- [MCP spec: Tools (human in the loop)](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) (modelcontextprotocol.io)
- [Android: Request runtime permissions](https://developer.android.com/training/permissions/requesting) (developer.android.com)
- [Stripe MCP server](https://docs.stripe.com/mcp) (docs.stripe.com)
- [rmcp (Rust MCP SDK): README](https://github.com/modelcontextprotocol/rust-sdk) (github.com)
- [Google Workspace MCP: danh sách tool và endpoint](https://developers.google.com/workspace/guides/mcp-server-tools) (developers.google.com)

## 2. Connector trên máy

Tất cả đều là code Kotlin trong APK, phơi ra cho Rust qua `AndroidBridge`. Cột giai đoạn trỏ tới mục 5.

| Connector | API | Quyền hoặc cài đặt | Rủi ro | Giai đoạn |
| --- | --- | --- | --- | --- |
| Lịch | `CalendarContract` (đọc, ghi) hoặc intent `ACTION_INSERT` | `READ_CALENDAR`, `WRITE_CALENDAR`; intent không cần quyền ghi | Write | 1 |
| Danh bạ | `ContactsContract` | `READ_CONTACTS` (ghi cần `WRITE_CONTACTS`) | Read | 1 |
| Báo thức, hẹn giờ | Intent `AlarmClock.ACTION_SET_ALARM`, `ACTION_SET_TIMER` | `com.android.alarm.permission.SET_ALARM` | Write | 1 |
| Vị trí | Fused Location: `getCurrentLocation()` | Quyền vị trí; cần Google Play services | Read | 1 |
| Chia sẻ, deep link | Intent `ACTION_SEND`, `ACTION_SENDTO`, `ACTION_VIEW`, `geo:` | Không cần quyền; người dùng bấm bước cuối | External | 1 |
| Thông báo | `NotificationListenerService` | Người dùng bật Notification access; app sideload dính restricted settings | Read | 2 |
| Trình phát nhạc | `MediaSessionManager.getActiveSessions()` | Cần listener thông báo đã bật | Write | 2 |
| SMS, nhật ký cuộc gọi | `READ_SMS`, `SEND_SMS`, `READ_CALL_LOG` | Quyền runtime nhạy cảm | External | 2, mặc định tắt |
| Điều khiển UI app khác | `AccessibilityService` | Bật trong Cài đặt trợ năng, restricted settings | Money | 5 |
| Quyền cấp shell | Shizuku | Bật qua Wireless debugging, làm lại sau mỗi lần khởi động lại | Money | 5, tùy chọn |

### Ghi chú từng connector

- Lịch: tài liệu Calendar Provider nói đọc cần `READ_CALENDAR`, ghi cần `WRITE_CALENDAR`. Lịch Google đã đồng bộ về máy nên đọc trực tiếp được, không cần OAuth. Muốn người dùng tự duyệt thì dùng intent `ACTION_INSERT` mở sẵn form trong app Lịch.
- Báo thức: `EXTRA_SKIP_UI = true` yêu cầu app đáp ứng bỏ qua màn xác nhận. Ý kiến: để mặc định `false` để người dùng thấy báo thức sắp được đặt.
- Vị trí: tài liệu Android khuyên `getCurrentLocation()` để lấy vị trí mới thay vì `getLastLocation()`. Fused Location nằm trong Google Play services; máy không có GMS cần phương án dự phòng bằng `LocationManager` (ý kiến, chưa thử).
- Thông báo: service phải khai báo quyền `BIND_NOTIFICATION_LISTENER_SERVICE`; hệ thống bỏ qua listener trên máy RAM thấp chạy Android Q trở xuống (theo tài liệu). Ý kiến: dùng làm nguồn sự kiện cho automation (“khi có thông báo từ X thì chạy việc Y”), lưu trong bộ nhớ dạng vòng đệm, mặc định tắt.
- SMS và cuộc gọi: Google Play chỉ cho các app là trình SMS, điện thoại hoặc trợ lý mặc định dùng nhóm quyền này. AndroidCode sideload không bị Play chặn nhưng nên coi là cực nhạy cảm. Ý kiến: bản đầu không đọc SMS; gửi SMS bằng intent `ACTION_SENDTO` để người dùng tự bấm gửi.
- Intent và deep link: tài liệu “Common intents” có sẵn mẫu cho báo thức, lịch, bản đồ, gửi thư, gọi số. Ý kiến: chạy intent khi app đang hiển thị, vì Android 10 trở lên hạn chế khởi chạy Activity từ nền (chưa kiểm lại trong tài liệu ở lần nghiên cứu này).

### Ba đoạn Kotlin tiêu biểu

1) Đọc lịch trên máy, ném `NeedsPermission` để UI xin quyền đúng lúc. Tên lớp lỗi do UniFFI sinh có thể khác một chút (thường đổi hậu tố Error thành Exception), cần chạy thử.

```kotlin
class CalendarConnector(private val ctx: Context) {
    fun listEvents(fromMs: Long, toMs: Long, limit: Int = 50): String {
        if (ctx.checkSelfPermission(Manifest.permission.READ_CALENDAR)
            != PackageManager.PERMISSION_GRANTED
        ) throw BridgeException.NeedsPermission(Manifest.permission.READ_CALENDAR)

        val projection = arrayOf(
            CalendarContract.Instances.EVENT_ID,
            CalendarContract.Instances.TITLE,
            CalendarContract.Instances.BEGIN,
            CalendarContract.Instances.END,
            CalendarContract.Instances.EVENT_LOCATION,
        )
        val out = JSONArray()
        CalendarContract.Instances.query(ctx.contentResolver, projection, fromMs, toMs)
            ?.use { c ->
                while (c.moveToNext() && out.length() < limit) {
                    out.put(JSONObject()
                        .put("id", c.getLong(0))
                        .put("title", c.getString(1) ?: "")
                        .put("begin", c.getLong(2))
                        .put("end", c.getLong(3))
                        .put("location", c.getString(4) ?: ""))
                }
            }
        return out.toString()
    }
}
```

2) Đặt báo thức bằng intent, lấy từ mẫu trong tài liệu Common intents. Cần khai báo `com.android.alarm.permission.SET_ALARM` trong manifest.

```kotlin
fun setAlarm(ctx: Context, message: String, hour: Int, minutes: Int): Boolean {
    val intent = Intent(AlarmClock.ACTION_SET_ALARM).apply {
        putExtra(AlarmClock.EXTRA_MESSAGE, message)
        putExtra(AlarmClock.EXTRA_HOUR, hour)
        putExtra(AlarmClock.EXTRA_MINUTES, minutes)
        putExtra(AlarmClock.EXTRA_SKIP_UI, false)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    if (intent.resolveActivity(ctx.packageManager) == null) return false
    ctx.startActivity(intent)
    return true
}
```

3) Nghe thông báo và đẩy sự kiện sang lõi Rust. Phần manifest bên dưới theo mẫu của tài liệu NotificationListenerService.

```kotlin
class AgentNotificationListener : NotificationListenerService() {
    override fun onNotificationPosted(sbn: StatusBarNotification) {
        val e = sbn.notification.extras
        AgentRuntime.core?.onDeviceEvent(
            NotifEvent(
                pkg = sbn.packageName,
                title = e.getCharSequence(Notification.EXTRA_TITLE)?.toString(),
                text = e.getCharSequence(Notification.EXTRA_TEXT)?.toString(),
                postedAtMs = sbn.postTime,
            )
        )
    }
}

// AndroidManifest.xml
// <service android:name=".AgentNotificationListener" android:exported="false"
//     android:permission="android.permission.BIND_NOTIFICATION_LISTENER_SERVICE">
//   <intent-filter>
//     <action android:name="android.service.notification.NotificationListenerService" />
//   </intent-filter>
// </service>
```

### AppFunctions: trạng thái và giới hạn

| Điểm | Tình hình (đã đối chiếu tài liệu) |
| --- | --- |
| Là gì | API nền tảng từ Android 16 cùng thư viện Jetpack `androidx.appfunctions`: app khai báo hàm để agent gọi, Google ví như MCP chạy cục bộ |
| Trạng thái thư viện | Trang release ghi bản ổn định 1.0.0 và 1.1.0-alpha01 (02/12/2026), nhưng trang tổng quan vẫn ghi “experimental preview”. Hai trang chưa khớp nhau, cần kiểm lại |
| Ai gọi được | Gọi hàm của app khác cần quyền `EXECUTE_APP_FUNCTIONS`, Android chỉ cấp cho trợ lý hệ thống. App thường chỉ gọi được hàm trong chính package của mình |
| App nào hỗ trợ | Google nói Gemini đã dùng AppFunctions cho Calendar, Notes, Tasks trong app Google và app mặc định của hãng máy; Samsung Gallery trên Galaxy S26 là ví dụ. Chưa tìm được danh sách công khai các app bên thứ ba |
| Gemini dùng app của bạn | Phải đăng ký Connected Apps Platform (bản xem trước dành cho nhà phát triển) và liên kết với app Play. Chưa rõ app sideload có đủ điều kiện không |

Kết luận cho AndroidCode: không đưa vào đường chính. Theo dõi hai việc: Android 17 có mở rộng cho bên thứ ba không (Google nói sẽ mở rộng khả năng UI automation và AppFunctions), và có cách nào để AndroidCode tự phơi hàm của chính nó cho Gemini hay không.

### AccessibilityService: tự động hóa giao diện

- Khả năng (theo hướng dẫn chính thức): đọc cây giao diện khi khai báo `canRetrieveWindowContent`, chạm và vuốt bằng `dispatchGesture()` khi khai báo `canPerformGestures`, thao tác toàn hệ thống bằng `performGlobalAction()` như Back hoặc mở thanh thông báo.
- Rủi ro (ý kiến của mình): dịch vụ thấy toàn bộ nội dung màn hình của mọi app; văn bản trên màn hình có thể chứa chỉ dẫn độc hại; bấm nhầm trong app ngân hàng hoặc ví gây hậu quả thật; cập nhật app làm hỏng cách tìm nút.
- Restricted settings: theo trang trợ giúp của Google, từ Android 13 một số cài đặt bị hạn chế với app cài từ nguồn ngoài và người dùng phải vào Cài đặt, Ứng dụng, chọn app, mở menu ba chấm rồi chọn “Cho phép cài đặt bị hạn chế”. Android Authority cho biết cơ chế này áp dụng với app không cài bằng API cài đặt theo phiên (session-based), và từ Android 15 mở rộng sang quyền vẽ đè, thống kê sử dụng, quản trị thiết bị, vai trò SMS và quay số mặc định. Đây là nguồn thứ cấp, nên đối chiếu thêm với Android CDD.
- Google Play: chính sách cấm dùng Accessibility API để app tự khởi tạo, lập kế hoạch và thực hiện hành động; chỉ cho phép tự động hóa theo luật cố định, trừ công cụ hỗ trợ người khuyết tật được đánh dấu `isAccessibilityTool`. Hệ quả: module này không bao giờ lên Play được, nên đặt riêng thành một flavor để nếu có bản Play thì bỏ ra.

Thiết kế đề xuất (ý kiến): tool mức ngữ nghĩa thay vì tọa độ, gồm `android.ui.snapshot` trả cây giao diện rút gọn có mã nút, `android.ui.click(node)`, `android.ui.type(node, text)`, `android.ui.scroll`, `android.ui.back`. Danh sách app cho phép theo từng package, danh sách chặn mặc định gồm app ngân hàng, ví và trình quản lý mật khẩu; hiện chỉ báo “Agent đang điều khiển” kèm nút dừng khẩn cấp ở thông báo; mọi bước ghi vào nhật ký.

### Shizuku

Shizuku cho app gọi API hệ thống với quyền shell. Theo hướng dẫn của Shizuku: khởi động qua Wireless debugging từ Android 11 mà không cần máy tính, nhưng phải làm lại sau mỗi lần khởi động lại máy; Android 10 trở xuống cần cắm máy tính; máy root khởi động thẳng. Ý kiến: để tùy chọn nâng cao ở giai đoạn 5, dùng để cấp quyền và chạy lệnh mà API thường không có, coi mọi tool qua Shizuku là mức Money vì quyền rất rộng.

**Nguồn mục 2**

- [Calendar provider](https://developer.android.com/identity/providers/calendar-provider) (developer.android.com)
- [Contacts provider](https://developer.android.com/guide/topics/providers/contacts-provider) (developer.android.com)
- [Common intents (báo thức, lịch, bản đồ...)](https://developer.android.com/guide/components/intents-common) (developer.android.com)
- [Lấy vị trí hiện tại (Fused Location)](https://developer.android.com/develop/sensors-and-location/location/retrieve-current) (developer.android.com)
- [NotificationListenerService](https://developer.android.com/reference/android/service/notification/NotificationListenerService) (developer.android.com)
- [MediaSessionManager](https://developer.android.com/reference/android/media/session/MediaSessionManager) (developer.android.com)
- [Manifest.permission (READ_SMS, SEND_SMS, READ_CALL_LOG...)](https://developer.android.com/reference/android/Manifest.permission) (developer.android.com)
- [Google Play: SMS and Call Log permissions](https://support.google.com/googleplay/android-developer/answer/10208820) (support.google.com)
- [Hướng dẫn AccessibilityService](https://developer.android.com/guide/topics/ui/accessibility/service) (developer.android.com)
- [Google Play: AccessibilityService API policy](https://support.google.com/googleplay/android-developer/answer/10964491) (support.google.com)
- [Trợ giúp Android: restricted settings](https://support.google.com/android/answer/12623953) (support.google.com)
- [Android Authority: Android 15 siết app sideload](https://www.androidauthority.com/android-15-sideloaded-apps-restrictions-3481098/) (androidauthority.com)
- [Shizuku: hướng dẫn khởi động](https://shizuku.rikka.app/guide/setup/) (shizuku.rikka.app)
- [AppFunctions: tổng quan](https://developer.android.com/ai/appfunctions) (developer.android.com)
- [AppFunctions: release notes Jetpack](https://developer.android.com/jetpack/androidx/releases/appfunctions) (developer.android.com)
- [AppFunctions: Connected Apps](https://developer.android.com/ai/appfunctions/create-manage-connected-apps) (developer.android.com)
- [9to5Google: Google công bố AppFunctions](https://9to5google.com/2026/02/25/android-appfunctions-gemini/) (9to5google.com)

## 3. Ứng dụng Google

> **Cần theo dõi:** Từ 01/02/2027 Google bắt đầu thực thi: AI agent hoặc công cụ truy cập tương tự phải dùng Workspace MCP servers hoặc Workspace CLI để lấy dữ liệu Workspace, không gọi REST API trực tiếp. Từ 01/04/2027 bắt đầu tính phí bậc Scaled cho Gmail, Calendar, Drive (bậc Standard miễn phí, theo Google hơn 99% nhà phát triển nằm trong bậc này). Chưa rõ quy định áp dụng thế nào với tài khoản @gmail.com cá nhân vì thông báo ghi “dành cho khách hàng và nhà phát triển Google Workspace”.

### Dùng cách nào cho app nào

| App | Đường đi đề xuất | Scope hoặc quyền | Phân loại scope | Ghi chú |
| --- | --- | --- | --- | --- |
| Calendar | Content provider trên máy; Calendar MCP khi cần lịch chưa đồng bộ | `READ_CALENDAR`, `WRITE_CALENDAR`; MCP: xem reference từng tool | Google nêu đọc sự kiện Calendar là sensitive | Đường trên máy không qua OAuth |
| Danh bạ | `ContactsContract`; People API MCP khi cần | `READ_CONTACTS` | Không áp dụng cho đường trên máy | Google có People API MCP |
| Gmail | Gmail MCP `https://gmailmcp.googleapis.com/mcp/v1` | `gmail.readonly`, `gmail.compose`, `gmail.modify`; `gmail.settings.basic` chỉ khi tạo filter | Restricted; riêng `gmail.send` là sensitive | Chỉ đi qua dịch vụ của Google (MCP hoặc API), không có content provider để đọc thư |
| Drive | Drive MCP; chọn file cục bộ bằng bộ chọn file hệ thống (SAF) | `drive.file` (khuyên dùng); `drive`, `drive.readonly` | `drive.file` non-sensitive; `drive` và `drive.readonly` restricted | Chọn scope hẹp nhất có thể |
| Tasks | Tasks MCP | `tasks`, `tasks.readonly` | Chưa xác minh phân loại | MCP có `create_task`, `complete_task`; `delete_task` chỉ ở endpoint `/mcp/v1` |
| YouTube | YouTube Data API v3 (REST, không thuộc Workspace) | `youtube.readonly`, `youtube.force-ssl`, `youtube.upload` | Chưa xác minh phân loại | Quota mặc định 10.000 đơn vị mỗi ngày cho mỗi project |
| Photos | Photos Picker API: người dùng tự chọn ảnh trong app Google Photos | `photospicker.mediaitems.readonly` | Chưa xác minh phân loại | Library API từ 31/03/2025 chỉ thao tác được nội dung do chính app tạo |
| Keep | Chưa có đường cho tài khoản cá nhân | Không có | Không áp dụng | Keep API dành cho quản trị viên doanh nghiệp; Workspace MCP ghi “Keep coming soon” |
| Maps | Intent `geo:` hoặc link chỉ đường | Không cần | Không áp dụng | Người dùng bấm bước cuối |

Photos Picker hoạt động theo luồng: tạo session, mở `pickerUri` trong app Google Photos, người dùng chọn ảnh, app thăm dò session đến khi `mediaItemsSet` trả về true rồi liệt kê ảnh đã chọn. Phù hợp cho tool như “đính ảnh này vào ghi chú” và không cho agent lục toàn bộ thư viện.

### Luồng OAuth trên máy

Hai lựa chọn, tùy bạn muốn dựng sản phẩm cho ai:

| Lựa chọn | Cách hoạt động | Ưu | Nhược |
| --- | --- | --- | --- |
| A. Mỗi người tự tạo project (Personal mode) | Người dùng làm theo Personal mode onboarding trong Google Cloud console, tạo OAuth client loại Android, Desktop hoặc iOS có bật “Use this client for an AI-powered agent”, rồi dán client ID vào AndroidCode. Google ghi client này chỉ chạy cho đúng tài khoản Google của người tạo và không cần app verification | Không cần verification, không có CASA, không giới hạn 100 người | Cài đặt rườm rà; chỉ hợp người dùng là dev |
| B. Một OAuth client chung của AndroidCode | Bạn tạo một project, người dùng chỉ bấm đồng ý | Trải nghiệm mượt | Phải qua giới hạn 100 người dùng và verification (mục dưới) |

Ý kiến của mình: chạy A trước vì đối tượng đầu tiên là dev, rồi mới tính B khi có nhu cầu. Cơ chế lấy token trên máy:

- Credential Manager (Sign in with Google) lo việc xác định danh tính; `AuthorizationClient` lo việc cấp quyền. Google yêu cầu tách hai luồng và chỉ xin scope khi người dùng thực sự dùng tính năng cần nó.
- Trong Cloud Console, tạo OAuth client loại Android với package name và SHA-1 của khóa ký APK sideload. Hãy giữ ổn định một khóa ký duy nhất, đổi khóa là mất liên kết. Việc xác minh sở hữu app chỉ làm được với app trên Google Play.
- `AuthorizationClient.authorize()` trả access token sống khoảng một giờ; các lần sau gọi lại để lấy token mới mà không cần tương tác nếu người dùng chưa thu hồi quyền. Google khuyến cáo không lưu refresh token trên thiết bị, nên cách này hợp với kiến trúc local-first không có backend.
- Rust không tự giữ token mà gọi ngược một foreign trait `TokenProvider`, Kotlin gọi `authorize()` rồi trả access token cho `rmcp` gắn vào header Bearer khi nói chuyện với máy chủ MCP của Google.
- Cần Google Play services (thư viện `play-services-auth`). Máy không có GMS cần luồng dự phòng bằng Custom Tab và PKCE (ý kiến, chưa thử).

```kotlin
// Theo mẫu trong tài liệu "Authorize access to Google user data".
fun authorizeGoogle(activity: Activity, scopes: List<Scope>,
                    launcher: ActivityResultLauncher<IntentSenderRequest>,
                    onToken: (String) -> Unit) {
    val request = AuthorizationRequest.builder()
        .setRequestedScopes(scopes)
        .build()
    Identity.getAuthorizationClient(activity)
        .authorize(request)
        .addOnSuccessListener { result ->
            if (result.hasResolution()) {
                // Lần đầu: hiện màn đồng ý của Google
                launcher.launch(IntentSenderRequest.Builder(result.pendingIntent!!.intentSender).build())
            } else {
                onToken(result.accessToken!!)   // token ngắn hạn, đưa cho Rust qua TokenProvider
            }
        }
        .addOnFailureListener { e -> Log.e("Authz", "authorize failed", e) }
}
```

> **Chưa xác minh:** Token do `AuthorizationClient` cấp cho client loại Android có được máy chủ Workspace MCP chấp nhận hay không. Tài liệu Gmail MCP nói rõ rằng với cấu hình cá nhân có thể tạo client loại Web, Desktop, Android hoặc iOS, nhưng mình chưa thấy ví dụ nào dùng token từ AuthorizationClient. Phương án dự phòng: cho `rmcp` tự chạy OAuth với client ID của người dùng qua Custom Tab.

### Verification, giới hạn 100 người và CASA

| Tình huống | Cần gì | Chi tiết theo tài liệu Google |
| --- | --- | --- |
| Chỉ mình bạn dùng (Personal mode) | Không cần verification | Gmail MCP guide: client Personal mode chỉ dùng cho tài khoản của bạn và không cần app verification |
| Thử nghiệm với danh sách tester (Publishing status = Testing) | Không cần verification | Vẫn có màn cảnh báo tester, có giới hạn số người dùng, và tuổi thọ refresh token bị giới hạn |
| Công khai, dùng scope sensitive (ví dụ đọc sự kiện Calendar, `gmail.send`) | Brand verification (thường 2 đến 3 ngày làm việc) rồi sensitive scope verification | Cần trang chủ công khai, chính sách quyền riêng tư cùng domain, xác minh domain trong Search Console, video demo đăng YouTube chế độ không công khai |
| Công khai, dùng scope restricted (Gmail đọc hoặc sửa, `drive`, `drive.readonly`) | Restricted scope verification, có thể mất nhiều tuần | Nếu app có thể truy cập dữ liệu từ hoặc thông qua máy chủ bên thứ ba thì phải qua đánh giá bảo mật CASA hằng năm do đơn vị được Google chấp thuận thực hiện, và xác minh lại tối thiểu mỗi 12 tháng |
| Công khai nhưng chưa verify | Không được | Hiện màn “unverified app” và tối đa 100 người dùng mới cho tới khi được verify |

- Chi phí CASA: trang của Google không công bố giá. Một phòng lab bên thứ ba (Secusy, bài ngày 15/10/2026) báo giá CASA AL1 từ 499 đến 3.000 USD tùy gói, AL2 là 2.999 USD cộng 500 USD phí chứng nhận TrustCB. Đây là giá của một nhà cung cấp, không phải của Google; hãy hỏi lại trước khi tính ngân sách.
- Chưa rõ AndroidCode có bị tính là “thông qua máy chủ bên thứ ba” hay không. Dữ liệu thư nằm trên máy nhưng được gửi tới nhà cung cấp LLM, nên ý kiến của mình là nên giả định có và hỏi Google qua kênh hỗ trợ verification trước khi đầu tư.
- Chính sách Limited Use của Google yêu cầu dùng dữ liệu chỉ để cung cấp hoặc cải thiện tính năng hiển thị rõ cho người dùng. Workspace AI Tools Addendum còn cấm lưu dữ liệu lấy từ API trong thời gian dài; vì vậy bộ nhớ và nhật ký của agent không được giữ lại nội dung thư.
- Thông báo của Google nói dùng Workspace MCP “giúp đơn giản hóa” OAuth verification và CASA nhờ xác nhận người dùng, nhật ký kiểm toán tích hợp sẵn. Mình chưa thấy tài liệu nói cụ thể bỏ được bước nào, nên đừng tính là được miễn.

**Nguồn mục 3**

- [Authorize access to Google user data (Android)](https://developer.android.com/identity/authorization) (developer.android.com)
- [Sign in with Google bằng Credential Manager](https://developer.android.com/identity/sign-in/credential-manager-siwg) (developer.android.com)
- [Workspace Updates: MCP servers, CLI, usage tiers (24/11/2026)](https://workspaceupdates.googleblog.com/2026/11/mcp-servers-cli-standardized-usage-tiers-now-available.html) (workspaceupdates.googleblog.com)
- [Configure the Google Workspace MCP servers](https://developers.google.com/workspace/guides/configure-mcp-servers) (developers.google.com)
- [Configure the Gmail MCP server](https://developers.google.com/workspace/gmail/api/guides/configure-mcp-server) (developers.google.com)
- [Gmail API scopes](https://developers.google.com/workspace/gmail/api/auth/scopes) (developers.google.com)
- [Drive API scopes](https://developers.google.com/workspace/drive/api/guides/api-specific-auth) (developers.google.com)
- [Calendar API scopes](https://developers.google.com/workspace/calendar/api/auth) (developers.google.com)
- [Tasks API scopes](https://developers.google.com/workspace/tasks/auth) (developers.google.com)
- [YouTube Data API: authentication và scope](https://developers.google.com/youtube/v3/guides/authentication) (developers.google.com)
- [YouTube Data API: quota](https://developers.google.com/youtube/v3/determine_quota_cost) (developers.google.com)
- [Google Photos: thay đổi API (31/03/2025)](https://developers.google.com/photos/support/updates) (developers.google.com)
- [Google Photos: authorization scopes](https://developers.google.com/photos/overview/authorization) (developers.google.com)
- [Google Photos Picker API: bắt đầu](https://developers.google.com/photos/picker/guides/get-started-picker) (developers.google.com)
- [Keep API: tổng quan](https://developers.google.com/workspace/keep/api/guides) (developers.google.com)
- [Restricted scope verification](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification) (developers.google.com)
- [Sensitive scope verification](https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification) (developers.google.com)
- [Unverified apps (giới hạn 100 người dùng)](https://support.google.com/cloud/answer/7454865) (support.google.com)
- [OAuth App Verification Help Center](https://support.google.com/cloud/answer/13463073) (support.google.com)
- [App Defense Alliance: CASA](https://appdefensealliance.dev/casa) (appdefensealliance.dev)
- [Secusy: chi phí CASA 2026 (bên thứ ba)](https://www.secusy.ai/blog/google-casa-assessment-cost) (secusy.ai)
- [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy) (developers.google.com)

## 4. Connector cloud qua MCP

### Nơi tìm connector

| Nguồn | Là gì | Dùng cho AndroidCode | Lưu ý |
| --- | --- | --- | --- |
| MCP Registry chính thức | Kho metadata trung tâm cho server MCP công khai, có REST API; mỗi server có `server.json` ghi tên, địa chỉ remote hoặc gói cài đặt | Nguồn dữ liệu cho màn “Thêm connector”: tìm server, lấy URL remote | Đang ở bản preview, có thể đổi hoặc xóa dữ liệu; không chứa server riêng tư |
| Smithery | Trước là chợ MCP kèm proxy và quản lý OAuth | Chỉ dùng thư mục để tra URL của hãng | Theo bài tổng hợp (trích thông báo của Smithery), proxy, API, Connect, tài khoản ngừng ngày 31/10/2026; thư mục vẫn chạy, do Arcade.dev vận hành. Chưa mở được trang thông báo gốc |
| Composio | Tầng xác thực và công cụ cho hơn 1.500 app; mỗi người dùng nối tài khoản qua Connect Link; có endpoint MCP lưu trên máy chủ của họ | Tùy chọn nâng cao: người dùng tự nhập API key của mình | Dữ liệu và token đi qua hạ tầng của Composio, ngược với tinh thần local-first |
| Pipedream Connect | Hơn 3.000 API; tool gọi qua MCP của Pipedream | Tùy chọn nâng cao | Cần project Pipedream cùng client ID và client secret để lấy access token, nên cần backend giữ secret, không nhét vào APK (ý kiến) |

### MCP do chính hãng cung cấp

Bảng dưới là các endpoint ghi trong tài liệu của hãng mà mình đã mở được. Google đã nêu ở mục 3.

| Hãng | Endpoint | Đăng nhập | Ghi chú |
| --- | --- | --- | --- |
| Notion | `https://mcp.notion.com/mcp` | OAuth | Tài liệu chính thức hướng dẫn nối bằng OAuth từ các client MCP |
| Atlassian (Jira, Confluence, Bitbucket...) | `https://mcp.atlassian.com/v2/mcp` | OAuth | Bản v2; từ 01/03/2027 bản v1 tự chuyển sang v2, client cũ phải xóa clientId và credential `.well-known` đã cache |
| GitHub | `https://api.githubcopilot.com/mcp/` | Xem tài liệu remote server | Tài liệu repo `github-mcp-server` có hướng dẫn server remote; mình chưa đọc phần xác thực |
| Stripe | `https://mcp.stripe.com` | OAuth hoặc agent API key | Từ 11/01/2027 Stripe MCP không nhận secret key đầy đủ hay restricted key thường; Stripe khuyên bật phê duyệt tool |
| PayPal | `https://mcp.paypal.com` (sandbox: `https://mcp.sandbox.paypal.com`) | Tài liệu mô tả “token authorization” bằng client credentials | Chưa rõ có luồng OAuth cho người dùng cuối |
| Box | `https://mcp.box.com` | OAuth (authorize và token URL nêu trong tài liệu) | Quản trị viên phải bật server trong Admin Console; scope `docgen.readwrite` cần Enterprise Advanced |
| Wix | `https://mcp.wix.com/mcp` | OAuth | Tài liệu có cấu hình `oauth.enabled` |
| Canva | `https://mcp.canva.com/mcp` | OAuth | Canva có trang “AI Connector” chính thức nhưng mình không mở được; URL lấy từ thư mục bên thứ ba mcpservers.org nên cần kiểm lại |

### MCP Authorization và hỗ trợ của rmcp

| Bước | Chuyện gì xảy ra | Chuẩn |
| --- | --- | --- |
| 1 | Gọi server không có token, nhận 401 kèm `WWW-Authenticate` | RFC 6750 |
| 2 | Đọc Protected Resource Metadata để biết authorization server | RFC 9728 |
| 3 | Đọc metadata của authorization server | RFC 8414 |
| 4 | Có `client_id`: qua Client ID Metadata Documents, đăng ký sẵn, hoặc đăng ký động | CIMD, RFC 7591 |
| 5 | Mở trình duyệt xin quyền (authorization code + PKCE, kèm `resource`) | OAuth 2.1, RFC 8707 |
| 6 | Gửi `Authorization: Bearer` cho mỗi request, tự làm mới khi hết hạn | OAuth 2.1 |

Phiên bản đặc tả mới nhất mà README của `rmcp` nhắc tới là 2026-07-28, vẫn tương thích với bản 2025-11-25. Đặc tả nói authorization là tùy chọn; với transport HTTP thì nên theo đặc tả này, với stdio thì không, mà lấy thông tin xác thực từ môi trường.

`rmcp` hỗ trợ đủ các mảnh này khi bật feature `auth`: OAuth 2.1 với PKCE S256, ràng buộc tham số `resource` (RFC 8707), khám phá Protected Resource Metadata (RFC 9728), Authorization Server Metadata (RFC 8414), đăng ký client động (RFC 7591), Client ID Metadata Documents, chọn scope theo `WWW-Authenticate`, nâng scope khi gặp 403, và tự làm mới token. Trait `CredentialStore` có ba hàm `load`, `save`, `clear` để bạn tự quyết nơi lưu token.

- Phần còn lại là việc của Kotlin: mở Custom Tab tới URL cấp quyền và bắt kết quả quay về. Có hai cách: scheme riêng như `androidcode://oauth/callback` hoặc HTTPS App Link (cần domain và tệp `assetlinks.json`). Hãng nào chấp nhận scheme riêng thì chưa kiểm tra từng nơi.
- Cách đăng ký client: Client ID Metadata Documents cần một URL HTTPS công khai làm client ID, tức là cần domain; đăng ký client động (DCR) thì không cần nhưng không phải máy chủ nào cũng bật; pre-registration (như client ID của Google ở mục 3) thì làm thủ công từng hãng. Ý kiến: bật cả ba, ưu tiên theo thứ tự đặc tả quy định.
- Chưa xác minh: `rmcp` với TLS có build và chạy ổn trên Android arm64 hay không (đã nêu ở bản nghiên cứu trước), và cách `rmcp` xử lý client đã đăng ký sẵn như Google.

```rust
// Phác thảo, chưa biên dịch. CredentialStore lấy từ rmcp::transport::auth (feature "auth").
#[uniffi::export(foreign)]
pub trait SecretStore: Send + Sync {
    fn get(&self, key: String) -> Result<Option<String>, BridgeError>;
    fn put(&self, key: String, value: String) -> Result<(), BridgeError>;
    fn delete(&self, key: String) -> Result<(), BridgeError>;
}

struct KeystoreCredentialStore { server: String, secrets: Arc<dyn SecretStore> }

#[async_trait::async_trait]
impl CredentialStore for KeystoreCredentialStore {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        let raw = self.secrets.get(format!("mcp:{}", self.server)).map_err(to_auth_err)?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }
    async fn save(&self, c: StoredCredentials) -> Result<(), AuthError> {
        let json = serde_json::to_string(&c).map_err(to_auth_err)?;
        self.secrets.put(format!("mcp:{}", self.server), json).map_err(to_auth_err)
    }
    async fn clear(&self) -> Result<(), AuthError> {
        self.secrets.delete(format!("mcp:{}", self.server)).map_err(to_auth_err)
    }
}
```

### Lưu token an toàn trên Android

- Android Keystore giữ khóa ở dạng không xuất ra được, có thể gắn với phần cứng an toàn (TEE hoặc StrongBox) và giới hạn khi nào được dùng, kể cả bắt xác thực người dùng.
- `EncryptedSharedPreferences` đã bị đánh dấu deprecated từ `androidx.security:security-crypto` 1.1.0, tài liệu chỉ dẫn quay về `SharedPreferences` và cảnh báo không để tệp này vào Auto Backup vì khôi phục sang máy khác sẽ mất khóa. Vì vậy đừng xây mới trên nó.
- Ý kiến của mình: tự tạo một khóa AES-256-GCM trong Keystore cho mỗi connector, mã hóa JSON token rồi ghi vào `noBackupFilesDir`. Với tool mức Money, tạo khóa có yêu cầu xác thực người dùng. Lõi Rust không bao giờ ghi token ra đĩa hay nhật ký, chỉ giữ trong bộ nhớ và gọi `SecretStore` khi cần.
- Cho phép thu hồi: nút “Ngắt kết nối” xóa blob trên máy, gọi `revokeAccess()` với Google, và với MCP thì xóa credential rồi hướng dẫn người dùng thu hồi ở trang tài khoản của hãng.

```kotlin
fun secretKey(alias: String): SecretKey {
    val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    (ks.getKey(alias, null) as? SecretKey)?.let { return it }
    val spec = KeyGenParameterSpec.Builder(
        alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .setKeySize(256)
        .build()
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        .apply { init(spec) }
        .generateKey()
}
```

**Nguồn mục 4**

- [MCP Registry: giới thiệu](https://modelcontextprotocol.io/registry/about) (modelcontextprotocol.io)
- [MCP Authorization (bản 2026-07-28)](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization) (modelcontextprotocol.io)
- [MCP Authorization (bản 2025-11-25)](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization) (modelcontextprotocol.io)
- [rmcp: README](https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/main/README.md) (github.com)
- [rmcp: OAuth support](https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/main/docs/OAUTH_SUPPORT.md) (github.com)
- [rmcp: trait CredentialStore](https://docs.rs/rmcp/latest/rmcp/transport/auth/trait.CredentialStore.html) (docs.rs)
- [Notion: kết nối bằng MCP](https://developers.notion.com/guides/mcp/get-started-with-mcp) (developers.notion.com)
- [Atlassian remote MCP server](https://support.atlassian.com/atlassian-rovo-mcp-server/docs/getting-started-with-the-atlassian-remote-mcp-server/) (support.atlassian.com)
- [GitHub MCP server: remote server](https://github.com/github/github-mcp-server/blob/main/docs/remote-server.md) (github.com)
- [Stripe MCP](https://docs.stripe.com/mcp) (docs.stripe.com)
- [PayPal MCP server](https://developer.paypal.com/tools/mcp-server/) (developer.paypal.com)
- [Box: MCP server remote](https://developer.box.com/guides/box-mcp/remote/) (developer.box.com)
- [Wix MCP](https://dev.wix.com/docs/sdk/articles/use-the-wix-mcp/about-the-wix-mcp) (dev.wix.com)
- [Canva: AI Connector (Connect APIs)](https://www.canva.dev/docs/connect/canva-mcp-server-setup/) (canva.dev)
- [Canva Help Center: kết nối trợ lý AI](https://www.canva.com/help/mcp-agent-setup/) (canva.com)
- [Thư mục mcpservers.org: Canva (bên thứ ba)](https://mcpservers.org/remote-mcp-servers/canva) (mcpservers.org)
- [o11: Smithery Connect ngừng hoạt động (bên thứ ba)](https://o11.ai/blog/smithery-connect-migration) (o11.ai)
- [Composio: tài liệu](https://docs.composio.dev/docs) (docs.composio.dev)
- [Composio: Authentication](https://docs.composio.dev/docs/authentication) (docs.composio.dev)
- [Pipedream: MCP cho nhà phát triển](https://pipedream.com/docs/connect/mcp/developers) (pipedream.com)
- [Android Keystore](https://developer.android.com/privacy-and-security/keystore) (developer.android.com)
- [EncryptedSharedPreferences (deprecated)](https://developer.android.com/reference/androidx/security/crypto/EncryptedSharedPreferences) (developer.android.com)

## 5. Kế hoạch theo giai đoạn

### Kiến trúc tổng thể

```mermaid
flowchart TB
  subgraph UIL["Kotlin + Compose"]
    CHAT["Chat / Agent UI"]
    CONF["Màn Kết nối (nút Cho phép)"]
    CONFIRM["Bottom sheet xác nhận"]
    AUDITUI["Màn Nhật ký hoạt động"]
  end
  subgraph KSV["Dịch vụ Android (Kotlin)"]
    BR["AndroidBridge (UniFFI foreign trait)"]
    PROV["Calendar, Contacts, AlarmClock, Location"]
    NL["NotificationListener + MediaSession"]
    A11Y["AccessibilityService (giai đoạn 5)"]
    AUTHZ["AuthorizationClient / Custom Tab OAuth"]
    KS["SecretStore trên Keystore"]
  end
  subgraph CORE["Lõi Rust (cdylib, UniFFI)"]
    LOOP["Agent loop"]
    REG["Tool registry (ToolSpec)"]
    POL["Policy: quyền, mức rủi ro, taint rule"]
    AUD["Audit log (SQLite)"]
    MCPC["rmcp client: Streamable HTTP + auth"]
  end
  subgraph CLOUD["Cloud"]
    GWS["Google Workspace MCP"]
    VEND["MCP của hãng: Notion, Atlassian, GitHub, Stripe, PayPal, Box, Wix, Canva"]
    OPT["Tùy chọn: Composio / Pipedream"]
  end
  CHAT --> LOOP --> REG --> POL
  POL -->|hỏi người dùng| CONFIRM
  POL --> AUD --> AUDITUI
  REG -->|tool trên máy| BR
  BR --> PROV
  BR --> NL
  BR --> A11Y
  REG -->|tool MCP| MCPC
  MCPC --> GWS
  MCPC --> VEND
  MCPC -.-> OPT
  MCPC -->|CredentialStore| KS
  AUTHZ --> KS
  CONF --> BR
```

### Các giai đoạn

Thời lượng là ước lượng của mình cho một người làm, có dùng AI viết code; chưa đo và sẽ lệch tùy tốc độ gỡ lỗi trên máy thật.

| Giai đoạn | Việc chính | Sản phẩm bàn giao | Ước lượng |
| --- | --- | --- | --- |
| 0. Khung | `ToolSpec`, registry, `AndroidBridge` và `SecretStore` qua UniFFI, policy engine, bottom sheet xác nhận, audit log SQLite, màn Kết nối | Tool giả `android.debug.echo` chạy trọn vòng: agent gọi, qua chính sách, hỏi xác nhận, ghi nhật ký | 1 tuần |
| 1. Trên máy, cơ bản | Lịch (đọc, tạo qua intent rồi qua ghi trực tiếp), Danh bạ đọc, Báo thức và hẹn giờ, Vị trí, chia sẻ và deep link; luồng xin quyền theo ngữ cảnh | Agent trả lời “lịch hôm nay”, đặt báo thức, tìm số trong danh bạ; mỗi lần xin quyền đều có lời giải thích; bộ test cho từng tool | 1 đến 2 tuần |
| 2. Sự kiện thiết bị | Notification listener, MediaSession, bộ lọc OTP, luật “khi có thông báo thì chạy việc”; SMS và nhật ký cuộc gọi chỉ bật theo cờ thử nghiệm | Tóm tắt thông báo, điều khiển trình phát nhạc, quy tắc tự động có thể bật tắt | 1 tuần |
| 3. Google qua Workspace MCP | OAuth client Personal mode (lựa chọn A), `TokenProvider`, nối `rmcp` tới Gmail, Calendar, Drive, Tasks MCP; hỗ trợ elicitation; Photos Picker; kế hoạch verification nếu cần lựa chọn B | Đọc và soạn draft Gmail, tạo sự kiện Calendar, đọc file Drive; mọi thao tác gửi hoặc xóa đều qua hộp xác nhận | 2 tuần |
| 4. MCP của các hãng | `rmcp` với feature `auth`, `CredentialStore` nối Keystore, Custom Tab và App Link, màn thêm connector từ MCP Registry. Làm Notion, GitHub, Atlassian trước; Stripe và PayPal ở chế độ chỉ đọc, thao tác ghi bắt buộc mức Money; sau đó Box, Wix, Canva | Thêm một connector MCP mới bằng cách dán URL hoặc chọn từ Registry, đăng nhập, dùng được ngay | 2 đến 3 tuần |
| 5. Accessibility và Shizuku | Dịch vụ trợ năng ở flavor riêng, tool `android.ui.*`, danh sách app cho phép và chặn, chỉ báo và nút dừng, hướng dẫn bật restricted settings; Shizuku tùy chọn | Agent mở một app, tìm và bấm một nút theo chỉ dẫn với người dùng theo dõi, có nhật ký từng bước | 3 tuần trở lên |

Lý do thứ tự: giai đoạn 1 và 2 là thứ chỉ một app trên Android mới làm được và không cần tài khoản hay duyệt nào; giai đoạn 3 và 4 phụ thuộc chính sách bên ngoài (Google, các hãng) nên đặt sau khi lõi chính sách và xác nhận đã vững; giai đoạn 5 rủi ro cao nhất nên đi cuối.

### Rủi ro

| Rủi ro | Mức (ý kiến) | Giảm thiểu |
| --- | --- | --- |
| Chính sách Google đổi nhanh (thực thi MCP từ 01/02/2027, tính phí từ 01/04/2027) | Cao | Dùng Workspace MCP ngay từ đầu; giữ lớp `TokenProvider` tách rời để đổi cách lấy token |
| Verification restricted và CASA tốn thời gian, tiền | Trung bình | Chạy Personal mode trước; chỉ làm lựa chọn B khi có nhu cầu thật; hỏi Google về điều kiện CASA |
| Prompt injection qua email, thông báo, trang web, văn bản trên màn hình | Cao | Taint rule, xác nhận mức External và Money, không chạy tool ghi chỉ từ nội dung không tin cậy |
| Lộ token | Cao | Keystore, không ghi token ra đĩa từ phía Rust, loại trừ khỏi backup, che trong nhật ký |
| Hãng máy giết dịch vụ nền, restricted settings gây khó khi cài đặt | Trung bình | Foreground service, màn hướng dẫn từng bước cho từng hãng máy, kiểm tra trạng thái quyền mỗi lần mở app |
| Cầu UniFFI khóa chết hoặc chậm khi tool chặn lâu | Trung bình | Gọi `AndroidBridge` từ thread riêng, đặt timeout, đo trên máy thật |
| Phụ thuộc dịch vụ ngoài biến mất (như Smithery Connect) | Trung bình | Ưu tiên endpoint của hãng, coi Composio và Pipedream là tùy chọn |

### Câu hỏi mở và việc chưa xác minh

- Token từ `AuthorizationClient` có dùng được cho Workspace MCP với client loại Android không, hay phải để `rmcp` tự chạy OAuth với client ID của người dùng?
- Quy định “agent phải dùng MCP hoặc CLI” có áp dụng cho tài khoản @gmail.com cá nhân không?
- AndroidCode có cần CASA nếu dữ liệu thư đi tới nhà cung cấp LLM? Cần hỏi Google trực tiếp.
- Giá CASA thực tế: mình chỉ có báo giá của một phòng lab bên thứ ba.
- AppFunctions: trạng thái ổn định hay thử nghiệm (hai trang tài liệu ghi khác nhau), danh sách app bên thứ ba hỗ trợ, và việc app sideload có tự phơi hàm của mình cho Gemini được không.
- Phân loại sensitive hay restricted của scope Tasks, YouTube, Photos Picker: chưa đọc được bảng phân loại chính thức.
- Canva: URL MCP chính thức (mình chỉ có từ thư mục bên thứ ba); GitHub: cách xác thực của server remote; PayPal: có OAuth cho người dùng cuối hay chỉ client credentials.
- Smithery ngừng Connect: chưa mở được thông báo gốc của Smithery, chỉ có bài của bên thứ ba trích lại.
- Restricted settings: cơ chế “cài bằng session installer thì không bị chặn” có tận dụng được cho cách phát hành APK của AndroidCode không; nên đối chiếu Android CDD.
- UniFFI: hàm `async` của foreign trait; tên lớp lỗi Kotlin được sinh ra.
- `rmcp` với TLS trên Android arm64 và với client OAuth đã đăng ký sẵn.
- Android 10 trở lên hạn chế khởi chạy Activity từ nền: ảnh hưởng thế nào tới các tool dùng intent khi agent chạy trong foreground service.
