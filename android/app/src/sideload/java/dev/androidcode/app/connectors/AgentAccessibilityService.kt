package dev.androidcode.app.connectors

import android.accessibilityservice.AccessibilityService
import android.os.Bundle
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList

/**
 * Sideload-only semantic UI automation service (`android.ui.snapshot`, `click`, `type`, `scroll`, `back`).
 *
 * Security invariants:
 * - Hard-blocks all banking, e-wallet, authenticator, password manager, and system settings apps
 *   via [OtpFilter.isHardDeniedPackage] (cannot be overridden).
 * - Never exposes raw screen text from denied packages.
 */
class AgentAccessibilityService : AccessibilityService() {

    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        // Zero background scraping unless the user explicitly started Teach-a-Task recording!
        if (!recordingActive || event == null) return
        val pkg = event.packageName?.toString().orEmpty()
        if (pkg.isEmpty() || OtpFilter.isHardDeniedPackage(pkg)) return
        val src = event.source
        if (event.isPassword || src?.isPassword == true) return
        val actionKind = when (event.eventType) {
            AccessibilityEvent.TYPE_VIEW_CLICKED -> "click"
            AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED -> "type"
            AccessibilityEvent.TYPE_VIEW_SCROLLED -> "scroll"
            else -> return
        }
        if (recordedSteps.size >= MAX_RECORDED_STEPS) return
        val targetText = (
            src?.text?.toString()?.trim()
                ?: src?.contentDescription?.toString()?.trim()
                ?: event.contentDescription?.toString()?.trim()
                ?: event.text?.firstOrNull()?.toString()?.trim()
                ?: ""
            ).take(80)
        val valueText = if (actionKind == "type") {
            event.text?.joinToString(" ")?.trim().orEmpty().take(80)
        } else {
            ""
        }
        // Skip recording OTP-like values even on non-denied apps
        if (OtpFilter.containsOtpOrSecurityCode(targetText, valueText)) return
        recordedSteps.add(
            JSONObject()
                .put("action", actionKind)
                .put("packageName", pkg)
                .put("targetText", targetText)
                .put("value", valueText)
                .put("tsMs", System.currentTimeMillis()),
        )
    }

    fun startRecording(): String {
        recordedSteps.clear()
        recordingActive = true
        return JSONObject()
            .put("ok", true)
            .put("recording", true)
            .put("message", "Recording started (banking, wallets & password fields are hard-excluded).")
            .toString()
    }

    fun stopRecording(): String {
        recordingActive = false
        val arr = JSONArray()
        for (step in recordedSteps) {
            arr.put(step)
        }
        val count = arr.length()
        recordedSteps.clear()
        return JSONObject()
            .put("ok", true)
            .put("recording", false)
            .put("stepCount", count)
            .put("steps", arr)
            .toString()
    }

    override fun onInterrupt() = Unit

    override fun onDestroy() {
        if (instance === this) {
            instance = null
        }
        cachedNodes.clear()
        super.onDestroy()
    }

    /**
     * Resolves the foreground application window to inspect. When AndroidCode's own Floating Popup
     * has focus (`rootInActiveWindow.packageName == packageName`), scans interactive application
     * windows (`flagRetrieveInteractiveWindows`) to target the topmost app underneath the popup so
     * Point & Chat inspects Chrome/Zalo AND still hard-blocks banking/wallet apps underneath!
     */
    private fun resolveTargetWindowRoot(skipSelfPackage: Boolean = true): AccessibilityNodeInfo? {
        val active = rootInActiveWindow
        val activePkg = active?.packageName?.toString().orEmpty()
        if (active != null && (!skipSelfPackage || (activePkg.isNotEmpty() && activePkg != packageName))) {
            return active
        }
        val underlying = runCatching {
            windows
                .asSequence()
                .filter { it.type == AccessibilityWindowInfo.TYPE_APPLICATION }
                .sortedByDescending { it.layer }
                .mapNotNull { it.root }
                .firstOrNull { r ->
                    val p = r.packageName?.toString().orEmpty()
                    p.isNotEmpty() && (!skipSelfPackage || p != packageName)
                }
        }.getOrNull()
        return underlying ?: active
    }

    fun captureSemanticSnapshot(): String {
        val root = resolveTargetWindowRoot(skipSelfPackage = true)
            ?: throw IllegalStateException("No active foreground window available")
        val pkg = root.packageName?.toString().orEmpty()
        if (OtpFilter.isHardDeniedPackage(pkg)) {
            throw SecurityException("Blocked: AndroidCode strictly forbids UI automation on sensitive app '$pkg'")
        }
        cachedNodes.clear()
        val nodes = JSONArray()
        var counter = 0
        fun walk(node: AccessibilityNodeInfo?, depth: Int) {
            if (node == null || depth > 14 || nodes.length() >= 80) return
            // Hard-block password inputs & their descendants on ANY app (Chrome, Gmail, SMS, etc.)
            if (node.isPassword) return
            val rawText = node.text?.toString()?.trim().orEmpty()
            val rawDesc = node.contentDescription?.toString()?.trim().orEmpty()
            val sanitized = OtpFilter.sanitizeUiNodeText(
                isPassword = false,
                text = rawText,
                contentDesc = rawDesc,
            )
            if (sanitized != null) {
                val (text, desc) = sanitized
                val clickable = node.isClickable
                val editable = node.isEditable
                val scrollable = node.isScrollable
                if (text.isNotEmpty() || desc.isNotEmpty() || clickable || editable || scrollable) {
                    counter++
                    val nid = "n$counter"
                    cachedNodes[nid] = node
                    nodes.put(
                        JSONObject()
                            .put("id", nid)
                            .put("class", node.className?.toString()?.substringAfterLast('.').orEmpty())
                            .put("text", text)
                            .put("desc", desc)
                            .put("clickable", clickable)
                            .put("editable", editable)
                            .put("scrollable", scrollable),
                    )
                }
            }
            for (i in 0 until node.childCount) {
                walk(node.getChild(i), depth + 1)
            }
        }
        walk(root, 0)
        return JSONObject()
            .put("packageName", pkg)
            .put("nodeCount", nodes.length())
            .put("nodes", nodes)
            .toString()
    }

    fun clickNode(nodeId: String): String {
        val rootPkg = resolveTargetWindowRoot(skipSelfPackage = true)?.packageName?.toString().orEmpty()
        if (OtpFilter.isHardDeniedPackage(rootPkg)) {
            throw SecurityException("Blocked on sensitive app '$rootPkg'")
        }
        val node = cachedNodes[nodeId]
            ?: throw IllegalStateException("Node '$nodeId' not found; run android.ui.snapshot first")
        if (node.isPassword) {
            throw SecurityException("Blocked: AndroidCode never interacts with password fields")
        }
        val ok = node.performAction(AccessibilityNodeInfo.ACTION_CLICK)
        return JSONObject().put("clicked", ok).put("nodeId", nodeId).toString()
    }

    fun typeIntoNode(nodeId: String, text: String): String {
        val rootPkg = resolveTargetWindowRoot(skipSelfPackage = true)?.packageName?.toString().orEmpty()
        if (OtpFilter.isHardDeniedPackage(rootPkg)) {
            throw SecurityException("Blocked on sensitive app '$rootPkg'")
        }
        val node = cachedNodes[nodeId]
            ?: throw IllegalStateException("Node '$nodeId' not found; run android.ui.snapshot first")
        if (node.isPassword) {
            throw SecurityException("Blocked: AndroidCode never types into password fields")
        }
        val args = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        }
        val ok = node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
        return JSONObject().put("typed", ok).put("nodeId", nodeId).toString()
    }

    fun scrollNode(nodeId: String, direction: String): String {
        val rootPkg = rootInActiveWindow?.packageName?.toString().orEmpty()
        if (OtpFilter.isHardDeniedPackage(rootPkg)) {
            throw SecurityException("Blocked on sensitive app '$rootPkg'")
        }
        val node = cachedNodes[nodeId]
            ?: throw IllegalStateException("Node '$nodeId' not found; run android.ui.snapshot first")
        val action = if (direction.equals("backward", ignoreCase = true)) {
            AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD
        } else {
            AccessibilityNodeInfo.ACTION_SCROLL_FORWARD
        }
        val ok = node.performAction(action)
        return JSONObject().put("scrolled", ok).put("nodeId", nodeId).put("direction", direction).toString()
    }

    fun navigateBack(): String {
        val ok = performGlobalAction(GLOBAL_ACTION_BACK)
        return JSONObject().put("back", ok).toString()
    }

    companion object {
        private const val MAX_RECORDED_STEPS = 60

        @Volatile
        var instance: AgentAccessibilityService? = null
            private set

        @Volatile
        private var recordingActive: Boolean = false

        private val recordedSteps = CopyOnWriteArrayList<JSONObject>()
        private val cachedNodes = ConcurrentHashMap<String, AccessibilityNodeInfo>()
    }
}
