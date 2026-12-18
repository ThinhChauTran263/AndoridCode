package dev.androidcode.app.connectors

import android.content.Context
import android.provider.Settings
import org.json.JSONObject

object AccessibilityConnectorBridge {
    fun isEnabled(context: Context): Boolean {
        if (AgentAccessibilityService.instance != null) return true
        val enabled = Settings.Secure.getString(
            context.contentResolver,
            Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES,
        ).orEmpty()
        return enabled.contains(context.packageName)
    }

    fun invoke(context: Context, toolName: String, args: JSONObject): String {
        val svc = AgentAccessibilityService.instance
            ?: throw DeviceConnectorHost.MissingPermissionException(
                "special:accessibility",
                "Enable AndroidCode Accessibility Service in System Settings (Sideload build).",
            )
        return when (toolName) {
            "android.ui.snapshot" -> svc.captureSemanticSnapshot()
            "android.ui.click" -> svc.clickNode(args.optString("node_id", ""))
            "android.ui.type" -> svc.typeIntoNode(args.optString("node_id", ""), args.optString("text", ""))
            "android.ui.scroll" -> svc.scrollNode(args.optString("node_id", ""), args.optString("direction", "forward"))
            "android.ui.back" -> svc.navigateBack()
            "android.ui.record_start" -> svc.startRecording()
            "android.ui.record_stop" -> svc.stopRecording()
            else -> throw IllegalArgumentException("Unsupported UI tool '$toolName'")
        }
    }
}
