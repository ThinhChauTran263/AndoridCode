package dev.androidcode.app.connectors

import dev.androidcode.app.domain.security.SecretMasker

/**
 * Pure Kotlin (100% JVM-testable) hard security filters:
 * 1. Blocks OTP / SmartOTP / 2FA verification codes from EVER reaching the AI agent.
 * 2. Hard-blocks Accessibility UI inspection/automation on banking, wallet, and password manager apps.
 * 3. Strips password fields, OTP text, and raw secrets from semantic UI snapshots even on non-denied apps.
 */
object OtpFilter {
    private val OTP_KEYWORDS = listOf(
        "otp",
        "smartotp",
        "mã xác thực",
        "ma xac thuc",
        "mã xác minh",
        "ma xac minh",
        "mã bảo mật",
        "ma bao mat",
        "mã đăng nhập",
        "ma dang nhap",
        "mã kích hoạt",
        "ma kich hoat",
        "verification code",
        "security code",
        "passcode",
        "one-time password",
        "one time password",
        "login code",
        "2fa",
        "auth code",
        "do not share this code",
        "không chia sẻ mã",
        "khong chia se ma",
        "tuyệt đối không cung cấp mã",
    )

    private val DIGIT_CODE_REGEX = Regex("\\b\\d{4,8}\\b")

    private val BANK_APPROVAL_URL_MARKERS = listOf(
        "/3ds/",
        "/approve?",
        "ibanking",
        "xac-thuc",
        "confirm-tx",
    )

    /**
     * Non-overridable denylist of banking, e-wallet, authenticator, and password manager apps.
     * Checked by BOTH NotificationListener (for OTP isolation) and AccessibilityService.
     */
    val HARD_DENY_PACKAGES: Set<String> = setOf(
        // Vietnamese & global banking / wallets
        "com.VCB",
        "com.vcb.digibank",
        "vn.com.techcombank.bb.app",
        "com.mbmobile",
        "com.vnpay.bidv",
        "com.vnpay.Agribank3g",
        "mobile.acb.com.vn",
        "com.vnpay.vpbankonline",
        "com.tpb.mb.gprsandroid",
        "com.sacombank.ewallet",
        "com.mservice.momotransfer",
        "vn.com.vng.zalopay",
        "vn.vnpay.wallet",
        "com.beeasy.toppay",
        "com.paypal.android.p2pmobile",
        "com.google.android.apps.walletnfcrel",
        // Password managers & 2FA authenticators
        "com.onepassword.android",
        "com.agilebits.onepassword",
        "com.x8bit.bitwarden",
        "keepass2android.keepass2android",
        "com.google.android.apps.authenticator2",
        "com.azure.authenticator",
        "com.authy.authy",
        "com.duosecurity.duomobile",
        "com.android.settings",
        "com.android.systemui",
    )

    private val SENSITIVE_PACKAGE_TOKENS = listOf(
        "bank",
        "wallet",
        "smartotp",
        "authenticator",
        "1password",
        "bitwarden",
        "keepass",
        "momo",
        "zalopay",
        "vnpay",
        "shopeepay",
    )

    fun containsOtpOrSecurityCode(title: String?, text: String?): Boolean {
        val combined = buildString {
            if (!title.isNullOrBlank()) append(title).append(' ')
            if (!text.isNullOrBlank()) append(text)
        }
        if (combined.isBlank()) return false
        val lower = combined.lowercase()
        val hasUrl = lower.contains("http://") || lower.contains("https://")
        if (hasUrl && BANK_APPROVAL_URL_MARKERS.any { lower.contains(it) }) return true
        val hasKeyword = OTP_KEYWORDS.any { lower.contains(it) }
        if (!hasKeyword) return false
        if (DIGIT_CODE_REGEX.containsMatchIn(combined)) return true
        return lower.contains("smartotp") ||
            lower.contains("one-time password") ||
            lower.contains("mã otp") ||
            lower.contains("ma otp")
    }

    fun isHardDeniedPackage(packageName: String?): Boolean {
        val pkg = packageName?.trim().orEmpty()
        if (pkg.isEmpty()) return true
        if (HARD_DENY_PACKAGES.contains(pkg)) return true
        val lower = pkg.lowercase()
        return SENSITIVE_PACKAGE_TOKENS.any { lower.contains(it) }
    }

    /**
     * Sanitizes a single UI accessibility node before exposing it in `android.ui.snapshot` /
     * Point & Chat. Returns `null` when the node MUST be dropped completely (password fields or
     * nodes containing OTP / 2FA / SmartOTP verification codes on ANY app such as Chrome, SMS,
     * Gmail, or Zalo). Otherwise masks inline API keys/secrets via [SecretMasker.mask].
     */
    fun sanitizeUiNodeText(
        isPassword: Boolean,
        text: String?,
        contentDesc: String?,
    ): Pair<String, String>? {
        if (isPassword) return null
        val rawText = text?.trim().orEmpty()
        val rawDesc = contentDesc?.trim().orEmpty()
        if (containsOtpOrSecurityCode(rawText, rawDesc)) return null
        val safeText = if (rawText.isEmpty()) "" else SecretMasker.mask(rawText).take(120)
        val safeDesc = if (rawDesc.isEmpty()) "" else SecretMasker.mask(rawDesc).take(120)
        return safeText to safeDesc
    }
}
