package dev.androidcode.app.spike

import android.Manifest
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.webkit.WebView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.MainActivity
import dev.androidcode.app.ui.WebShellDriver
import dev.androidcode.app.ui.WebShellPrefsRule
import dev.androidcode.app.ui.requestHostScreenshot
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * P2-10 / D-036 (sideload debug spike, never shipped): `vite dev` inside the Debian PRoot rootfs prepared by
 * [S10ProotPhantomSpikeTest], opened in the app's own native Preview (Browser) via `AndroidCodeBridge.openNativePreview`,
 * then a source edit must reach the page through Vite HMR without a full reload.
 */
@RunWith(AndroidJUnit4::class)
class S12ProotViteHmrSpikeTest {
    @get:Rule
    val chain: TestRule = run {
        val base = RuleChain.outerRule(WebShellPrefsRule())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            base.around(GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS))
        } else {
            base
        }
    }

    private fun ctx() = InstrumentationRegistry.getInstrumentation().targetContext
    private fun root() = File(ctx().filesDir, "spike_proot")

    @Test
    fun viteDevInProotHotUpdatesTheAppPreviewWithoutReload() {
        val r = root()
        assumeTrue("Rootfs not extracted; run S10 p004 first", File(r, "rootfs/.ac_extracted_ok").exists())
        assumeTrue("Node missing; run S10 p004 first", File(r, "rootfs/opt/node/bin/node").exists())
        val ws = File(r, "hmr_ws").apply { mkdirs() }
        writeFixture(ws, "HMR_V1")
        val viteLog = File(File(r, "out").apply { mkdirs() }, "vite-hmr.log")
        val vite = startViteInProot(r, ws, viteLog)
        try {
            waitFor("vite ready", 420_000L) { viteLog.readTextOrEmpty().contains("ready in") || !vite.isAlive }
            assertTrue("vite exited early: ${viteLog.readTextOrEmpty().takeLast(1500)}", vite.isAlive)
            // Android 10+ usually hides /proc/net/tcp from apps, so prove the port with a real TCP connect.
            val procNetReadable = File("/proc/net/tcp").readTextOrEmpty().isNotEmpty()
            val listening = runCatching {
                java.net.Socket().use { it.connect(java.net.InetSocketAddress("127.0.0.1", 5173), 3_000) }
            }.isSuccess
            Log.i(TAG, "P210_VITE_READY port5173_connect=$listening procNetTcpReadable=$procNetReadable")
            assertTrue("Nothing accepts TCP on 127.0.0.1:5173", listening)

            ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                val shell = WebShellDriver(scenario)
                shell.awaitWebView(30_000L)
                shell.waitUntil("shell bridge", 60_000L, "typeof window.AndroidCodeBridge === 'object' && typeof window.AndroidCodeBridge.openNativePreview === 'function'")
                shell.evalRaw("window.AndroidCodeBridge.openNativePreview('$URL'); 1")

                val preview = awaitPreviewWebView(scenario, 30_000L)
                waitFor("preview shows HMR_V1", 60_000L) { evalString(preview, TEXT_EXPR) == "HMR_V1" }
                evalString(preview, "(window.__acKeep = 'kept-' + Date.now(), window.__acKeep)").also { keep ->
                    Log.i(TAG, "P210_HMR_BEFORE text=HMR_V1 keep=$keep")
                    requestHostScreenshot("p2-10-hmr-before")

                    File(ws, "msg.js").writeText("export const msg = 'HMR_V2';\n")
                    waitFor("preview hot-updates to HMR_V2", 30_000L) { evalString(preview, TEXT_EXPR) == "HMR_V2" }
                    val keepAfter = evalString(preview, "String(window.__acKeep)")
                    val hmrApplied = evalString(preview, "String(window.__acHmrApplied || 0)")
                    Log.i(TAG, "P210_HMR_AFTER text=HMR_V2 keep=$keepAfter hmrApplied=$hmrApplied")
                    requestHostScreenshot("p2-10-hmr-after")
                    assertEquals("page reloaded instead of hot update", keep, keepAfter)
                    assertTrue("HMR accept callback did not run", (hmrApplied.toIntOrNull() ?: 0) >= 1)
                }
            }
            val hmrLines = viteLog.readTextOrEmpty().lines().filter { it.contains("hmr update") }
            Log.i(TAG, "P210_VITE_LOG_HMR lines=${hmrLines.size} ${hmrLines.lastOrNull().orEmpty()}")
        } finally {
            // BUG-16 diagnosis: same-UID process table (pid ppid state name) at each stop stage.
            Log.i(TAG, "BUG16_PS stage=before ${uidProcs()}")
            vite.destroy()
            val graceful = vite.waitFor(10, TimeUnit.SECONDS)
            Log.i(TAG, "BUG16_PS stage=after_sigterm_10s graceful=$graceful ${uidProcs()}")
            val pid = processPid(vite)
            Log.i(TAG, "BUG16_SIG stage=after_sigterm pid=$pid ${sigStatus(pid)}")
            if (!graceful) {
                vite.destroyForcibly()
                vite.waitFor(5, TimeUnit.SECONDS)
                Log.i(TAG, "BUG16_PS stage=after_destroyForcibly_5s ${uidProcs()}")
                Log.i(TAG, "BUG16_SIG stage=after_destroyForcibly pid=$pid ${sigStatus(pid)}")
                if (vite.isAlive && pid > 0) {
                    // SIGKILL on proot alone orphans its tracees (BUG-16), so collect the tree first, then kill it all.
                    val tree = descendantsOf(pid)
                    (tree + pid).forEach { p -> runCatching { android.system.Os.kill(p, android.system.OsConstants.SIGKILL) } }
                    val exited = vite.waitFor(5, TimeUnit.SECONDS)
                    SystemClock.sleep(1_000L)
                    val survivors = tree.filter { File("/proc/$it/status").exists() && !File("/proc/$it/status").readTextOrEmpty().contains("State:\tZ") }
                    Log.i(TAG, "BUG16_TREEKILL pid=$pid tree=$tree exited=$exited survivors=$survivors ${uidProcs()}")
                    assertTrue("processes survived tree kill: $survivors", survivors.isEmpty())
                }
            }
            Log.i(TAG, "P210_VITE_STOPPED graceful=$graceful alive=${vite.isAlive}")
        }
    }

    private fun writeFixture(ws: File, text: String) {
        File(ws, "package.json").writeText(
            JSONObject()
                .put("name", "p2-10-hmr").put("private", true).put("type", "module")
                .put("devDependencies", JSONObject().put("vite", "6.0.11"))
                .toString(2),
        )
        File(ws, "index.html").writeText(
            "<!doctype html><html><body><div id=\"app\"></div><script type=\"module\" src=\"/main.js\"></script></body></html>\n",
        )
        File(ws, "main.js").writeText(
            """
            import { msg } from './msg.js';
            const el = document.getElementById('app');
            el.textContent = msg;
            if (import.meta.hot) {
              import.meta.hot.accept('./msg.js', (mod) => {
                el.textContent = mod.msg;
                window.__acHmrApplied = (window.__acHmrApplied || 0) + 1;
              });
            }
            """.trimIndent() + "\n",
        )
        File(ws, "msg.js").writeText("export const msg = '$text';\n")
    }

    private fun startViteInProot(r: File, ws: File, log: File): Process {
        val libs = File(r, "libs")
        val fake = File(r, "fake-proc")
        File(r, "tmp").mkdirs()
        val script = listOf(
            "set -e",
            "export PATH=/opt/node/bin:/usr/local/bin:/usr/bin:/bin",
            "export PNPM_HOME=/root/.local/share/pnpm",
            "cd /workspace",
            "pnpm install --child-concurrency=2 --config.package-import-method=copy --no-frozen-lockfile",
            "exec pnpm exec vite --host 127.0.0.1 --port 5173 --strictPort",
        ).joinToString("\n")
        val args = listOf(
            File(libs, "libproot.so").absolutePath,
            "--kill-on-exit", "--sysvipc", "-0", "-L", "--kernel-release=6.1.0-androidcode",
            "-r", File(r, "rootfs").absolutePath,
            "-b", "/dev", "-b", "/proc", "-b", "/sys",
            "-b", "/dev/urandom:/dev/random",
            "-b", "${File(r, "tmp").absolutePath}:/dev/shm",
            "-b", "${File(fake, "loadavg").absolutePath}:/proc/loadavg",
            "-b", "${File(fake, "stat").absolutePath}:/proc/stat",
            "-b", "${File(fake, "uptime").absolutePath}:/proc/uptime",
            "-b", "${File(fake, "version").absolutePath}:/proc/version",
            "-b", "${File(fake, "vmstat").absolutePath}:/proc/vmstat",
            "-b", "${ws.absolutePath}:/workspace",
            "-w", "/workspace",
            "/usr/bin/env", "-i",
            "HOME=/root", "USER=root", "TERM=xterm-256color", "LANG=C.UTF-8", "TMPDIR=/tmp",
            "/bin/sh", "-c", script,
        )
        val pb = ProcessBuilder(args).redirectErrorStream(true).redirectOutput(log)
        pb.environment()["LD_LIBRARY_PATH"] = libs.absolutePath
        pb.environment()["PROOT_LOADER"] = File(libs, "libproot-loader.so").absolutePath
        pb.environment()["PROOT_TMP_DIR"] = File(r, "tmp").absolutePath
        return pb.start()
    }

    /** The app's Preview WebView: any WebView in MainActivity whose current URL is the vite page. */
    private fun awaitPreviewWebView(scenario: ActivityScenario<MainActivity>, timeoutMs: Long): WebView {
        val found = AtomicReference<WebView?>(null)
        waitFor("native preview WebView on $URL", timeoutMs) {
            scenario.onActivity { a ->
                val all = mutableListOf<WebView>()
                a.window?.decorView?.let { collectWebViews(it, all) }
                found.set(all.firstOrNull { (it.url ?: "").startsWith(URL) })
            }
            found.get() != null
        }
        return found.get()!!
    }

    private fun collectWebViews(v: View, out: MutableList<WebView>) {
        if (v is WebView) out.add(v)
        if (v is ViewGroup) for (i in 0 until v.childCount) collectWebViews(v.getChildAt(i), out)
    }

    private fun evalString(wv: WebView, expr: String): String {
        val latch = CountDownLatch(1)
        val out = AtomicReference<String?>(null)
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            wv.evaluateJavascript("String($expr)") { out.set(it); latch.countDown() }
        }
        latch.await(5, TimeUnit.SECONDS)
        val raw = out.get()?.trim() ?: return ""
        return if (raw.startsWith("\"")) JSONObject("{\"v\":$raw}").getString("v") else raw
    }

    private fun waitFor(what: String, timeoutMs: Long, cond: () -> Boolean) {
        val deadline = SystemClock.elapsedRealtime() + timeoutMs
        while (SystemClock.elapsedRealtime() < deadline) {
            if (cond()) return
            SystemClock.sleep(500)
        }
        throw AssertionError("Timed out after ${timeoutMs}ms waiting for: $what")
    }

    private fun File.readTextOrEmpty(): String = runCatching { readText() }.getOrDefault("")

    /** All live descendants of [root] (by /proc/<pid>/status PPid), deepest last. */
    private fun descendantsOf(root: Int): List<Int> {
        val parentOf = File("/proc").listFiles().orEmpty()
            .filter { it.name.all(Char::isDigit) }
            .mapNotNull { dir ->
                val ppid = File(dir, "status").readTextOrEmpty().lineSequence()
                    .firstOrNull { it.startsWith("PPid:") }?.substringAfter(':')?.trim()?.toIntOrNull()
                ppid?.let { dir.name.toInt() to it }
            }.toMap()
        val out = mutableListOf<Int>()
        var frontier = listOf(root)
        while (frontier.isNotEmpty()) {
            frontier = parentOf.filterValues { it in frontier }.keys.toList()
            out += frontier
        }
        return out
    }

    /** PID of a java.lang.Process on Android (libcore keeps it in a private `pid` field); -1 if unknown. */
    private fun processPid(p: Process): Int = runCatching {
        val f = p.javaClass.getDeclaredField("pid").apply { isAccessible = true }
        f.getInt(p)
    }.getOrDefault(-1)

    /** Signal-related lines of /proc/<pid>/status (pending, blocked, ignored, tracer). */
    private fun sigStatus(pid: Int): String {
        if (pid <= 0) return "status=unknown_pid"
        val st = File("/proc/$pid/status").readTextOrEmpty()
        if (st.isEmpty()) return "status=gone"
        val keys = listOf("State", "TracerPid", "SigQ", "SigPnd", "ShdPnd", "SigBlk", "SigIgn", "SigCgt")
        return st.lineSequence().filter { line -> keys.any { line.startsWith("$it:") } }
            .joinToString(" ") { it.replace(Regex("\\s+"), "") }
    }

    /** Processes of this app UID other than the app/test JVM: `pid/ppid/state/name` from /proc/<pid>/status. */
    private fun uidProcs(): String {
        val myUid = android.os.Process.myUid().toString()
        val myPid = android.os.Process.myPid().toString()
        val rows = File("/proc").listFiles().orEmpty()
            .filter { it.name.all(Char::isDigit) && it.name != myPid }
            .mapNotNull { dir ->
                val st = File(dir, "status").readTextOrEmpty()
                if (st.isEmpty()) return@mapNotNull null
                fun field(k: String) = st.lineSequence().firstOrNull { it.startsWith("$k:") }
                    ?.substringAfter(':')?.trim().orEmpty()
                if (field("Uid").split(Regex("\\s+")).firstOrNull() != myUid) return@mapNotNull null
                "${dir.name}/${field("PPid")}/${field("State").take(1)}/${field("Name")}"
            }
        return "n=${rows.size} [" + rows.joinToString(" ") + "]"
    }

    companion object {
        private const val TAG = "S12_VITE_HMR"
        private const val URL = "http://127.0.0.1:5173/"
        private const val TEXT_EXPR = "(document.getElementById('app') || {}).textContent"
    }
}
