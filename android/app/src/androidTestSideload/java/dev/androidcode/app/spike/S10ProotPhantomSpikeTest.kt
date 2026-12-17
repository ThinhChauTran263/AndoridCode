package dev.androidcode.app.spike

import android.os.Build
import android.os.Process
import android.os.SystemClock
import android.system.Os
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/**
 * Sideload-debug-only spike instrumentation test for P0-04 (PRoot + Debian on Android 12 / 4KB)
 * and P0-06 (Phantom Process Killer measurement inside real app UID/Zygote process tree).
 *
 * Lives strictly under `src/androidTestSideload` (NEVER in `play` or `sideloadRelease`).
 * Expects host spike harness to stage SHA-256-verified temporary binaries + Debian rootfs tarball
 * into `<filesDir>/spike_proot/stage/` via `run-as`.
 */
@RunWith(AndroidJUnit4::class)
class S10ProotPhantomSpikeTest {

    private fun ctx() = InstrumentationRegistry.getInstrumentation().targetContext
    private fun spikeRoot() = File(ctx().filesDir, "spike_proot")
    private fun libsDir() = File(spikeRoot(), "libs")
    private fun rootfsDir() = File(spikeRoot(), "rootfs")
    private fun fakeProcDir() = File(spikeRoot(), "fake-proc")
    private fun tmpDir() = File(spikeRoot(), "tmp")

    @Test
    fun p004ProotDebianNodePnpmSmokeInAppSandbox() {
        val libs = libsDir()
        val proot = File(libs, "libproot.so")
        val loader = File(libs, "libproot-loader.so")
        assumeTrue("Stage libproot.so in ${libs.absolutePath} before running P0-04 spike", proot.exists() && loader.exists())

        chmodExec(proot)
        chmodExec(loader)
        tmpDir().mkdirs()
        setupFakeProc(fakeProcDir())

        // 1. Verify proot --version inside app UID/PID (with PROOT_NO_SECCOMP fallback check)
        var usedNoSeccomp = false
        var ver = runCmd(
            listOf(proot.absolutePath, "--version"),
            env = prootBaseEnv(noSeccomp = false),
            timeoutSec = 20,
        )
        if (ver.exitCode != 0) {
            usedNoSeccomp = true
            ver = runCmd(
                listOf(proot.absolutePath, "--version"),
                env = prootBaseEnv(noSeccomp = true),
                timeoutSec = 20,
            )
        }
        Log.i(TAG, "P004_PROOT_VERSION exit=${ver.exitCode} noSeccomp=$usedNoSeccomp out=${ver.output.trim()}")
        assertEquals("proot --version must succeed inside app sandbox: ${ver.output}", 0, ver.exitCode)

        // 2. Extract SHA-256-verified Debian arm64 rootfs if not already extracted.
        // Android SELinux blocks hard links (link/linkat) inside app_data_file, so extract through
        // `libproot.so --link2symlink` (matching Appendix C.1 / C.3).
        val rootfs = rootfsDir()
        val marker = File(rootfs, ".ac_extracted_ok")
        val stageTar = File(spikeRoot(), "stage/$ROOTFS_TAR")
        if (!marker.exists()) {
            assertTrue("Expected staged Debian rootfs tar at ${stageTar.absolutePath}", stageTar.exists())
            val expectedSha = File(spikeRoot(), "stage/$ROOTFS_SHA").readText().trim()
            val actualSha = sha256File(stageTar)
            assertEquals("Debian rootfs SHA-256 mismatch (I-7)", expectedSha, actualSha)
            if (rootfs.exists()) rootfs.deleteRecursively()
            rootfs.mkdirs()
            val untar = runCmd(
                listOf(
                    proot.absolutePath,
                    "--link2symlink",
                    "/system/bin/tar",
                    "-xof",
                    stageTar.absolutePath,
                    "-C",
                    rootfs.absolutePath,
                ),
                env = prootBaseEnv(noSeccomp = usedNoSeccomp),
                timeoutSec = 180,
            )
            assertEquals("Failed to extract Debian rootfs: ${untar.output}", 0, untar.exitCode)
            marker.writeText("ok\n")
        }

        // Write DNS, hosts, and apt PRoot sandbox config inside Debian rootfs
        File(rootfs, "etc/resolv.conf").writeText("nameserver 8.8.8.8\nnameserver 1.1.1.1\n")
        File(rootfs, "etc/hosts").writeText("127.0.0.1 localhost\n::1 localhost\n")
        File(rootfs, "etc/apt/apt.conf.d").mkdirs()
        File(rootfs, "etc/apt/apt.conf.d/01-androidcode-sandbox").writeText("APT::Sandbox::User \"root\";\n")

        // 3. Verify uname + os-release + apt-get inside PRoot
        val basicCheck = runInProot(
            cmd = "uname -a && head -n 2 /etc/os-release && id",
            link2symlink = true,
            noSeccomp = usedNoSeccomp,
            timeoutSec = 60,
        )
        Log.i(TAG, "P004_DEBIAN_BASIC exit=${basicCheck.exitCode} out=${basicCheck.output.trim()}")
        assertEquals("Basic PRoot Debian check failed: ${basicCheck.output}", 0, basicCheck.exitCode)

        val aptCheck = runInProot(
            cmd = "export DEBIAN_FRONTEND=noninteractive; apt-get update && apt-get install -y --no-install-recommends ca-certificates xz-utils procps",
            link2symlink = true,
            noSeccomp = usedNoSeccomp,
            timeoutSec = 240,
        )
        Log.i(TAG, "P004_APT exit=${aptCheck.exitCode} tail=${aptCheck.output.takeLast(500)}")
        assertEquals("PRoot Debian apt-get failed: ${aptCheck.output.takeLast(800)}", 0, aptCheck.exitCode)

        // 4. Unpack SHA-256-verified Node v22.14.0 arm64 into /opt/node and enable pnpm
        val nodeTar = File(spikeRoot(), "stage/$NODE_TAR")
        assertTrue("Expected staged node tarball at ${nodeTar.absolutePath}", nodeTar.exists())
        val actualNodeSha = sha256File(nodeTar)
        assertEquals("Node tarball SHA-256 mismatch (I-7)", NODE_SHA256, actualNodeSha)

        val nodeSetup = runInProot(
            cmd = """
                set -e
                if [ ! -x /opt/node/bin/node ]; then
                  mkdir -p /opt/node
                  tar -xJf /stage/$NODE_TAR -C /opt/node --strip-components=1
                fi
                export PATH=/opt/node/bin:/usr/local/bin:/usr/bin:/bin
                node -v
                if ! /opt/node/bin/pnpm --version >/dev/null 2>&1; then
                  rm -f /opt/node/bin/pnpm /opt/node/bin/pnpx
                  npm install -g --no-audit --no-fund pnpm@9.15.4
                fi
                pnpm --version
            """.trimIndent(),
            link2symlink = true,
            noSeccomp = usedNoSeccomp,
            timeoutSec = 240,
        )
        Log.i(TAG, "P004_NODE_PNPM exit=${nodeSetup.exitCode} out=${nodeSetup.output.takeLast(500)}")
        assertEquals("Node/pnpm setup failed in PRoot: ${nodeSetup.output.takeLast(800)}", 0, nodeSetup.exitCode)

        // 5. Benchmark pnpm install on tiny React+Vite fixture: --link2symlink vs package-import-method=copy
        val benchWs = File(spikeRoot(), "bench_ws")
        prepareMinimalViteProject(benchWs)

        val tLinkStart = SystemClock.elapsedRealtime()
        val linkRes = runInProot(
            cmd = """
                set -e
                export PATH=/opt/node/bin:/usr/local/bin:/usr/bin:/bin
                export PNPM_HOME=/root/.local/share/pnpm
                rm -rf /workspace/node_modules /root/.local/share/pnpm/store
                cd /workspace
                pnpm install --child-concurrency=2 --no-frozen-lockfile
            """.trimIndent(),
            link2symlink = true,
            noSeccomp = usedNoSeccomp,
            workspaceDir = benchWs,
            timeoutSec = 300,
        )
        val linkMs = SystemClock.elapsedRealtime() - tLinkStart
        Log.i(TAG, "P004_PNPM_LINK2SYMLINK exit=${linkRes.exitCode} ms=$linkMs tail=${linkRes.output.takeLast(400)}")

        val tCopyStart = SystemClock.elapsedRealtime()
        val copyRes = runInProot(
            cmd = """
                set -e
                export PATH=/opt/node/bin:/usr/local/bin:/usr/bin:/bin
                export PNPM_HOME=/root/.local/share/pnpm
                rm -rf /workspace/node_modules /root/.local/share/pnpm/store
                cd /workspace
                pnpm install --child-concurrency=2 --config.package-import-method=copy --no-frozen-lockfile
            """.trimIndent(),
            link2symlink = false,
            noSeccomp = usedNoSeccomp,
            workspaceDir = benchWs,
            timeoutSec = 300,
        )
        val copyMs = SystemClock.elapsedRealtime() - tCopyStart
        Log.i(TAG, "P004_PNPM_COPY exit=${copyRes.exitCode} ms=$copyMs tail=${copyRes.output.takeLast(400)}")

        val summary = JSONObject().apply {
            put("scope", "Android_${Build.VERSION.RELEASE}_API${Build.VERSION.SDK_INT}_pagesize${Os.sysconf(android.system.OsConstants._SC_PAGESIZE)}_${Build.SUPPORTED_ABIS.firstOrNull()}")
            put("model", Build.MODEL)
            put("uid", Process.myUid())
            put("pid", Process.myPid())
            put("usedNoSeccomp", usedNoSeccomp)
            put("prootVersionExit", ver.exitCode)
            put("aptExit", aptCheck.exitCode)
            put("nodePnpmExit", nodeSetup.exitCode)
            put("pnpmLink2SymlinkExit", linkRes.exitCode)
            put("pnpmLink2SymlinkMs", linkMs)
            put("pnpmCopyExit", copyRes.exitCode)
            put("pnpmCopyMs", copyMs)
        }
        Log.i(TAG, "P0_04_RESULT=$summary")
        assertTrue(
            "Expected at least one pnpm install mode to succeed (link=${linkRes.exitCode}, copy=${copyRes.exitCode})",
            linkRes.exitCode == 0 || copyRes.exitCode == 0,
        )
    }

    @Test
    fun p006PhantomProcessKillerBenchmarkInAppSandbox() {
        val mode = InstrumentationRegistry.getArguments().getString("phantom_mode", "default")
        val myUid = Process.myUid()
        val myPid = Process.myPid()

        val proot = File(libsDir(), "libproot.so")
        val nodeBin = File(rootfsDir(), "opt/node/bin/node")
        assertTrue("Expected staged libproot.so at ${proot.absolutePath} (run P0-04 first)", proot.exists())
        assertTrue("Expected extracted Node at ${nodeBin.absolutePath} (run P0-04 first)", nodeBin.exists())
        chmodExec(proot)
        chmodExec(File(libsDir(), "libproot-loader.so"))
        tmpDir().mkdirs()
        setupFakeProc(fakeProcDir())

        var usedNoSeccomp = false
        val verProbe = runCmd(listOf(proot.absolutePath, "--version"), env = prootBaseEnv(false), timeoutSec = 15)
        if (verProbe.exitCode != 0) usedNoSeccomp = true

        // Part 1: Real dev workload (pnpm install --child-concurrency=2 + vite dev) inside PRoot from app process
        val benchWs = File(spikeRoot(), "bench_ws")
        prepareMinimalViteProject(benchWs)
        val stopSampler = AtomicBoolean(false)
        val peakHolder = AtomicInteger(0)
        val sampler = startUidProcessSampler(myUid, stopSampler, peakHolder)

        val tStart = SystemClock.elapsedRealtime()
        val res = runInProot(
            cmd = """
                set -e
                export PATH=/opt/node/bin:/usr/local/bin:/usr/bin:/bin
                export PNPM_HOME=/root/.local/share/pnpm
                cd /workspace
                rm -rf /workspace/node_modules
                pnpm install --child-concurrency=2 --config.package-import-method=copy --no-frozen-lockfile
                pnpm exec vite --host 127.0.0.1 --port 5179 > /tmp/vite.log 2>&1 &
                VPID=${'$'}!
                VITE_OK=0
                for i in ${'$'}(seq 1 60); do
                  if grep -q "ready in" /tmp/vite.log 2>/dev/null; then VITE_OK=1; break; fi
                  sleep 1
                done
                HTTP=${'$'}(node -e "require('http').get('http://127.0.0.1:5179/',r=>{console.log(r.statusCode);process.exit(0)}).on('error',e=>{console.log('ERR '+e.code);process.exit(1)})" 2>&1 || true)
                kill ${'$'}VPID 2>/dev/null || true
                wait ${'$'}VPID 2>/dev/null || true
                echo "VITE_READY=${'$'}VITE_OK VITE_HTTP=${'$'}HTTP"
                head -n 10 /tmp/vite.log || true
                [ "${'$'}VITE_OK" = "1" ] && [ "${'$'}HTTP" = "200" ]
            """.trimIndent(),
            link2symlink = false,
            noSeccomp = usedNoSeccomp,
            workspaceDir = benchWs,
            timeoutSec = 240,
        )
        val devDurationMs = SystemClock.elapsedRealtime() - tStart
        stopSampler.set(true)
        sampler.join(2000)
        val devPeak = peakHolder.get()
        val devExit = res.exitCode
        val devKilledExternally = if (res.exitCode == 137) 1 else 0
        Log.i(TAG, "P006_DEV_WORKLOAD mode=$mode noSeccomp=$usedNoSeccomp exit=$devExit peak=$devPeak ms=$devDurationMs tail=${res.output.takeLast(500)}")

        // Part 2: Deterministic >32 child process stress spawned directly from app Zygote process.
        // Light CPU work ensures AMS PhantomProcessList's periodic cgroup/CPU sweep discovers all children.
        val stressTarget = 45
        val stopStressSampler = AtomicBoolean(false)
        val stressPeakHolder = AtomicInteger(0)
        val stressSampler = startUidProcessSampler(myUid, stopStressSampler, stressPeakHolder)

        val children = mutableListOf<java.lang.Process>()
        try {
            for (i in 0 until stressTarget) {
                val p = ProcessBuilder(
                    "/system/bin/sh",
                    "-c",
                    "i=0; while [ \$i -lt 4000 ]; do i=\$((i+1)); done; sleep 35",
                )
                    .redirectErrorStream(true)
                    .start()
                children.add(p)
            }
            // Wait 25 seconds so Android 12 ActivityManagerService PhantomProcessList periodic sweep enforces limit
            SystemClock.sleep(25_000L)

            var killedExternally = 0
            var aliveAtCheck = 0
            val exitCodes = mutableMapOf<Int, Int>()
            for (p in children) {
                if (p.isAlive) {
                    aliveAtCheck++
                } else {
                    val code = runCatching { p.exitValue() }.getOrDefault(-1)
                    exitCodes[code] = (exitCodes[code] ?: 0) + 1
                    // Child runs for >35s, so any exit before 25s (especially 137=SIGKILL) is an external OS kill!
                    killedExternally++
                }
            }

            stopStressSampler.set(true)
            stressSampler.join(2000)

            val result = JSONObject().apply {
                put("mode", mode)
                put("model", Build.MODEL)
                put("sdkInt", Build.VERSION.SDK_INT)
                put("uid", myUid)
                put("appPid", myPid)
                put("devWorkloadExit", devExit)
                put("devWorkloadDurationMs", devDurationMs)
                put("devWorkloadPeakProcs", devPeak)
                put("devWorkloadKilledExternally", devKilledExternally)
                put("stressSpawned", stressTarget)
                put("stressPeakProcs", stressPeakHolder.get())
                put("stressAliveAfter8s", aliveAtCheck)
                put("stressKilledExternally", killedExternally)
                put("stressExitCodes", JSONObject(exitCodes.mapKeys { it.key.toString() }))
            }
            Log.i(TAG, "P0_06_RESULT=$result")
            assertTrue("Expected stress test to observe processes for app UID", stressPeakHolder.get() > 0)
        } finally {
            stopStressSampler.set(true)
            for (p in children) {
                runCatching { p.destroyForcibly() }
            }
            for (p in children) {
                runCatching { p.waitFor(2, TimeUnit.SECONDS) }
            }
        }
    }

    private fun startUidProcessSampler(
        uid: Int,
        stop: AtomicBoolean,
        peak: AtomicInteger,
    ): Thread {
        val t = Thread {
            while (!stop.get()) {
                val count = countProcessesForUid(uid)
                peak.accumulateAndGet(count) { cur, v -> maxOf(cur, v) }
                SystemClock.sleep(200)
            }
        }
        t.start()
        return t
    }

    private fun countProcessesForUid(targetUid: Int): Int {
        val proc = File("/proc")
        val entries = proc.listFiles() ?: return 0
        var count = 0
        for (entry in entries) {
            val name = entry.name
            if (name.isEmpty() || !name[0].isDigit()) continue
            val statusFile = File(entry, "status")
            val text = runCatching { statusFile.readText() }.getOrNull() ?: continue
            val uidLine = text.lineSequence().firstOrNull { it.startsWith("Uid:") } ?: continue
            val realUid = uidLine.removePrefix("Uid:").trim().split(Regex("\\s+")).firstOrNull()?.toIntOrNull()
            if (realUid == targetUid) {
                count++
            }
        }
        return count
    }

    private fun prepareMinimalViteProject(dir: File) {
        dir.mkdirs()
        File(dir, "package.json").writeText(
            """
            {
              "name": "s10-proot-bench",
              "private": true,
              "type": "module",
              "dependencies": {
                "react": "19.0.0",
                "react-dom": "19.0.0"
              },
              "devDependencies": {
                "vite": "6.0.11"
              }
            }
            """.trimIndent(),
        )
        File(dir, "index.html").writeText("<!doctype html><html><body><div id='root'>OK</div></body></html>")
    }

    private fun prootBaseEnv(noSeccomp: Boolean): Map<String, String> = buildMap {
        put("LD_LIBRARY_PATH", libsDir().absolutePath)
        put("PROOT_LOADER", File(libsDir(), "libproot-loader.so").absolutePath)
        put("PROOT_TMP_DIR", tmpDir().absolutePath)
        if (noSeccomp) put("PROOT_NO_SECCOMP", "1")
    }

    private fun runInProot(
        cmd: String,
        link2symlink: Boolean,
        noSeccomp: Boolean,
        workspaceDir: File? = null,
        timeoutSec: Long,
    ): CmdResult {
        val proot = File(libsDir(), "libproot.so")
        val stageDir = File(spikeRoot(), "stage")
        val args = mutableListOf(
            proot.absolutePath,
            "--kill-on-exit",
            "--sysvipc",
            "-0",
            "-L",
            "--kernel-release=6.1.0-androidcode",
            "-r",
            rootfsDir().absolutePath,
            "-b", "/dev",
            "-b", "/proc",
            "-b", "/sys",
            "-b", "/dev/urandom:/dev/random",
            "-b", "${tmpDir().absolutePath}:/dev/shm",
            "-b", "${File(fakeProcDir(), "loadavg").absolutePath}:/proc/loadavg",
            "-b", "${File(fakeProcDir(), "stat").absolutePath}:/proc/stat",
            "-b", "${File(fakeProcDir(), "uptime").absolutePath}:/proc/uptime",
            "-b", "${File(fakeProcDir(), "version").absolutePath}:/proc/version",
            "-b", "${File(fakeProcDir(), "vmstat").absolutePath}:/proc/vmstat",
            "-b", "${stageDir.absolutePath}:/stage",
        )
        if (link2symlink) {
            args.add(2, "--link2symlink")
        }
        if (workspaceDir != null) {
            args.addAll(listOf("-b", "${workspaceDir.absolutePath}:/workspace", "-w", "/workspace"))
        } else {
            args.addAll(listOf("-w", "/root"))
        }
        args.addAll(
            listOf(
                "/usr/bin/env",
                "-i",
                "HOME=/root",
                "USER=root",
                "TERM=xterm-256color",
                "LANG=C.UTF-8",
                "PATH=/opt/node/bin:/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin",
                "TMPDIR=/tmp",
                "/bin/sh",
                "-c",
                cmd,
            ),
        )
        return runCmd(args, env = prootBaseEnv(noSeccomp), timeoutSec = timeoutSec)
    }

    private fun setupFakeProc(dir: File) {
        dir.mkdirs()
        File(dir, "loadavg").writeText("0.20 0.15 0.10 1/120 1234\n")
        File(dir, "stat").writeText("cpu  1000 0 500 50000 0 0 0 0 0 0\nprocs_running 1\nprocs_blocked 0\n")
        File(dir, "uptime").writeText("10000.00 9000.00\n")
        File(dir, "version").writeText("Linux version 6.1.0-androidcode (gcc 12.2.0) #1 SMP PREEMPT\n")
        File(dir, "vmstat").writeText("nr_free_pages 200000\n")
    }

    private fun chmodExec(file: File) {
        runCatching { Os.chmod(file.absolutePath, 0x1ED) } // 0755
    }

    private fun sha256File(file: File): String {
        val md = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buf = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buf)
                if (n <= 0) break
                md.update(buf, 0, n)
            }
        }
        return md.digest().joinToString("") { "%02x".format(it) }
    }

    private data class CmdResult(val exitCode: Int, val output: String)

    private fun runCmd(args: List<String>, env: Map<String, String>, timeoutSec: Long): CmdResult {
        val pb = ProcessBuilder(args).redirectErrorStream(true)
        pb.environment().putAll(env)
        val p = pb.start()
        val sb = StringBuilder()
        val reader = Thread {
            p.inputStream.bufferedReader().useLines { lines ->
                for (line in lines) {
                    if (sb.length < 16_384) {
                        sb.append(line).append('\n')
                    }
                }
            }
        }
        reader.start()
        val finished = p.waitFor(timeoutSec, TimeUnit.SECONDS)
        if (!finished) {
            p.destroyForcibly()
            p.waitFor(5, TimeUnit.SECONDS)
        }
        reader.join(2000)
        val code = if (finished) p.exitValue() else 124
        return CmdResult(code, sb.toString())
    }

    companion object {
        private const val TAG = "S10_PROOT_SPIKE"
        private val IS_X86_64 = Build.SUPPORTED_ABIS.firstOrNull() == "x86_64"
        private val ROOTFS_TAR = if (IS_X86_64) "debian-amd64-rootfs.tar" else "debian-arm64-rootfs.tar"
        private val ROOTFS_SHA = if (IS_X86_64) "debian-amd64-rootfs.sha256" else "debian-arm64-rootfs.sha256"
        private val NODE_TAR =
            if (IS_X86_64) "node-v22.14.0-linux-x64.tar.xz" else "node-v22.14.0-linux-arm64.tar.xz"

        // Pinned from https://nodejs.org/dist/v22.14.0/SHASUMS256.txt (I-7).
        private val NODE_SHA256 =
            if (IS_X86_64) {
                "69b09dba5c8dcb05c4e4273a4340db1005abeafe3927efda2bc5b249e80437ec"
            } else {
                "08bfbf538bad0e8cbb0269f0173cca28d705874a67a22f60b57d99dc99e30050"
            }
    }
}
