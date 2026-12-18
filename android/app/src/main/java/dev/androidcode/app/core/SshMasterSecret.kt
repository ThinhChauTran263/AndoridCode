package dev.androidcode.app.core

import java.security.SecureRandom

/**
 * C14 / P2-05: provisions the master secret of the daemon's SSH key store and hands it to the
 * daemon `SecretStore`. The daemon reads it under `SSH_MASTER_SECRET_REF` (`ssh:master`,
 * `ac-daemon/src/hosts_rpc.rs`). The value is generated once, stored encrypted by the Android
 * Keystore (AES/GCM) and never logged (I-4).
 *
 * [KeystoreSecretStore] names its files with a sanitized ref (`ssh_master`); pushing that name to the
 * daemon would leave `ssh:master` unset, so the master is always pushed under [REF].
 */
object SshMasterSecret {
    /** Must equal `ac_daemon::hosts_rpc::SSH_MASTER_SECRET_REF`. */
    const val REF: String = "ssh:master"

    private const val SECRET_HEX_LEN = 64
    private const val RESULT_PROVISION_FAILED = -1
    private const val HEX = "0123456789abcdef"

    /** 64 lowercase-hex characters from [SecureRandom]. The caller zeroes the array (putSecret does). */
    fun generate(): CharArray {
        val rnd = SecureRandom()
        return CharArray(SECRET_HEX_LEN) { HEX[rnd.nextInt(HEX.length)] }
    }

    /** True for the sanitized on-disk name of the master secret. */
    fun isMasterFileRef(fileRef: String): Boolean =
        fileRef == KeystoreSecretStore.sanitizeRef(REF)

    /**
     * Creates the master secret if it does not exist yet (never regenerates an existing one, which
     * would orphan every stored SSH key), then pushes it to the daemon under [REF].
     */
    fun ensureAndPush(
        has: () -> Boolean,
        put: (String, CharArray) -> Boolean,
        push: (String) -> Int,
    ): Int {
        if (!has() && !put(REF, generate())) return RESULT_PROVISION_FAILED
        return push(REF)
    }
}
