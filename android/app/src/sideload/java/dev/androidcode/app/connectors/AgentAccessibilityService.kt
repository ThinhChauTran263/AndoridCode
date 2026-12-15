package dev.androidcode.app.connectors

import android.accessibilityservice.AccessibilityService
import android.os.Bundle
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap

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
        // On-demand semantic snapshots only; no continuous background scraping.
    }

    override fun onInterrupt() = Unit

    override fun onDestroy() {
        if (instance === this) {
            instance = null
        }
        cachedNodes.clear()
        super.onDestroy()
    }

    fun captureSemanticSnapshot(): String {
        val root = rootInActiveWindow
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
            val text = node.text?.toString()?.trim().orEmpty()
            val desc = node.contentDescription?.toString()?.trim().orEmpty()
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
                        .put("text", text.take(120))
                        .put("desc", desc.take(120))
                        .put("clickable", clickable)
                        .put("editable", editable)
                        .put("scrollable", scrollable),
                )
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
        val rootPkg = rootInActiveWindow?.packageName?.toString().orEmpty()
        if (OtpFilter.isHardDeniedPackage(rootPkg)) {
            throw SecurityException("Blocked on sensitive app '$rootPkg'")
        }
        val node = cachedNodes[nodeId]
            ?: throw IllegalStateException("Node '$nodeId' not found; run android.ui.snapshot first")
        val ok = node.performAction(AccessibilityNodeInfo.ACTION_CLICK)
        return JSONObject().put("clicked", ok).put("nodeId", nodeId).toString()
    }

    fun typeIntoNode(nodeId: String, text: String): String {
        val rootPkg = rootInActiveWindow?.packageName?.toString().orEmpty()
        if (OtpFilter.isHardDeniedPackage(rootPkg)) {
            throw SecurityException("Blocked on sensitive app '$rootPkg'")
        }
        val node = cachedNodes[nodeId]
            ?: throw IllegalStateException("Node '$nodeId' not found; run android.ui.snapshot first")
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
        @Volatile
        var instance: AgentAccessibilityService? = null
            private set

        private val cachedNodes = ConcurrentHashMap<String, AccessibilityNodeInfo>()
    }
}
