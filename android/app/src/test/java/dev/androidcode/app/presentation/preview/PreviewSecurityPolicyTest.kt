package dev.androidcode.app.presentation.preview

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class PreviewSecurityPolicyTest {

    @Test
    fun locksTier0PreviewOriginAndBlocksCrossPortLoopbackAndFileUrls() {
        val origin = "http://127.0.0.1:45123"
        assertTrue(PreviewSecurityPolicy.isLoopbackPreviewOrigin(origin))
        assertEquals(
            PreviewNavigationDecision.ALLOW,
            PreviewSecurityPolicy.evaluateNavigation(origin, "http://127.0.0.1:45123/about?tab=1"),
        )
        assertEquals(
            PreviewNavigationDecision.PROMPT_EXTERNAL_BROWSER,
            PreviewSecurityPolicy.evaluateNavigation(origin, "https://react.dev/reference"),
        )
        // Must NEVER allow Tier 0 preview to navigate to another loopback port (e.g. daemon/ws_bridge).
        assertEquals(
            PreviewNavigationDecision.DENY_UNSAFE,
            PreviewSecurityPolicy.evaluateNavigation(origin, "http://127.0.0.1:9999/local-preview/secret"),
        )
        assertEquals(
            PreviewNavigationDecision.DENY_UNSAFE,
            PreviewSecurityPolicy.evaluateNavigation(origin, "file:///etc/hosts"),
        )
        assertEquals(
            PreviewNavigationDecision.DENY_UNSAFE,
            PreviewSecurityPolicy.evaluateNavigation(origin, "javascript:alert(1)"),
        )
    }

    @Test
    fun networkSecurityConfigAllowsCleartextOnlyForLoopback() {
        val candidates = listOf(
            File("src/main/res/xml/network_security_config.xml"),
            File("app/src/main/res/xml/network_security_config.xml"),
        )
        val xmlFile = candidates.firstOrNull { it.isFile }
            ?: error("network_security_config.xml not found in ${File(".").absolutePath}")
        val xml = xmlFile.readText()
        assertTrue(
            "base-config must disallow cleartext by default",
            xml.contains("""cleartextTrafficPermitted="false""""),
        )
        assertTrue(
            "domain-config must permit cleartext for 127.0.0.1",
            xml.contains("""cleartextTrafficPermitted="true"""") && xml.contains(">127.0.0.1<"),
        )
        assertFalse(
            "must not allow cleartext for wildcard domains",
            xml.contains("""includeSubdomains="true""""),
        )
    }
}
