package dev.androidcode.app.termux

import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager

/**
 * P4-03 auxiliary Termux bridge (design 2.5 / Appendix C.6, mechanism b), sideload flavor ONLY.
 *
 * The default ExternalTermux path is SSH to Termux `sshd` (127.0.0.1:8022) through the Rust
 * `SshCore`; this bridge only sends one-shot `com.termux.RUN_COMMAND` intents to check the
 * install or start `sshd`. It needs the user to grant `com.termux.permission.RUN_COMMAND` and to
 * set `allow-external-apps = true` in `~/.termux/termux.properties`. Never used for PTYs.
 * The `play` flavor neither declares the permission nor compiles this file (I-2).
 */
object TermuxRunCommandContract {
    const val PACKAGE = "com.termux"
    const val PERMISSION = "com.termux.permission.RUN_COMMAND"
    const val ACTION = "com.termux.RUN_COMMAND"
    const val SERVICE = "com.termux.app.RunCommandService"
    const val EXTRA_PATH = "com.termux.RUN_COMMAND_PATH"
    const val EXTRA_ARGUMENTS = "com.termux.RUN_COMMAND_ARGUMENTS"
    const val EXTRA_WORKDIR = "com.termux.RUN_COMMAND_WORKDIR"
    const val EXTRA_BACKGROUND = "com.termux.RUN_COMMAND_BACKGROUND"
    const val EXTRA_PENDING_INTENT = "com.termux.RUN_COMMAND_PENDING_INTENT"
    const val DEFAULT_PREFIX = "/data/data/com.termux/files/usr"
    const val VERSION_PROBE_SCRIPT =
        "command -v sshd && command -v tmux && echo androidcode-termux-ok"
}

/** Mirrors Rust `ac_backend::termux::TermuxRunCommand`. */
data class TermuxRunCommandSpec(
    val path: String,
    val arguments: List<String> = emptyList(),
    val workdir: String? = null,
    val background: Boolean = true,
) {
    init {
        require(path.startsWith("/")) { "RUN_COMMAND path must be absolute" }
        require((listOf(path) + arguments + listOfNotNull(workdir)).none { it.contains('\u0000') }) {
            "RUN_COMMAND values must not contain NUL"
        }
    }

    companion object {
        fun startSshd(prefix: String = TermuxRunCommandContract.DEFAULT_PREFIX) =
            TermuxRunCommandSpec(path = "${prefix.trimEnd('/')}/bin/sshd")

        fun versionProbe(prefix: String = TermuxRunCommandContract.DEFAULT_PREFIX) =
            TermuxRunCommandSpec(
                path = "${prefix.trimEnd('/')}/bin/sh",
                arguments = listOf("-c", TermuxRunCommandContract.VERSION_PROBE_SCRIPT),
            )
    }
}

sealed interface TermuxDispatchResult {
    data object Sent : TermuxDispatchResult
    data object TermuxNotInstalled : TermuxDispatchResult
    data object PermissionNotGranted : TermuxDispatchResult
    data class Failed(val reason: String) : TermuxDispatchResult
}

class TermuxRunCommandBridge(private val context: Context) {

    fun isTermuxInstalled(): Boolean =
        try {
            context.packageManager.getPackageInfo(TermuxRunCommandContract.PACKAGE, 0)
            true
        } catch (_: PackageManager.NameNotFoundException) {
            false
        }

    fun hasRunCommandPermission(): Boolean =
        context.checkSelfPermission(TermuxRunCommandContract.PERMISSION) ==
            PackageManager.PERMISSION_GRANTED

    fun buildIntent(spec: TermuxRunCommandSpec, resultIntent: PendingIntent? = null): Intent =
        Intent(TermuxRunCommandContract.ACTION).apply {
            component = ComponentName(
                TermuxRunCommandContract.PACKAGE,
                TermuxRunCommandContract.SERVICE,
            )
            putExtra(TermuxRunCommandContract.EXTRA_PATH, spec.path)
            putExtra(TermuxRunCommandContract.EXTRA_ARGUMENTS, spec.arguments.toTypedArray())
            spec.workdir?.let { putExtra(TermuxRunCommandContract.EXTRA_WORKDIR, it) }
            putExtra(TermuxRunCommandContract.EXTRA_BACKGROUND, spec.background)
            resultIntent?.let { putExtra(TermuxRunCommandContract.EXTRA_PENDING_INTENT, it) }
        }

    /** Sends the intent; fails closed with a typed reason instead of throwing. */
    fun dispatch(
        spec: TermuxRunCommandSpec,
        resultIntent: PendingIntent? = null,
    ): TermuxDispatchResult {
        if (!isTermuxInstalled()) return TermuxDispatchResult.TermuxNotInstalled
        if (!hasRunCommandPermission()) return TermuxDispatchResult.PermissionNotGranted
        return try {
            context.startForegroundService(buildIntent(spec, resultIntent))
            TermuxDispatchResult.Sent
        } catch (e: SecurityException) {
            TermuxDispatchResult.Failed("Termux rejected RUN_COMMAND: ${e.message}")
        } catch (e: IllegalStateException) {
            TermuxDispatchResult.Failed("Cannot start Termux RunCommandService: ${e.message}")
        }
    }
}
