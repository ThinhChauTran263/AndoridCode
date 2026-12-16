package dev.androidcode.app.core

import dev.androidcode.app.connectors.OtpFilter
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.presentation.web.AndroidCodeBridgeHost
import dev.androidcode.app.presentation.web.AndroidCodeJsBridge
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BotsNativeSuperpowersTest {

    @Test
    fun `groups notifications cleanly per Bot key while ignoring non-bot sessions`() {
        val fakeCtx = object : android.content.ContextWrapper(null) {}
        val center = AgentNotificationCenter(fakeCtx)

        assertEquals("androidcode_bot_tro-ly-sang", center.resolveBotNotificationGroup("bot:tro-ly-sang"))
        assertEquals("androidcode_bot_dev_ops_01", center.resolveBotNotificationGroup("BOT:dev/ops 01"))
        assertNull(center.resolveBotNotificationGroup("session-12345"))
        assertNull(center.resolveBotNotificationGroup("bot:   "))
    }

    @Test
    fun `clamps per-bot TTS speechRate safely across AndroidCodeJsBridge`() {
        var lastText: String? = null
        var lastLocale: String? = null
        var lastRate: Float = -1f

        val host = object : AndroidCodeBridgeHost {
            override fun onSelectDirectoryAsync(callbackId: String) = Unit
            override fun onSelectFileAsync(callbackId: String, mimeTypes: Array<String>) = Unit
            override fun onOpenExternal(url: String) = Unit
            override fun onOpenNativeTerminal(workspacePath: String?, initialCommand: String?) = Unit
            override fun onOpenNativePreview(url: String?) = Unit
            override fun onShareFile(filePath: String, mimeType: String?) = Unit
            override fun onImportWorkspaceSaf() = Unit
            override fun onExportWorkspaceSaf(workspacePath: String?) = Unit
            override fun onVoiceInput(callbackId: String, locale: String?) = Unit
            override fun onSpeakText(text: String, locale: String?) {
                lastText = text
                lastLocale = locale
                lastRate = 1.0f
            }
            override fun onSpeakText(text: String, locale: String?, speechRate: Float) {
                lastText = text
                lastLocale = locale
                lastRate = speechRate
            }
            override fun onStopSpeaking() = Unit
            override fun onCopyClipboard(text: String): Boolean = false
            override fun onReadClipboard(): String? = null
            override fun onNotifyReady() = Unit
            override fun onSetTheme(mode: AppThemeMode) = Unit
            override fun getDeviceId(): String = "test-device"
            override fun onShowToast(message: String) = Unit
        }

        val bridge = AndroidCodeJsBridge(host = host, runOnMain = { it() })
        bridge.speakText("Xin chào", "vi-VN", 1.4f)
        assertEquals("Xin chào", lastText)
        assertEquals("vi-VN", lastLocale)
        assertEquals(1.4f, lastRate, 0.001f)

        bridge.speakText("Too fast", "en-US", 9.9f)
        assertEquals(2.0f, lastRate, 0.001f)

        bridge.speakText("Too slow", "vi-VN", 0.05f)
        assertEquals(0.5f, lastRate, 0.001f)

        bridge.speakText("NaN rate", "vi-VN", Float.NaN)
        assertEquals(1.0f, lastRate, 0.001f)
    }

    @Test
    fun `hard-blocks banking packages and OTP codes for Point-and-Chat and Teach-a-Task`() {
        assertTrue(OtpFilter.isHardDeniedPackage("com.vcb.digibank"))
        assertTrue(OtpFilter.isHardDeniedPackage("com.mservice.momotransfer"))
        assertTrue(OtpFilter.isHardDeniedPackage("com.onepassword.android"))
        assertTrue(OtpFilter.containsOtpOrSecurityCode("SmartOTP", "Ma xac thuc cua ban la 482910"))
    }

    @Test
    fun `sanitizes semantic UI snapshot nodes by dropping passwords and OTP codes on non-denied apps`() {
        // P0 S8 regression: password fields on Chrome/Gmail/etc. MUST return null
        assertNull(OtpFilter.sanitizeUiNodeText(isPassword = true, text = "MySuperSecret123!", contentDesc = "Password"))
        // OTP text inside SMS/Chrome/Gmail MUST return null
        assertNull(OtpFilter.sanitizeUiNodeText(isPassword = false, text = "Your verification code is 928371", contentDesc = null))
        assertNull(OtpFilter.sanitizeUiNodeText(isPassword = false, text = "Mã xác thực đăng nhập: 482910", contentDesc = "SMS"))
        // Benign UI text passes cleanly
        val safe = OtpFilter.sanitizeUiNodeText(isPassword = false, text = "Search Google or type URL", contentDesc = "Address bar")
        assertEquals("Search Google or type URL" to "Address bar", safe)
    }
}
