package dev.androidcode.app.core

/**
 * C14 / P4-01: the real Android user id of this app instance.
 *
 * Packs are built for `/data/data/<app>/files/usr`, which only exists for the primary user, so the daemon's
 * pack installer refuses any other user (`PackInstallError::SecondaryUser`). The daemon reads the id from
 * [ENV_NAME]; this object is the only production code that sets it. The id comes from the app uid
 * (`uid / PER_USER_RANGE`), which holds on every API level the app supports.
 */
object AndroidUserId {
    /** Must equal the variable read by `ac-daemon/src/pack_flow.rs`. */
    const val ENV_NAME: String = "ANDROIDCODE_ANDROID_USER_ID"

    /** `android.os.UserHandle.PER_USER_RANGE`. */
    private const val PER_USER_RANGE = 100_000

    fun fromUid(uid: Int): Int = uid / PER_USER_RANGE

    fun isSecondary(userId: Int): Boolean = userId != 0

    /** Writes the user id of [uid] through [setEnv] and returns it. */
    fun export(uid: Int, setEnv: (String, String) -> Unit): Int {
        val id = fromUid(uid)
        setEnv(ENV_NAME, id.toString())
        return id
    }

    /** User-facing warning for pack installs, or null on the primary user. */
    fun packWarning(userId: Int): String? =
        if (isSecondary(userId)) {
            "Runtime packs can only be installed from the primary Android user (this is user $userId)."
        } else {
            null
        }
}
