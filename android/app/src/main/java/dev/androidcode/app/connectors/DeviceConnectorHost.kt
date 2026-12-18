package dev.androidcode.app.connectors

import android.Manifest
import android.annotation.SuppressLint
import android.app.SearchManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationManager
import android.media.AudioManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.Environment
import android.os.StatFs
import android.provider.AlarmClock
import android.provider.CalendarContract
import android.provider.ContactsContract
import android.provider.MediaStore
import android.provider.Settings
import androidx.annotation.Keep
import androidx.core.content.ContextCompat
import dev.androidcode.app.core.KeystoreSecretStore
import org.json.JSONArray
import org.json.JSONObject
import java.util.TimeZone
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * Native Android device-connector bridge invoked directly by Rust `:core` (`ac-android-jni`)
 * via JNI on background worker threads.
 *
 * All JNI-targeted entry points carry `@Keep` so R8 release shrinking never strips them.
 */
@Keep
class DeviceConnectorHost(
    private val context: Context,
    private val secretStore: KeystoreSecretStore,
) {

    @Keep
    fun checkPermissionsFromNative(csvPermissions: String): String {
        val out = JSONObject()
        for (raw in csvPermissions.split(',')) {
            val perm = raw.trim()
            if (perm.isEmpty()) continue
            val granted = when (perm) {
                "special:notification_listener" -> AgentNotificationListener.isPermissionGranted(context)
                "special:accessibility" -> AccessibilityConnectorBridge.isEnabled(context)
                else -> ContextCompat.checkSelfPermission(context, perm) == PackageManager.PERMISSION_GRANTED
            }
            out.put(perm, granted)
        }
        return out.toString()
    }

    @Keep
    fun persistSecretFromNative(credentialRef: String, valueJson: String): Boolean {
        val chars = valueJson.toCharArray()
        return try {
            secretStore.putSecret(credentialRef, chars)
        } finally {
            chars.fill('\u0000')
        }
    }

    @Keep
    fun deleteSecretFromNative(credentialRef: String): Boolean {
        return secretStore.deleteSecret(credentialRef)
    }

    @Keep
    fun invokeToolFromNative(toolName: String, argsJson: String): String {
        val args = runCatching { JSONObject(argsJson) }.getOrElse { JSONObject() }
        return try {
            val data = when (toolName) {
                "android.calendar.list_events" -> listCalendarEvents(args)
                "android.calendar.create_event" -> createCalendarEvent(args)
                "android.contacts.search" -> searchContacts(args)
                "android.alarm.set_alarm" -> setAlarm(args)
                "android.alarm.set_timer" -> setTimer(args)
                "android.location.get_current" -> getCurrentLocation()
                "android.intent.open_map",
                "android.maps.search",
                -> openMap(args)
                "android.maps.directions" -> openMapDirections(args)
                "android.youtube.search" -> openYouTubeSearch(args)
                "android.youtube.open" -> openYouTubeVideo(args)
                "android.phone.dial" -> openPhoneDialer(args)
                "android.intent.compose_sms",
                "android.phone.sms",
                -> composeSms(args)
                "android.intent.share_text",
                "android.clipboard.share",
                -> shareText(args)
                "android.clipboard.read" -> readClipboardSafe()
                "android.clipboard.write" -> writeClipboard(args)
                "android.device.status" -> deviceStatus()
                "android.notifications.list_recent" -> listNotifications(args)
                "android.notifications.reply",
                "android.whatsapp.reply",
                "android.messenger.reply",
                "android.zalo.reply",
                -> replyNotification(args)
                "android.whatsapp.list_messages" -> listAppNotifications("com.whatsapp", args)
                "android.whatsapp.open_chat" -> openWhatsAppChat(args)
                "android.messenger.list_messages" -> listAppNotifications("com.facebook.orca", args)
                "android.zalo.list_messages" -> listAppNotifications("com.zing.zalo", args)
                "android.zalo.open_chat" -> openZaloChat(args)
                "android.tiktok.open" -> openTikTok(args)
                "android.spotify.search" -> openSpotifySearch(args)
                "android.spotify.control" -> mediaControl(args)
                "android.app.open" -> openInstalledApp(args)
                "android.browser.open_external" -> openExternalUrl(args)
                "android.media.status" -> mediaStatus()
                "android.media.control" -> mediaControl(args)
                "android.ui.snapshot",
                "android.ui.click",
                "android.ui.type",
                "android.ui.scroll",
                "android.ui.back",
                "android.ui.record_start",
                "android.ui.record_stop",
                -> AccessibilityConnectorBridge.invoke(context, toolName, args)
                else -> return errJson("unavailable", null, "Unknown Android connector tool '$toolName'")
            }
            okJson(data)
        } catch (perm: MissingPermissionException) {
            errJson("needs_permission", perm.permission, perm.message ?: "Permission required")
        } catch (err: Exception) {
            errJson("failed", null, err.message ?: "Android connector error")
        }
    }

    private fun requirePermission(permission: String, rationale: String) {
        val granted = when (permission) {
            "special:notification_listener" -> AgentNotificationListener.isPermissionGranted(context)
            "special:accessibility" -> AccessibilityConnectorBridge.isEnabled(context)
            else -> ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED
        }
        if (!granted) {
            throw MissingPermissionException(permission, rationale)
        }
    }

    private fun listCalendarEvents(args: JSONObject): String {
        requirePermission(
            Manifest.permission.READ_CALENDAR,
            "Grant Calendar access to read your schedule.",
        )
        val now = System.currentTimeMillis()
        val fromMs = args.optLong("from_ms", now - 12L * 3600L * 1000L)
        val toMs = args.optLong("to_ms", now + 7L * 24L * 3600L * 1000L)
        val limit = args.optInt("limit", 30).coerceIn(1, 100)

        val projection = arrayOf(
            CalendarContract.Instances.EVENT_ID,
            CalendarContract.Instances.TITLE,
            CalendarContract.Instances.BEGIN,
            CalendarContract.Instances.END,
            CalendarContract.Instances.EVENT_LOCATION,
            CalendarContract.Instances.ALL_DAY,
        )
        val arr = JSONArray()
        CalendarContract.Instances.query(context.contentResolver, projection, fromMs, toMs)?.use { c ->
            while (c.moveToNext() && arr.length() < limit) {
                arr.put(
                    JSONObject()
                        .put("id", c.getLong(0))
                        .put("title", c.getString(1).orEmpty())
                        .put("beginMs", c.getLong(2))
                        .put("endMs", c.getLong(3))
                        .put("location", c.getString(4).orEmpty())
                        .put("allDay", c.getInt(5) != 0),
                )
            }
        }
        return JSONObject()
            .put("count", arr.length())
            .put("fromMs", fromMs)
            .put("toMs", toMs)
            .put("events", arr)
            .toString()
    }

    private fun createCalendarEvent(args: JSONObject): String {
        val title = args.optString("title", "").trim()
        val beginMs = args.optLong("begin_ms", 0L)
        val endMs = args.optLong("end_ms", beginMs + 3600_000L)
        val location = args.optString("location", "")
        val description = args.optString("description", "")
        if (title.isEmpty() || beginMs <= 0L) {
            throw IllegalArgumentException("title and begin_ms are required")
        }

        val hasWrite = ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.WRITE_CALENDAR,
        ) == PackageManager.PERMISSION_GRANTED

        if (hasWrite) {
            val calId = findPrimaryWritableCalendarId()
            if (calId != null) {
                val values = ContentValues().apply {
                    put(CalendarContract.Events.CALENDAR_ID, calId)
                    put(CalendarContract.Events.TITLE, title)
                    put(CalendarContract.Events.DTSTART, beginMs)
                    put(CalendarContract.Events.DTEND, endMs)
                    put(CalendarContract.Events.EVENT_LOCATION, location)
                    put(CalendarContract.Events.DESCRIPTION, description)
                    put(CalendarContract.Events.EVENT_TIMEZONE, TimeZone.getDefault().id)
                }
                val uri = context.contentResolver.insert(CalendarContract.Events.CONTENT_URI, values)
                return JSONObject()
                    .put("created", true)
                    .put("mode", "direct")
                    .put("eventUri", uri?.toString().orEmpty())
                    .put("title", title)
                    .toString()
            }
        }

        // Fallback: open pre-filled Calendar insert form via standard Android Intent
        val intent = Intent(Intent.ACTION_INSERT).apply {
            data = CalendarContract.Events.CONTENT_URI
            putExtra(CalendarContract.Events.TITLE, title)
            putExtra(CalendarContract.EXTRA_EVENT_BEGIN_TIME, beginMs)
            putExtra(CalendarContract.EXTRA_EVENT_END_TIME, endMs)
            putExtra(CalendarContract.Events.EVENT_LOCATION, location)
            putExtra(CalendarContract.Events.DESCRIPTION, description)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject()
            .put("created", true)
            .put("mode", "intent_editor")
            .put("title", title)
            .toString()
    }

    private fun findPrimaryWritableCalendarId(): Long? {
        val projection = arrayOf(
            CalendarContract.Calendars._ID,
            CalendarContract.Calendars.IS_PRIMARY,
            CalendarContract.Calendars.CALENDAR_ACCESS_LEVEL,
        )
        var fallbackId: Long? = null
        context.contentResolver.query(
            CalendarContract.Calendars.CONTENT_URI,
            projection,
            "${CalendarContract.Calendars.VISIBLE} = 1",
            null,
            null,
        )?.use { c ->
            while (c.moveToNext()) {
                val id = c.getLong(0)
                val primary = c.getInt(1) != 0
                val access = c.getInt(2)
                if (access >= CalendarContract.Calendars.CAL_ACCESS_CONTRIBUTOR) {
                    if (primary) return id
                    if (fallbackId == null) fallbackId = id
                }
            }
        }
        return fallbackId
    }

    private fun searchContacts(args: JSONObject): String {
        requirePermission(
            Manifest.permission.READ_CONTACTS,
            "Grant Contacts access to look up phone numbers and emails.",
        )
        val query = args.optString("query", "").trim()
        val limit = args.optInt("limit", 20).coerceIn(1, 50)
        val projection = arrayOf(
            ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME,
            ContactsContract.CommonDataKinds.Phone.NUMBER,
        )
        val selection = if (query.isNotEmpty()) {
            "${ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME} LIKE ? OR ${ContactsContract.CommonDataKinds.Phone.NUMBER} LIKE ?"
        } else {
            null
        }
        val selArgs = if (query.isNotEmpty()) arrayOf("%$query%", "%$query%") else null
        val arr = JSONArray()
        context.contentResolver.query(
            ContactsContract.CommonDataKinds.Phone.CONTENT_URI,
            projection,
            selection,
            selArgs,
            "${ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME} ASC",
        )?.use { c ->
            val seen = HashSet<String>()
            while (c.moveToNext() && arr.length() < limit) {
                val name = c.getString(0).orEmpty()
                val phone = c.getString(1).orEmpty()
                val dedupKey = "$name|$phone"
                if (seen.add(dedupKey)) {
                    arr.put(JSONObject().put("name", name).put("phone", phone))
                }
            }
        }
        return JSONObject()
            .put("count", arr.length())
            .put("query", query)
            .put("contacts", arr)
            .toString()
    }

    private fun setAlarm(args: JSONObject): String {
        val hour = args.optInt("hour", -1)
        val minutes = args.optInt("minutes", 0).coerceIn(0, 59)
        val message = args.optString("message", "AndroidCode Alarm")
        if (hour !in 0..23) throw IllegalArgumentException("hour must be between 0 and 23")
        val intent = Intent(AlarmClock.ACTION_SET_ALARM).apply {
            putExtra(AlarmClock.EXTRA_HOUR, hour)
            putExtra(AlarmClock.EXTRA_MINUTES, minutes)
            putExtra(AlarmClock.EXTRA_MESSAGE, message)
            putExtra(AlarmClock.EXTRA_SKIP_UI, false)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject()
            .put("ok", true)
            .put("hour", hour)
            .put("minutes", minutes)
            .put("message", message)
            .toString()
    }

    private fun setTimer(args: JSONObject): String {
        val seconds = args.optInt("seconds", 0)
        val message = args.optString("message", "AndroidCode Timer")
        if (seconds <= 0) throw IllegalArgumentException("seconds must be positive")
        val intent = Intent(AlarmClock.ACTION_SET_TIMER).apply {
            putExtra(AlarmClock.EXTRA_LENGTH, seconds)
            putExtra(AlarmClock.EXTRA_MESSAGE, message)
            putExtra(AlarmClock.EXTRA_SKIP_UI, false)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject()
            .put("ok", true)
            .put("seconds", seconds)
            .put("message", message)
            .toString()
    }

    @SuppressLint("MissingPermission")
    private fun getCurrentLocation(): String {
        val hasFine = ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.ACCESS_FINE_LOCATION,
        ) == PackageManager.PERMISSION_GRANTED
        val hasCoarse = ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.ACCESS_COARSE_LOCATION,
        ) == PackageManager.PERMISSION_GRANTED
        if (!hasFine && !hasCoarse) {
            throw MissingPermissionException(
                Manifest.permission.ACCESS_COARSE_LOCATION,
                "Grant Location permission to read your current coordinates.",
            )
        }
        val lm = context.getSystemService(Context.LOCATION_SERVICE) as LocationManager
        val providers = listOf(LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER, LocationManager.PASSIVE_PROVIDER)
            .filter { runCatching { lm.isProviderEnabled(it) }.getOrDefault(false) }

        var fresh: Location? = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && providers.isNotEmpty()) {
            val latch = CountDownLatch(1)
            runCatching {
                lm.getCurrentLocation(
                    providers.first(),
                    null,
                    context.mainExecutor,
                ) { loc ->
                    fresh = loc
                    latch.countDown()
                }
                latch.await(6, TimeUnit.SECONDS)
            }
        }
        val loc = fresh ?: providers.firstNotNullOfOrNull { p ->
            runCatching { lm.getLastKnownLocation(p) }.getOrNull()
        } ?: throw IllegalStateException("No GPS/network location fix available yet")

        return JSONObject()
            .put("latitude", loc.latitude)
            .put("longitude", loc.longitude)
            .put("accuracyMeters", loc.accuracy.toDouble())
            .put("provider", loc.provider.orEmpty())
            .put("timeMs", loc.time)
            .toString()
    }

    private fun openMap(args: JSONObject): String {
        val query = args.optString("query", "").trim()
        if (query.isEmpty()) throw IllegalArgumentException("query is required")
        val uri = Uri.parse("geo:0,0?q=${Uri.encode(query)}")
        val intent = Intent(Intent.ACTION_VIEW, uri).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject().put("opened", true).put("query", query).toString()
    }

    private fun shareText(args: JSONObject): String {
        val title = args.optString("title", "Share")
        val text = args.optString("text", "")
        if (text.isBlank()) throw IllegalArgumentException("text is required")
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_SUBJECT, title)
            putExtra(Intent.EXTRA_TEXT, text)
        }
        val chooser = Intent.createChooser(send, title).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(chooser)
        return JSONObject().put("openedShareSheet", true).toString()
    }

    private fun composeSms(args: JSONObject): String {
        val phone = args.optString("phone", "").trim()
        val body = args.optString("body", "")
        if (phone.isEmpty()) throw IllegalArgumentException("phone is required")
        val intent = Intent(Intent.ACTION_SENDTO, Uri.parse("smsto:${Uri.encode(phone)}")).apply {
            putExtra("sms_body", body)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject().put("openedSmsComposer", true).put("phone", phone).toString()
    }

    private fun listNotifications(args: JSONObject): String {
        requirePermission(
            "special:notification_listener",
            "Enable Notification Access for AndroidCode in System Settings to summarize messages (OTP codes are strictly blocked).",
        )
        val filter = args.optString("package_filter", "")
        val limit = args.optInt("limit", 20)
        return AgentNotificationListener.listRecentJson(filter, limit)
    }

    private fun replyNotification(args: JSONObject): String {
        requirePermission(
            "special:notification_listener",
            "Enable Notification Access for AndroidCode to quick-reply to messaging notifications.",
        )
        val key = args.optString("notification_key", "").trim()
        val text = args.optString("reply_text", "").trim()
        if (key.isEmpty() || text.isEmpty()) {
            throw IllegalArgumentException("notification_key and reply_text are required")
        }
        return AgentNotificationListener.replyToNotification(context, key, text).getOrThrow()
    }

    private fun mediaStatus(): String {
        requirePermission(
            "special:notification_listener",
            "Enable Notification Access so AndroidCode can inspect active media players.",
        )
        return AgentNotificationListener.mediaStatusJson(context)
    }

    private fun mediaControl(args: JSONObject): String {
        requirePermission(
            "special:notification_listener",
            "Enable Notification Access so AndroidCode can control playback.",
        )
        val action = args.optString("action", "play_pause")
        return AgentNotificationListener.controlMedia(context, action).getOrThrow()
    }

    private fun openMapDirections(args: JSONObject): String {
        val dest = args.optString("destination", "").trim()
        if (dest.isEmpty()) throw IllegalArgumentException("destination is required")
        val modeCode = when (args.optString("mode", "driving").lowercase()) {
            "walking" -> "w"
            "bicycling" -> "b"
            "two_wheeler" -> "l"
            else -> "d"
        }
        val navUri = Uri.parse("google.navigation:q=${Uri.encode(dest)}&mode=$modeCode")
        val navIntent = Intent(Intent.ACTION_VIEW, navUri).apply {
            setPackage("com.google.android.apps.maps")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(navIntent) }.onFailure {
            val fallback = Intent(
                Intent.ACTION_VIEW,
                Uri.parse("https://www.google.com/maps/dir/?api=1&destination=${Uri.encode(dest)}"),
            ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(fallback)
        }
        return JSONObject()
            .put("openedNavigation", true)
            .put("destination", dest)
            .put("mode", modeCode)
            .toString()
    }

    private fun openYouTubeSearch(args: JSONObject): String {
        val query = args.optString("query", "").trim()
        val autoPlay = args.optBoolean("auto_play", true)
        if (query.isEmpty()) {
            // Bare "open YouTube" with no search query: launch YouTube home directly
            val homeIntent = context.packageManager
                .getLaunchIntentForPackage("com.google.android.youtube")
                ?.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                ?: Intent(Intent.ACTION_VIEW, Uri.parse("https://www.youtube.com"))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(homeIntent)
            return JSONObject()
                .put("openedYouTube", true)
                .put("query", "")
                .put("launchMode", "app_home")
                .toString()
        }

        // 1. Auto-play search intent directly inside native YouTube app (starts playback automatically)
        if (autoPlay) {
            val playIntent = Intent(MediaStore.INTENT_ACTION_MEDIA_PLAY_FROM_SEARCH).apply {
                setPackage("com.google.android.youtube")
                putExtra(SearchManager.QUERY, query)
                putExtra(MediaStore.EXTRA_MEDIA_FOCUS, "vnd.android.cursor.item/*")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (runCatching { context.startActivity(playIntent) }.isSuccess) {
                return JSONObject()
                    .put("openedYouTube", true)
                    .put("query", query)
                    .put("autoPlay", true)
                    .put("launchMode", "media_play_from_search")
                    .toString()
            }
        }

        // 2. Native YouTube app search screen
        val appSearchIntent = Intent(Intent.ACTION_SEARCH).apply {
            setPackage("com.google.android.youtube")
            putExtra("query", query)
            putExtra(SearchManager.QUERY, query)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        if (runCatching { context.startActivity(appSearchIntent) }.isSuccess) {
            return JSONObject()
                .put("openedYouTube", true)
                .put("query", query)
                .put("autoPlay", false)
                .put("launchMode", "youtube_search")
                .toString()
        }

        // 3. Fallback to YouTube web URL (still routes to YouTube app if registered as App Link)
        val url = "https://www.youtube.com/results?search_query=${Uri.encode(query)}"
        val webIntent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(webIntent)
        return JSONObject()
            .put("openedYouTube", true)
            .put("query", query)
            .put("url", url)
            .put("launchMode", "web_fallback")
            .toString()
    }

    private fun openInstalledApp(args: JSONObject): String {
        val rawName = args.optString("app_name", "").trim()
        val explicitPkg = args.optString("package_name", "").trim()
        val url = args.optString("url", "").trim()
        val query = args.optString("query", "").trim()
        val lower = rawName.lowercase()

        // Fast-path specialized deep links when query is supplied for media/search apps
        if (query.isNotEmpty()) {
            if (lower.contains("youtube")) {
                return openYouTubeSearch(JSONObject().put("query", query).put("auto_play", true))
            }
            if (lower.contains("spotify")) {
                return openSpotifySearch(JSONObject().put("query", query))
            }
            if (lower.contains("tiktok")) {
                return openTikTok(JSONObject().put("query_or_handle", query))
            }
            if (lower.contains("map") || lower.contains("bản đồ")) {
                return openMap(JSONObject().put("query", query))
            }
        }

        // System Settings direct shortcut
        if (lower == "settings" || lower == "cài đặt" || lower == "android settings") {
            val settingsIntent = Intent(Settings.ACTION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(settingsIntent)
            return JSONObject()
                .put("openedApp", true)
                .put("appName", "Settings")
                .put("packageName", "com.android.settings")
                .toString()
        }

        val knownPackages = mapOf(
            "youtube" to listOf("com.google.android.youtube"),
            "youtube music" to listOf("com.google.android.apps.youtube.music"),
            "yt music" to listOf("com.google.android.apps.youtube.music"),
            "spotify" to listOf("com.spotify.music"),
            "tiktok" to listOf("com.ss.android.ugc.trill", "com.zhiliaoapp.musically"),
            "facebook" to listOf("com.facebook.katana"),
            "messenger" to listOf("com.facebook.orca"),
            "instagram" to listOf("com.instagram.android"),
            "zalo" to listOf("com.zing.zalo"),
            "telegram" to listOf("org.telegram.messenger", "org.telegram.messenger.web"),
            "whatsapp" to listOf("com.whatsapp", "com.whatsapp.w4b"),
            "chrome" to listOf("com.android.chrome"),
            "gmail" to listOf("com.google.android.gm"),
            "maps" to listOf("com.google.android.apps.maps"),
            "google maps" to listOf("com.google.android.apps.maps"),
            "bản đồ" to listOf("com.google.android.apps.maps"),
            "calendar" to listOf("com.google.android.calendar"),
            "lịch" to listOf("com.google.android.calendar"),
            "clock" to listOf("com.google.android.deskclock", "com.android.deskclock"),
            "đồng hồ" to listOf("com.google.android.deskclock", "com.android.deskclock"),
            "camera" to listOf("com.android.camera", "com.google.android.GoogleCamera"),
            "calculator" to listOf("com.google.android.calculator", "com.android.calculator2"),
            "play store" to listOf("com.android.vending"),
            "google drive" to listOf("com.google.android.apps.docs"),
            "drive" to listOf("com.google.android.apps.docs"),
            "docs" to listOf("com.google.android.apps.docs.editors.docs"),
            "sheets" to listOf("com.google.android.apps.docs.editors.sheets"),
            "notion" to listOf("notion.id"),
            "slack" to listOf("com.Slack"),
            "github" to listOf("com.github.android"),
            "x" to listOf("com.twitter.android"),
            "twitter" to listOf("com.twitter.android"),
            "discord" to listOf("com.discord"),
            "shopee" to listOf("com.shopee.vn", "com.shopee.app"),
            "grab" to listOf("com.grabtaxi.passenger"),
            "threads" to listOf("com.instagram.barcelona"),
        )

        val pm = context.packageManager
        var resolvedPkg: String? = null
        var resolvedLabel: String = rawName.ifEmpty { explicitPkg }

        if (explicitPkg.isNotEmpty() && pm.getLaunchIntentForPackage(explicitPkg) != null) {
            resolvedPkg = explicitPkg
        } else if (lower.isNotEmpty()) {
            val candidates = knownPackages[lower]
                ?: knownPackages.entries.firstOrNull { (k, _) -> lower.contains(k) }?.value
                ?: emptyList()
            for (pkg in candidates) {
                if (pm.getLaunchIntentForPackage(pkg) != null) {
                    resolvedPkg = pkg
                    break
                }
            }
            // Dynamic scan across all launchable Android apps by label if not in alias map
            if (resolvedPkg == null) {
                val mainIntent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
                val activities = runCatching { pm.queryIntentActivities(mainIntent, 0) }.getOrDefault(emptyList())
                val matched = activities.firstOrNull { ri ->
                    val label = ri.loadLabel(pm)?.toString()?.lowercase().orEmpty()
                    label == lower || label.contains(lower) || lower.contains(label)
                }
                if (matched != null) {
                    resolvedPkg = matched.activityInfo.packageName
                    resolvedLabel = matched.loadLabel(pm)?.toString() ?: resolvedLabel
                }
            }
        }

        if (url.startsWith("http://") || url.startsWith("https://")) {
            val viewIntent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
                if (!resolvedPkg.isNullOrBlank()) setPackage(resolvedPkg)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            runCatching { context.startActivity(viewIntent) }.onFailure {
                context.startActivity(
                    Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                )
            }
            return JSONObject()
                .put("openedApp", true)
                .put("appName", resolvedLabel)
                .put("packageName", resolvedPkg ?: "")
                .put("url", url)
                .toString()
        }

        if (resolvedPkg != null) {
            val launchIntent = pm.getLaunchIntentForPackage(resolvedPkg)
                ?.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                ?: throw IllegalStateException("Cannot launch package '$resolvedPkg'")
            context.startActivity(launchIntent)
            return JSONObject()
                .put("openedApp", true)
                .put("appName", resolvedLabel)
                .put("packageName", resolvedPkg)
                .toString()
        }

        throw IllegalStateException("App '${rawName.ifEmpty { explicitPkg }}' is not installed on this device.")
    }

    private fun openExternalUrl(args: JSONObject): String {
        val url = args.optString("url", "").trim()
        if (!url.startsWith("http://") && !url.startsWith("https://")) {
            throw IllegalArgumentException("url must start with http:// or https://")
        }
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject().put("openedExternalBrowser", true).put("url", url).toString()
    }

    private fun openYouTubeVideo(args: JSONObject): String {
        val raw = args.optString("url_or_id", "").trim()
        if (raw.isEmpty()) throw IllegalArgumentException("url_or_id is required")
        val url = if (raw.startsWith("http://") || raw.startsWith("https://")) {
            raw
        } else {
            "https://www.youtube.com/watch?v=${Uri.encode(raw)}"
        }
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject().put("opened", true).put("url", url).toString()
    }

    private fun openPhoneDialer(args: JSONObject): String {
        val phone = args.optString("phone", "").trim()
        if (phone.isEmpty()) throw IllegalArgumentException("phone is required")
        val intent = Intent(Intent.ACTION_DIAL, Uri.parse("tel:${Uri.encode(phone)}")).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject().put("openedDialer", true).put("phone", phone).toString()
    }

    private fun readClipboardSafe(): String {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            ?: return JSONObject().put("hasText", false).put("text", "").toString()
        val raw = runCatching {
            if (!cm.hasPrimaryClip()) "" else cm.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
        }.getOrDefault("")
        if (raw.isBlank()) {
            return JSONObject().put("hasText", false).put("text", "").toString()
        }
        val lower = raw.lowercase()
        val looksLikeSecret = OtpFilter.containsOtpOrSecurityCode("clipboard", raw) ||
            Regex("\\b(?:\\d[ -]*?){13,19}\\b").containsMatchIn(raw) ||
            lower.contains("sk-ant-") ||
            lower.contains("sk-proj-") ||
            lower.contains("ghp_") ||
            lower.contains("bearer ") ||
            lower.contains("-----begin ")
        if (looksLikeSecret) {
            return JSONObject()
                .put("hasText", true)
                .put("redacted", true)
                .put("reason", "Clipboard contains sensitive OTP, payment card, or secret token — blocked by AndroidCode security policy.")
                .put("text", "")
                .toString()
        }
        val trimmed = if (raw.length > 4000) raw.take(4000) + "…" else raw
        return JSONObject()
            .put("hasText", true)
            .put("redacted", false)
            .put("length", raw.length)
            .put("text", trimmed)
            .toString()
    }

    private fun writeClipboard(args: JSONObject): String {
        val label = args.optString("label", "AndroidCode")
        val text = args.optString("text", "")
        if (text.isEmpty()) throw IllegalArgumentException("text is required")
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText(label, text))
        return JSONObject().put("copied", true).put("length", text.length).toString()
    }

    private fun deviceStatus(): String {
        val batteryIntent = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        val level = batteryIntent?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: -1
        val scale = batteryIntent?.getIntExtra(BatteryManager.EXTRA_SCALE, 100)?.coerceAtLeast(1) ?: 100
        val batteryPct = if (level >= 0) (level * 100) / scale else -1
        val status = batteryIntent?.getIntExtra(BatteryManager.EXTRA_STATUS, -1) ?: -1
        val isCharging = status == BatteryManager.BATTERY_STATUS_CHARGING ||
            status == BatteryManager.BATTERY_STATUS_FULL

        val conn = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
        val networkType = runCatching {
            val caps = conn?.getNetworkCapabilities(conn.activeNetwork)
            when {
                caps == null -> "offline"
                caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
                caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "cellular"
                caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "ethernet"
                caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) -> "vpn"
                else -> "connected"
            }
        }.getOrDefault("unknown")

        val stat = runCatching { StatFs(Environment.getDataDirectory().path) }.getOrNull()
        val availMb = stat?.let { (it.availableBlocksLong * it.blockSizeLong) / (1024L * 1024L) } ?: -1L
        val totalMb = stat?.let { (it.blockCountLong * it.blockSizeLong) / (1024L * 1024L) } ?: -1L

        val audio = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        val mediaVol = audio?.getStreamVolume(AudioManager.STREAM_MUSIC) ?: -1
        val mediaMax = audio?.getStreamMaxVolume(AudioManager.STREAM_MUSIC)?.coerceAtLeast(1) ?: 1

        return JSONObject()
            .put("model", "${Build.MANUFACTURER} ${Build.MODEL}")
            .put("androidSdk", Build.VERSION.SDK_INT)
            .put("androidRelease", Build.VERSION.RELEASE)
            .put("batteryPercent", batteryPct)
            .put("isCharging", isCharging)
            .put("network", networkType)
            .put("storageAvailableMb", availMb)
            .put("storageTotalMb", totalMb)
            .put("mediaVolumePercent", if (mediaVol >= 0) (mediaVol * 100) / mediaMax else -1)
            .toString()
    }

    private fun listAppNotifications(packagePrefix: String, args: JSONObject): String {
        requirePermission(
            "special:notification_listener",
            "Enable Notification Access for AndroidCode in System Settings to read and quick-reply messages (OTPs strictly blocked).",
        )
        val limit = args.optInt("limit", 15).coerceIn(1, 30)
        return AgentNotificationListener.listRecentJson(packagePrefix, limit)
    }

    private fun openWhatsAppChat(args: JSONObject): String {
        val rawPhone = args.optString("phone", "").filter { it.isDigit() }
        val text = args.optString("text", "")
        if (rawPhone.isEmpty()) throw IllegalArgumentException("phone is required")
        val url = if (text.isNotBlank()) {
            "https://wa.me/$rawPhone?text=${Uri.encode(text)}"
        } else {
            "https://wa.me/$rawPhone"
        }
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject().put("openedWhatsApp", true).put("phone", rawPhone).toString()
    }

    private fun openZaloChat(args: JSONObject): String {
        val handle = args.optString("phone_or_handle", "").trim()
        if (handle.isEmpty()) throw IllegalArgumentException("phone_or_handle is required")
        val url = "https://zalo.me/${Uri.encode(handle)}"
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject().put("openedZalo", true).put("target", handle).toString()
    }

    private fun openTikTok(args: JSONObject): String {
        val q = args.optString("query_or_handle", "").trim()
        if (q.isEmpty()) throw IllegalArgumentException("query_or_handle is required")
        val url = if (q.startsWith("@")) {
            "https://www.tiktok.com/$q"
        } else {
            "https://www.tiktok.com/search?q=${Uri.encode(q)}"
        }
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return JSONObject().put("openedTikTok", true).put("url", url).toString()
    }

    private fun openSpotifySearch(args: JSONObject): String {
        val query = args.optString("query", "").trim()
        if (query.isEmpty()) throw IllegalArgumentException("query is required")
        val appIntent = Intent(Intent.ACTION_VIEW, Uri.parse("spotify:search:${Uri.encode(query)}")).apply {
            setPackage("com.spotify.music")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(appIntent) }.onFailure {
            val webIntent = Intent(
                Intent.ACTION_VIEW,
                Uri.parse("https://open.spotify.com/search/${Uri.encode(query)}"),
            ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(webIntent)
        }
        return JSONObject().put("openedSpotify", true).put("query", query).toString()
    }

    private fun okJson(dataJson: String): String =
        JSONObject().put("ok", true).put("data", dataJson).toString()

    private fun errJson(kind: String, permission: String?, message: String): String {
        val obj = JSONObject()
            .put("ok", false)
            .put("kind", kind)
            .put("message", message)
        if (!permission.isNullOrBlank()) obj.put("permission", permission)
        return obj.toString()
    }

    class MissingPermissionException(val permission: String, message: String) : Exception(message)
}
