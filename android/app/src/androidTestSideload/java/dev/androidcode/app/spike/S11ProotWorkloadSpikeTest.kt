package dev.androidcode.app.spike

import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * Sideload-debug-only spike test for P2-10: runs a staged workload script (FastAPI, Go, Rust)
 * inside the Debian PRoot rootfs prepared by [S10ProotPhantomSpikeTest], in the real app process
 * (which has network access, unlike `adb shell run-as`).
 *
 * Usage: `am instrument -e workload fastapi ...` runs `<filesDir>/spike_proot/stage/<workload>.sh`.
 * Full output is written to `<filesDir>/spike_proot/out/<workload>.log`.
 * Lives strictly under `src/androidTestSideload` (never shipped in play or sideloadRelease).
 */
@RunWith(AndroidJUnit4::class)
class S11ProotWorkloadSpikeTest {

    private fun ctx() = InstrumentationRegistry.getInstrumentation().targetContext
    private fun root() = File(ctx().filesDir, "spike_proot")

    @Test
    fun runStagedWorkload() {
        val workload = InstrumentationRegistry.getArguments().getString("workload").orEmpty()
        assumeTrue("Pass -e workload <name> to select stage/<name>.sh", !workload.isNullOrBlank())
        val timeoutSec = InstrumentationRegistry.getArguments().getString("timeoutSec")?.toLongOrNull() ?: 1500L
        val r = root()
        val script = File(r, "stage/$workload.sh")
        assertTrue("Missing staged script ${script.absolutePath}", script.exists())
        assertTrue("Rootfs not extracted; run S10 spike first", File(r, "rootfs/.ac_extracted_ok").exists())

        val libs = File(r, "libs")
        val outDir = File(r, "out").apply { mkdirs() }
        val outFile = File(outDir, "$workload.log")
        File(r, "tmp").mkdirs()
        val fake = File(r, "fake-proc")
        val args = listOf(
            File(libs, "libproot.so").absolutePath,
            "--kill-on-exit", "--sysvipc", "--link2symlink", "-0", "-L",
            "--kernel-release=6.1.0-androidcode",
            "-r", File(r, "rootfs").absolutePath,
            "-b", "/dev", "-b", "/proc", "-b", "/sys",
            "-b", "/dev/urandom:/dev/random",
            "-b", "${File(r, "tmp").absolutePath}:/dev/shm",
            "-b", "${File(fake, "loadavg").absolutePath}:/proc/loadavg",
            "-b", "${File(fake, "stat").absolutePath}:/proc/stat",
            "-b", "${File(fake, "uptime").absolutePath}:/proc/uptime",
            "-b", "${File(fake, "version").absolutePath}:/proc/version",
            "-b", "${File(fake, "vmstat").absolutePath}:/proc/vmstat",
            "-b", "${File(r, "stage").absolutePath}:/stage",
            "-w", "/root",
            "/usr/bin/env", "-i",
            "HOME=/root", "USER=root", "TERM=xterm-256color", "LANG=C.UTF-8",
            "PATH=/usr/local/go/bin:/root/.cargo/bin:/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin",
            "TMPDIR=/tmp", "DEBIAN_FRONTEND=noninteractive",
            "/bin/sh", "-c", "sh /stage/$workload.sh",
        )
        val pb = ProcessBuilder(args).redirectErrorStream(true)
        pb.redirectOutput(outFile)
        pb.environment()["LD_LIBRARY_PATH"] = libs.absolutePath
        pb.environment()["PROOT_LOADER"] = File(libs, "libproot-loader.so").absolutePath
        pb.environment()["PROOT_TMP_DIR"] = File(r, "tmp").absolutePath
        val p = pb.start()
        val finished = p.waitFor(timeoutSec, TimeUnit.SECONDS)
        if (!finished) {
            p.destroyForcibly()
            p.waitFor(5, TimeUnit.SECONDS)
        }
        val code = if (finished) p.exitValue() else 124
        Log.i(TAG, "P210_${workload.uppercase()} exit=$code bytes=${outFile.length()}")
        assertEquals("Workload $workload failed; see ${outFile.absolutePath}", 0, code)
    }

    companion object {
        private const val TAG = "S11_PROOT_WORKLOAD"
    }
}
