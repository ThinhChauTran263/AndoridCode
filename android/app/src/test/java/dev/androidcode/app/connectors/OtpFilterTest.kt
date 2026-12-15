package dev.androidcode.app.connectors

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class OtpFilterTest {

    @Test
    fun blocksVietnameseAndEnglishOtpCodes() {
        assertTrue(OtpFilter.containsOtpOrSecurityCode("Vietcombank", "Ma xac thuc OTP cua quy khach la 482910"))
        assertTrue(OtpFilter.containsOtpOrSecurityCode("Google", "Your verification code is 739201"))
        assertTrue(OtpFilter.containsOtpOrSecurityCode("SmartOTP", "Giao dịch xác nhận SmartOTP"))
        assertTrue(OtpFilter.containsOtpOrSecurityCode("Login", "2FA security code: 991234. Do not share this code."))
    }

    @Test
    fun allowsNormalChatNotificationsThrough() {
        assertFalse(OtpFilter.containsOtpOrSecurityCode("Zalo - Minh", "Chieu nay 14h30 hop team tai phong 204 nhe"))
        assertFalse(OtpFilter.containsOtpOrSecurityCode("Shopee", "Don hang 884120 dang duoc giao toi ban"))
        assertFalse(OtpFilter.containsOtpOrSecurityCode("Messenger", "Ok de toi check lai code"))
    }

    @Test
    fun hardDeniesBankingWalletAndPasswordManagerApps() {
        assertTrue(OtpFilter.isHardDeniedPackage("com.VCB"))
        assertTrue(OtpFilter.isHardDeniedPackage("com.mservice.momotransfer"))
        assertTrue(OtpFilter.isHardDeniedPackage("vn.com.vng.zalopay"))
        assertTrue(OtpFilter.isHardDeniedPackage("com.onepassword.android"))
        assertTrue(OtpFilter.isHardDeniedPackage("com.x8bit.bitwarden"))
        assertTrue(OtpFilter.isHardDeniedPackage("com.my.custombank.app"))
        assertFalse(OtpFilter.isHardDeniedPackage("com.zing.zalo"))
        assertFalse(OtpFilter.isHardDeniedPackage("com.spotify.music"))
    }
}
