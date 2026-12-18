package dev.androidcode.app.presentation.web

import android.content.SharedPreferences
import dev.androidcode.app.core.CoreNativeBridge
import dev.androidcode.app.core.CoreProcessManager
import dev.androidcode.app.core.WsBridgeEndpoint
import dev.androidcode.app.data.preferences.AppPreferences
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.data.preferences.UiShellMode
import dev.androidcode.app.domain.security.SecretMasker
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket

class ZCodeWebViewShellTest {

    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun `validates external urls and app asset ui urls strictly`() {
        assertTrue(AndroidCodeBridgeSecurity.isSafeExternalUrl("https://docs.example.com/guide?a=1"))
        assertTrue(AndroidCodeBridgeSecurity.isSafeExternalUrl("http://localhost:5173/preview"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl("javascript:alert(1)"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl("file:///etc/passwd"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl("content://com.android.contacts/data"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl("intent://scan/#Intent;end"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl("data:text/html,<script>alert(1)</script>"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl("https://evil.com/\nheader"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl("undefined"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl("null"))
        assertFalse(AndroidCodeBridgeSecurity.isSafeExternalUrl(""))

        assertTrue(
            AndroidCodeBridgeSecurity.isAppAssetUiUrl(
                "https://appassets.androidplatform.net/ui/index.html?wsPort=3030&wsToken=abc",
            ),
        )
        assertFalse(
            AndroidCodeBridgeSecurity.isAppAssetUiUrl(
                "http://appassets.androidplatform.net/ui/index.html",
            ),
        )
        assertFalse(
            AndroidCodeBridgeSecurity.isAppAssetUiUrl(
                "https://evil.example.com/ui/index.html",
            ),
        )
        assertFalse(
            AndroidCodeBridgeSecurity.isAppAssetUiUrl(
                "https://appassets.androidplatform.net/private/secret.txt",
            ),
        )
    }

    @Test
    fun `jails shareable files and export directories strictly inside allowed workspace roots`() {
        val workspacesRoot = tempFolder.newFolder("workspaces")
        val siblingRoot = tempFolder.newFolder("workspaces-evil")
        val projectDir = File(workspacesRoot, "demo-app").apply { mkdirs() }
        val allowedFile = File(projectDir, "report.pdf").apply { writeText("pdf-data") }
        val outsideFile = File(siblingRoot, "secret.txt").apply { writeText("top-secret") }

        val resolvedFile = AndroidCodeBridgeSecurity.resolveShareableFile(
            allowedFile.absolutePath,
            listOf(workspacesRoot),
        )
        assertEquals(allowedFile.canonicalFile, resolvedFile)

        // Relative resolution inside root works cleanly
        val resolvedRelative = AndroidCodeBridgeSecurity.resolveShareableFile(
            "demo-app/report.pdf",
            listOf(workspacesRoot),
        )
        assertEquals(allowedFile.canonicalFile, resolvedRelative)

        // Path traversal, sibling prefix attack, null bytes, and directories rejected
        assertNull(
            AndroidCodeBridgeSecurity.resolveShareableFile(
                "${projectDir.absolutePath}/../../workspaces-evil/secret.txt",
                listOf(workspacesRoot),
            ),
        )
        assertNull(
            AndroidCodeBridgeSecurity.resolveShareableFile(
                outsideFile.absolutePath,
                listOf(workspacesRoot),
            ),
        )
        assertNull(
            AndroidCodeBridgeSecurity.resolveShareableFile(
                "${allowedFile.absolutePath}\u0000.txt",
                listOf(workspacesRoot),
            ),
        )
        assertNull(
            AndroidCodeBridgeSecurity.resolveShareableFile(
                projectDir.absolutePath,
                listOf(workspacesRoot),
            ),
        )

        // Export workspace directory validation
        assertEquals(
            projectDir.canonicalFile,
            AndroidCodeBridgeSecurity.resolveExportWorkspaceDir(projectDir.absolutePath, listOf(workspacesRoot)),
        )
        assertNull(
            AndroidCodeBridgeSecurity.resolveExportWorkspaceDir(siblingRoot.absolutePath, listOf(workspacesRoot)),
        )
    }

    @Test
    fun `serializes boot json safely and formats webview asset loader uri accurately`() {
        val boot = WebShellBootConfig(
            wsPort = 41234,
            wsToken = "tok+1/2=3&x",
            wsHost = "127.0.0.1",
            workspace = "/data/user/0/dev.androidcode.app/files/home/projects/my app",
            theme = "dark",
            locale = "vi-VN",
            safeAreaTopPx = 32,
            safeAreaBottomPx = 24,
            appVersion = "0.1.0-mvp",
            deviceId = "androidcode-dev-\"<script>\"",
        )

        val uri = ZCodeWebShellContract.buildEntryUrl(boot)
        assertTrue(uri.startsWith("https://appassets.androidplatform.net/ui/index.html?"))
        assertTrue(uri.contains("wsPort=41234"))
        assertTrue(uri.contains("wsToken=tok%2B1%2F2%3D3%26x"))
        assertTrue(uri.contains("workspace=%2Fdata%2Fuser%2F0%2Fdev.androidcode.app%2Ffiles%2Fhome%2Fprojects%2Fmy%20app"))
        assertTrue(uri.contains("theme=dark"))
        assertTrue(uri.contains("locale=vi-VN"))

        val json = ZCodeWebShellContract.buildBootJson(boot)
        assertTrue(json.contains("\"wsPort\":41234"))
        assertTrue(json.contains("\"wsHost\":\"127.0.0.1\""))
        assertTrue(json.contains("\"safeAreaTopPx\":32"))
        assertTrue(json.contains("\"safeAreaBottomPx\":24"))
        assertFalse("Raw HTML tags must be escaped in boot JSON", json.contains("<script>"))
        assertTrue(json.contains("\\u003Cscript\\u003E"))

        val injectScript = ZCodeWebShellContract.buildBootInjectionScript(boot)
        assertTrue(injectScript.contains("window.__ANDROIDCODE_BOOT__="))
        assertTrue(injectScript.contains("--ac-safe-top-boot','32px'"))
        assertTrue(injectScript.contains("--ac-safe-bottom-boot','24px'"))

        val cbScript = ZCodeWebShellContract.buildResolveCallbackScript("ac_cb_1", "/workspace/a.kt", null)
        assertTrue(cbScript.contains("window.__androidCodeResolveCallback(\"ac_cb_1\",\"/workspace/a.kt\",undefined)"))

        val errScript = ZCodeWebShellContract.buildResolveCallbackScript("ac_cb_2", null, "Permission denied")
        assertTrue(errScript.contains("window.__androidCodeResolveCallback(\"ac_cb_2\",null,\"Permission denied\")"))

        val insetsScript = ZCodeWebShellContract.buildUpdateInsetsScript(28, 16, 310)
        assertTrue(insetsScript.contains("{topPx:28,bottomPx:16,imeBottomPx:310}"))

        assertEquals(0, ZCodeWebShellContract.computeWebViewImeOverlapCssPx(0, 72, 3.0f))
        assertEquals(0, ZCodeWebShellContract.computeWebViewImeOverlapCssPx(60, 72, 3.0f))
        assertEquals(276, ZCodeWebShellContract.computeWebViewImeOverlapCssPx(900, 72, 3.0f))
        assertEquals(
            "window.__androidCodeSetIme&&window.__androidCodeSetIme(276)",
            ZCodeWebShellContract.buildSetImeScript(276),
        )
        assertEquals(
            "window.__androidCodeSetIme&&window.__androidCodeSetIme(0)",
            ZCodeWebShellContract.buildSetImeScript(-12),
        )
        assertEquals(250L, ZCodeWebShellContract.normalizeImeAnimationDurationMs(0L))
        assertEquals(285L, ZCodeWebShellContract.normalizeImeAnimationDurationMs(285L))
        assertEquals(250L, ZCodeWebShellContract.normalizeImeAnimationDurationMs(900L))
        assertTrue(ZCodeWebShellContract.buildImeAnimateScript(276, 285L).contains("__androidCodeImeAnimate(276,285)"))
        assertTrue(ZCodeWebShellContract.buildImeAnimateScript(-5, 0L).contains("__androidCodeImeAnimate(0,250)"))
        assertTrue(ZCodeWebShellContract.buildImeCommitScript(276).contains("__androidCodeImeCommit(276)"))
        assertTrue(ZCodeWebShellContract.buildImeCommitScript(-9).contains("__androidCodeImeCommit(0)"))
    }

    @Test
    fun `guesses asset mime types and rejects traversal asset paths`() {
        assertEquals("application/javascript", ZCodeWebShellContract.guessAssetMimeType("assets/index.js", null))
        assertEquals("application/javascript", ZCodeWebShellContract.guessAssetMimeType("assets/worker.mjs", "text/plain"))
        assertEquals("application/wasm", ZCodeWebShellContract.guessAssetMimeType("assets/diff.wasm", null))
        assertEquals("text/css", ZCodeWebShellContract.guessAssetMimeType("assets/index.css", null))
        assertEquals("font/woff2", ZCodeWebShellContract.guessAssetMimeType("assets/inter.woff2", null))
        assertEquals("image/svg+xml", ZCodeWebShellContract.guessAssetMimeType("assets/logo.svg", null))
        assertEquals("application/octet-stream", ZCodeWebShellContract.guessAssetMimeType("pdfjs/cmaps/UniGB-UTF8-H.bcmap", null))

        assertTrue(ZCodeWebShellContract.isSafeAssetRelativePath("assets/index-DIoAoCae.js"))
        assertTrue(ZCodeWebShellContract.isSafeAssetRelativePath("pdfjs/cmaps/KSC-H.bcmap"))
        assertFalse(ZCodeWebShellContract.isSafeAssetRelativePath("../secrets.txt"))
        assertFalse(ZCodeWebShellContract.isSafeAssetRelativePath("assets\\evil.js"))
        assertFalse(ZCodeWebShellContract.isSafeAssetRelativePath("index.html\u0000"))
    }

    @Test
    fun `dispatches all androidcode js bridge contract methods safely`() {
        val host = RecordingBridgeHost()
        val bridge = AndroidCodeJsBridge(host = host, runOnMain = { it() })

        assertNull(bridge.selectDirectory())
        bridge.selectDirectoryAsync("cb_dir_1")
        assertEquals(listOf("cb_dir_1"), host.directoryCallbacks)

        assertNull(bridge.selectFile())
        assertNull(bridge.selectFile(".pdf"))
        bridge.selectFileAsync("cb_file_1")
        bridge.selectFileAsync("cb_file_2", ".pdf,.json,image/*")
        assertEquals("cb_file_1", host.fileCallbacks[0].first)
        assertArrayEquals(arrayOf("*/*"), host.fileCallbacks[0].second)
        assertEquals("cb_file_2", host.fileCallbacks[1].first)
        assertArrayEquals(arrayOf("application/pdf", "application/json", "image/*"), host.fileCallbacks[1].second)

        bridge.openExternal("javascript:alert(1)")
        bridge.openExternal("https://example.com/docs")
        assertEquals(listOf("https://example.com/docs"), host.externalUrls)

        bridge.openNativeTerminal()
        bridge.openNativeTerminal("/workspace/app")
        bridge.openNativeTerminal("/workspace/app", "npm test")
        assertEquals(
            listOf(null to null, "/workspace/app" to null, "/workspace/app" to "npm test"),
            host.terminalCalls,
        )

        bridge.openNativePreview()
        bridge.openNativePreview("http://127.0.0.1:5173")
        assertEquals(listOf(null, "http://127.0.0.1:5173"), host.previewCalls)

        bridge.shareFile("/workspace/app/readme.md")
        bridge.shareFile("/workspace/app/deck.pptx", "application/vnd.ms-powerpoint")
        assertEquals(
            listOf(
                "/workspace/app/readme.md" to null,
                "/workspace/app/deck.pptx" to "application/vnd.ms-powerpoint",
            ),
            host.shareCalls,
        )

        bridge.importWorkspaceSaf()
        bridge.exportWorkspaceSaf()
        bridge.exportWorkspaceSaf("/workspace/app")
        assertEquals(1, host.importSafCount)
        assertEquals(listOf(null, "/workspace/app"), host.exportSafCalls)

        bridge.voiceInput("cb_voice_1")
        bridge.voiceInput("cb_voice_2", "vi-VN")
        assertEquals(listOf("cb_voice_1" to null, "cb_voice_2" to "vi-VN"), host.voiceCalls)

        bridge.speakText("Build passed")
        bridge.speakText("Xin chao", "vi-VN")
        bridge.stopSpeaking()
        assertEquals(listOf("Build passed" to null, "Xin chao" to "vi-VN"), host.speakCalls)
        assertEquals(1, host.stopSpeakingCount)

        assertTrue(bridge.copyClipboard("hello clipboard"))
        assertEquals("hello clipboard", bridge.readClipboard())

        bridge.notifyReady()
        assertEquals(1, host.readyCount)

        bridge.setTheme("zai-light")
        bridge.setTheme("dark")
        bridge.setTheme("invalid-mode")
        assertEquals(listOf(AppThemeMode.LIGHT, AppThemeMode.DARK), host.themes)

        assertEquals("androidcode-test-device", bridge.getDeviceId())

        val leaked = listOf("sk", "ant", "ToastSecretLeak1234567890").joinToString("-")
        bridge.showToast("Failed with $leaked")
        assertFalse(host.toasts.single().contains(leaked))
        assertTrue(host.toasts.single().contains(SecretMasker.REDACTED))

        // Hardware Keystore credential bridge validation & dispatch
        val sampleKey = listOf("test", "key", "value987654321").joinToString("_")
        assertFalse(bridge.putCredentialSecret(null, sampleKey))
        assertFalse(bridge.putCredentialSecret("", sampleKey))
        assertFalse(bridge.putCredentialSecret("../escape", sampleKey))
        assertFalse(bridge.putCredentialSecret("cred_bigmodel", null))
        assertFalse(bridge.putCredentialSecret("cred_bigmodel", ""))
        assertFalse(bridge.putCredentialSecret("cred_bigmodel", "undefined"))
        assertFalse(bridge.putCredentialSecret("cred_bigmodel", "••••••••"))
        assertFalse(bridge.putCredentialSecret("cred_bigmodel", "••••"))
        assertTrue(bridge.putCredentialSecret("cred_bigmodel", sampleKey))
        assertEquals(listOf("cred_bigmodel" to sampleKey), host.savedCredentials)

        assertFalse(bridge.deleteCredentialSecret(null))
        assertFalse(bridge.deleteCredentialSecret(""))
        assertFalse(bridge.deleteCredentialSecret("../escape"))
        assertTrue(bridge.deleteCredentialSecret("cred_bigmodel"))
        assertEquals(listOf("cred_bigmodel"), host.deletedCredentials)
    }

    @Test
    fun `native ws bridge wrappers fail safely without so and serialize loopback descriptors`() {
        assertEquals(0, CoreNativeBridge.safeGetWsBridgePort())
        assertEquals("", CoreNativeBridge.safeGetWsBridgeToken())

        val endpoint = WsBridgeEndpoint(port = 45892, token = "tok-abc_123", host = "127.0.0.1")
        assertTrue(endpoint.isValid)
        val serialized = CoreProcessManager.serializeEndpointJson(endpoint)
        val parsed = CoreProcessManager.parseEndpointJson(serialized)
        assertNotNull(parsed)
        assertEquals(endpoint, parsed)

        // Rejects non-loopback hosts, invalid ports, and blank tokens
        assertNull(CoreProcessManager.parseEndpointJson("{\"host\":\"0.0.0.0\",\"port\":3030,\"token\":\"abc\"}"))
        assertNull(CoreProcessManager.parseEndpointJson("{\"host\":\"127.0.0.1\",\"port\":0,\"token\":\"abc\"}"))
        assertNull(CoreProcessManager.parseEndpointJson("{\"host\":\"127.0.0.1\",\"port\":70000,\"token\":\"abc\"}"))
        assertNull(CoreProcessManager.parseEndpointJson("{\"host\":\"127.0.0.1\",\"port\":3030,\"token\":\"\"}"))
    }

    @Test
    fun `probes loopback ws bridge reachability to reject stale descriptors from dead core processes`() {
        ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { server ->
            val live = WsBridgeEndpoint(port = server.localPort, token = "live-tok-123", host = "127.0.0.1")
            assertTrue(CoreProcessManager.isEndpointReachable(live, timeoutMs = 250))

            val closedPort = server.localPort
            server.close()
            val stale = WsBridgeEndpoint(port = closedPort, token = "stale-tok-123", host = "127.0.0.1")
            assertFalse(CoreProcessManager.isEndpointReachable(stale, timeoutMs = 250))
        }

        val invalid = WsBridgeEndpoint(port = 0, token = "", host = "127.0.0.1")
        assertFalse(CoreProcessManager.isEndpointReachable(invalid, timeoutMs = 100))
    }

    @Test
    fun `keeps web shell host mounted during cold boot and bounds render process crash loops`() {
        assertTrue(ZCodeWebShellContract.shouldRenderWebShellHost(UiShellMode.ZCODE_WEB, assetsAvailable = true))
        assertFalse(ZCodeWebShellContract.shouldRenderWebShellHost(UiShellMode.ZCODE_WEB, assetsAvailable = false))
        assertEquals(UiShellMode.ZCODE_WEB, UiShellMode.fromPref("native_compose"))

        val guard = WebViewCrashLoopGuard(maxAutoRecoveries = 3, windowMs = 60_000L)
        assertTrue(guard.recordCrash(1_000L))
        assertTrue(guard.recordCrash(5_000L))
        assertTrue(guard.recordCrash(10_000L))
        assertEquals(3, guard.recentCrashCount(10_000L))
        // 4th crash within 60s trips the circuit breaker instead of infinite-recreating WebViews
        assertFalse(guard.recordCrash(15_000L))
        assertEquals(4, guard.recentCrashCount(15_000L))

        // After sliding window expires, recovery is allowed again
        assertTrue(guard.recordCrash(80_000L))
        assertEquals(1, guard.recentCrashCount(80_000L))

        // Manual retry reset clears history immediately
        guard.reset()
        assertEquals(0, guard.recentCrashCount(80_000L))
        assertTrue(guard.recordCrash(80_500L))

        // Active endpoint hysteresis requires consecutive probe failures before clearing WebView
        assertFalse(CoreProcessManager.shouldClearActiveEndpointAfterProbeFailure(0))
        assertFalse(CoreProcessManager.shouldClearActiveEndpointAfterProbeFailure(1))
        assertTrue(CoreProcessManager.shouldClearActiveEndpointAfterProbeFailure(2))

        // Host resume liveness script invokes web resume hook safely
        val resumeScript = ZCodeWebShellContract.buildHostResumeScript()
        assertTrue(resumeScript.contains("__androidCodeOnHostResume"))
        assertTrue(resumeScript.contains("return 'ok'"))
    }

    @Test
    fun `app preferences persists shell mode builtin plugins runtime backend and stable device id`() {
        val prefs = AppPreferences(InMemorySharedPreferences())

        // Defaults and legacy native_compose coercion
        assertEquals(UiShellMode.ZCODE_WEB, prefs.getUiShellMode())
        assertEquals(emptySet<String>(), prefs.getDisabledBuiltinPlugins())
        assertEquals("", prefs.getPreferredRuntimeBackend())

        // Persist shell mode (always resolves to ZCODE_WEB)
        prefs.setUiShellMode(UiShellMode.ZCODE_WEB)
        assertEquals(UiShellMode.ZCODE_WEB, prefs.getUiShellMode())

        // Persist disabled builtin plugins
        prefs.setDisabledBuiltinPlugins(setOf("pdf", "presentations"))
        assertEquals(setOf("pdf", "presentations"), prefs.getDisabledBuiltinPlugins())

        // Persist preferred runtime backend
        prefs.setPreferredRuntimeBackend("AVF_KIRI")
        assertEquals("avf_kiri", prefs.getPreferredRuntimeBackend())

        // Stable per-install device ID
        val id1 = prefs.getOrCreateDeviceId()
        val id2 = prefs.getOrCreateDeviceId()
        assertTrue(id1.startsWith("androidcode-"))
        assertEquals(id1, id2)
    }

    @Test
    fun `bridge security resolves workspace files and dirs and builds loopback preview url`() {
        val projectsRoot = tempFolder.newFolder("projects")
        val projDir = File(projectsRoot, "testandroidcode").apply { mkdirs() }
        val htmlFile = File(projDir, "pelican-bicycle.html").apply {
            writeText("<html><body><svg/></body></html>")
        }
        val outsideFile = tempFolder.newFile("secret.txt").apply { writeText("nope") }

        val resolvedFile = AndroidCodeBridgeSecurity.resolveWorkspacePath(htmlFile.absolutePath, listOf(projectsRoot))
        assertEquals(htmlFile.canonicalFile, resolvedFile)

        val resolvedDir = AndroidCodeBridgeSecurity.resolveWorkspacePath(projDir.absolutePath, listOf(projectsRoot))
        assertEquals(projDir.canonicalFile, resolvedDir)

        assertNull(AndroidCodeBridgeSecurity.resolveWorkspacePath(outsideFile.absolutePath, listOf(projectsRoot)))
        assertNull(AndroidCodeBridgeSecurity.resolveWorkspacePath("../secret.txt", listOf(projectsRoot)))

        assertTrue(AndroidCodeBridgeSecurity.isBrowserPreviewableFile(htmlFile))
        assertTrue(AndroidCodeBridgeSecurity.isBrowserPreviewableFile(File(projDir, "scene.svg")))
        assertFalse(AndroidCodeBridgeSecurity.isBrowserPreviewableFile(File(projDir, "main.rs")))

        val previewUrl = AndroidCodeBridgeSecurity.buildLocalPreviewUrl(43210, "tok123", htmlFile)
        assertNotNull(previewUrl)
        assertTrue(previewUrl!!.startsWith("http://127.0.0.1:43210/local-preview/tok123/fs/"))
        assertTrue(previewUrl.endsWith("/pelican-bicycle.html"))
        assertNull(AndroidCodeBridgeSecurity.buildLocalPreviewUrl(0, "tok123", htmlFile))
        assertNull(AndroidCodeBridgeSecurity.buildLocalPreviewUrl(43210, "", htmlFile))
    }

    @Test
    fun `js bridge dispatches openFileInBrowser openLocalFile and openInFileManager separately from shareFile`() {
        val host = RecordingBridgeHost()
        val bridge = AndroidCodeJsBridge(host = host, runOnMain = { it() })

        assertTrue(bridge.openFileInBrowser("/ws/pelican-bicycle.html"))
        assertTrue(bridge.openLocalFile("/ws/report.pdf", "application/pdf"))
        bridge.openInFileManager("/ws")
        bridge.openInFileManagerAsync("cb_fm_1", "/ws/pelican-bicycle.html")
        bridge.syncWorkspaceSaf("/ws")

        assertEquals(listOf("/ws/pelican-bicycle.html"), host.browserFileCalls)
        assertEquals(listOf("/ws/report.pdf" to "application/pdf"), host.localFileCalls)
        assertEquals(
            listOf("/ws" to null, "/ws/pelican-bicycle.html" to "cb_fm_1"),
            host.fileManagerCalls,
        )
        assertEquals(listOf("/ws"), host.syncSafCalls)
        assertTrue("Browser and File Manager actions must never route to Android Share Sheet", host.shareCalls.isEmpty())
    }

    @Test
    fun `preview display title strips loopback token and shows clean filename`() {
        val localUrl =
            "http://127.0.0.1:44793/local-preview/f8dfa17dcc674dc0/fs/data/user/0/dev.androidcode.app/files/home/projects/testandroidcode/pelican-bicycle.html"
        assertEquals("pelican-bicycle.html", dev.androidcode.app.presentation.preview.formatPreviewDisplayTitle(localUrl))
        assertEquals(
            "localhost:5173/dashboard",
            dev.androidcode.app.presentation.preview.formatPreviewDisplayTitle("http://localhost:5173/dashboard/"),
        )
        assertEquals(
            "Browser",
            dev.androidcode.app.presentation.preview.formatPreviewDisplayTitle(""),
        )
    }

    @Test
    fun `in-app browser URL validator and normalizer allow safe web URLs and block dangerous schemes`() {
        // Safe URLs accepted (public HTTPS/HTTP + local loopback preview)
        assertTrue(dev.androidcode.app.presentation.AdeViewModel.isSafeBrowserUrl("https://example.com"))
        assertTrue(dev.androidcode.app.presentation.AdeViewModel.isSafeBrowserUrl("http://localhost:5173/app"))
        assertTrue(dev.androidcode.app.presentation.AdeViewModel.isSafeBrowserUrl("http://127.0.0.1:44793/local-preview/tok/fs/a.html"))

        // Dangerous schemes strictly blocked
        assertFalse(dev.androidcode.app.presentation.AdeViewModel.isSafeBrowserUrl("javascript:alert(1)"))
        assertFalse(dev.androidcode.app.presentation.AdeViewModel.isSafeBrowserUrl("file:///etc/passwd"))
        assertFalse(dev.androidcode.app.presentation.AdeViewModel.isSafeBrowserUrl("content://com.android/secret"))
        assertFalse(dev.androidcode.app.presentation.AdeViewModel.isSafeBrowserUrl("intent://scan/#Intent;end"))
        assertFalse(dev.androidcode.app.presentation.AdeViewModel.isSafeBrowserUrl("data:text/html,<h1>hi</h1>"))

        // Smart normalization for address bar input
        assertEquals("", dev.androidcode.app.presentation.AdeViewModel.normalizeBrowserInput(""))
        assertEquals("", dev.androidcode.app.presentation.AdeViewModel.normalizeBrowserInput("about:blank"))
        assertEquals("https://example.com/docs", dev.androidcode.app.presentation.AdeViewModel.normalizeBrowserInput("example.com/docs"))
        assertEquals("http://localhost:3000", dev.androidcode.app.presentation.AdeViewModel.normalizeBrowserInput("localhost:3000"))
        assertEquals("http://127.0.0.1:8080/api", dev.androidcode.app.presentation.AdeViewModel.normalizeBrowserInput("127.0.0.1:8080/api"))
        assertEquals(
            "https://www.google.com/search?q=pelican+riding+bicycle",
            dev.androidcode.app.presentation.AdeViewModel.normalizeBrowserInput("pelican riding bicycle"),
        )
        assertNull(dev.androidcode.app.presentation.AdeViewModel.normalizeBrowserInput("javascript:alert(1)"))
        assertNull(dev.androidcode.app.presentation.AdeViewModel.normalizeBrowserInput("file:///data/data/secret"))
    }

    @Test
    fun `resolveShareableFile finds relative and bare-slash workspace files inside project subdirs while blocking traversal`() {
        val tempRoot = kotlin.io.path.createTempDirectory("ac-rel-resolve-").toFile()
        try {
            val projectsRoot = File(tempRoot, "projects").apply { mkdirs() }
            val projDir = File(projectsRoot, "testandroidcode").apply { mkdirs() }
            val htmlFile = File(projDir, "pelican-bicycle.html").apply { writeText("<html>ok</html>") }
            val secretFile = File(tempRoot, "secret.txt").apply { writeText("top-secret") }

            val roots = listOf(projectsRoot)
            assertEquals(
                htmlFile.canonicalFile,
                AndroidCodeBridgeSecurity.resolveShareableFile("pelican-bicycle.html", roots),
            )
            assertEquals(
                htmlFile.canonicalFile,
                AndroidCodeBridgeSecurity.resolveShareableFile("/pelican-bicycle.html", roots),
            )
            assertEquals(
                htmlFile.canonicalFile,
                AndroidCodeBridgeSecurity.resolveShareableFile("testandroidcode/pelican-bicycle.html", roots),
            )
            assertNull(AndroidCodeBridgeSecurity.resolveShareableFile("../secret.txt", roots))
            assertNull(AndroidCodeBridgeSecurity.resolveShareableFile("/../secret.txt", roots))
            assertNull(AndroidCodeBridgeSecurity.resolveShareableFile(secretFile.absolutePath, roots))
        } finally {
            tempRoot.deleteRecursively()
        }
    }

    private class RecordingBridgeHost : AndroidCodeBridgeHost {
        val directoryCallbacks = mutableListOf<String>()
        val fileCallbacks = mutableListOf<Pair<String, Array<String>>>()
        val externalUrls = mutableListOf<String>()
        val terminalCalls = mutableListOf<Pair<String?, String?>>()
        val previewCalls = mutableListOf<String?>()
        val browserFileCalls = mutableListOf<String>()
        val localFileCalls = mutableListOf<Pair<String, String?>>()
        val fileManagerCalls = mutableListOf<Pair<String, String?>>()
        val syncSafCalls = mutableListOf<String?>()
        val shareCalls = mutableListOf<Pair<String, String?>>()
        var importSafCount = 0
        val exportSafCalls = mutableListOf<String?>()
        val voiceCalls = mutableListOf<Pair<String, String?>>()
        val speakCalls = mutableListOf<Pair<String, String?>>()
        var stopSpeakingCount = 0
        var clipboardText: String? = null
        var readyCount = 0
        val themes = mutableListOf<AppThemeMode>()
        val toasts = mutableListOf<String>()
        val savedCredentials = mutableListOf<Pair<String, String>>()
        val deletedCredentials = mutableListOf<String>()

        override fun onSelectDirectoryAsync(callbackId: String) {
            directoryCallbacks.add(callbackId)
        }

        override fun onSelectFileAsync(callbackId: String, mimeTypes: Array<String>) {
            fileCallbacks.add(callbackId to mimeTypes)
        }

        override fun onOpenExternal(url: String) {
            externalUrls.add(url)
        }

        override fun onOpenNativeTerminal(workspacePath: String?, initialCommand: String?) {
            terminalCalls.add(workspacePath to initialCommand)
        }

        override fun onOpenNativePreview(url: String?) {
            previewCalls.add(url)
        }

        override fun onOpenFileInBrowser(filePath: String): Boolean {
            browserFileCalls.add(filePath)
            return true
        }

        override fun onOpenLocalFile(filePath: String, mimeType: String?): Boolean {
            localFileCalls.add(filePath to mimeType)
            return true
        }

        override fun onOpenInFileManager(path: String, callbackId: String?) {
            fileManagerCalls.add(path to callbackId)
        }

        override fun onSyncWorkspaceSaf(path: String?) {
            syncSafCalls.add(path)
        }

        override fun onShareFile(filePath: String, mimeType: String?) {
            shareCalls.add(filePath to mimeType)
        }

        override fun onImportWorkspaceSaf() {
            importSafCount++
        }

        override fun onExportWorkspaceSaf(workspacePath: String?) {
            exportSafCalls.add(workspacePath)
        }

        override fun onVoiceInput(callbackId: String, locale: String?) {
            voiceCalls.add(callbackId to locale)
        }

        override fun onSpeakText(text: String, locale: String?) {
            speakCalls.add(text to locale)
        }

        override fun onStopSpeaking() {
            stopSpeakingCount++
        }

        override fun onCopyClipboard(text: String): Boolean {
            clipboardText = text
            return true
        }

        override fun onReadClipboard(): String? = clipboardText

        override fun onNotifyReady() {
            readyCount++
        }

        override fun onSetTheme(mode: AppThemeMode) {
            themes.add(mode)
        }

        override fun getDeviceId(): String = "androidcode-test-device"

        override fun onShowToast(message: String) {
            toasts.add(message)
        }

        override fun onPutCredentialSecret(credentialRef: String, secret: String): Boolean {
            savedCredentials.add(credentialRef to secret)
            return true
        }

        override fun onDeleteCredentialSecret(credentialRef: String): Boolean {
            deletedCredentials.add(credentialRef)
            return true
        }
    }

    private class InMemorySharedPreferences : SharedPreferences {
        private val data = LinkedHashMap<String, Any?>()

        override fun getAll(): MutableMap<String, *> = LinkedHashMap(data)
        override fun getString(key: String?, defValue: String?): String? =
            (data[key] as? String) ?: defValue

        @Suppress("UNCHECKED_CAST")
        override fun getStringSet(key: String?, defValues: MutableSet<String>?): MutableSet<String>? =
            (data[key] as? Set<String>)?.toMutableSet() ?: defValues

        override fun getInt(key: String?, defValue: Int): Int = (data[key] as? Int) ?: defValue
        override fun getLong(key: String?, defValue: Long): Long = (data[key] as? Long) ?: defValue
        override fun getFloat(key: String?, defValue: Float): Float = (data[key] as? Float) ?: defValue
        override fun getBoolean(key: String?, defValue: Boolean): Boolean = (data[key] as? Boolean) ?: defValue
        override fun contains(key: String?): Boolean = data.containsKey(key)
        override fun registerOnSharedPreferenceChangeListener(listener: SharedPreferences.OnSharedPreferenceChangeListener?) = Unit
        override fun unregisterOnSharedPreferenceChangeListener(listener: SharedPreferences.OnSharedPreferenceChangeListener?) = Unit

        override fun edit(): SharedPreferences.Editor = object : SharedPreferences.Editor {
            private val pending = LinkedHashMap<String, Any?>()
            private var clearAll = false

            override fun putString(key: String?, value: String?): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun putStringSet(key: String?, values: MutableSet<String>?): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = values?.toSet()
            }

            override fun putInt(key: String?, value: Int): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun putLong(key: String?, value: Long): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun putFloat(key: String?, value: Float): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun putBoolean(key: String?, value: Boolean): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun remove(key: String?): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = null
            }

            override fun clear(): SharedPreferences.Editor = apply { clearAll = true }

            override fun commit(): Boolean {
                apply()
                return true
            }

            override fun apply() {
                if (clearAll) data.clear()
                for ((k, v) in pending) {
                    if (v == null) data.remove(k) else data[k] = v
                }
            }
        }
    }
}
