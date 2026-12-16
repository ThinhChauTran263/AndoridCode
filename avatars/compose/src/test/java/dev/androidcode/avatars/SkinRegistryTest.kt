package dev.androidcode.avatars

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SkinRegistryTest {

    @Test
    fun releaseSkinsCount_andZeroInternalOnlyLeakage() {
        assertEquals(9, SkinRegistry.FREE_SKINS.size)
        assertEquals(14, SkinRegistry.PREMIUM_SKINS.size)
        assertEquals(23, SkinRegistry.SEASONAL_PUBLIC_SKINS.size)
        assertEquals(46, SkinRegistry.RELEASE_SKINS.size)

        // Guarantee ZERO fan-inspired internal-only skins ever enter release catalog
        for (skin in SkinRegistry.RELEASE_SKINS) {
            assertFalse("Internal-only skin leaked into release catalog: ${skin.id}", SkinRegistry.isInternalOnlySkin(skin.id))
            assertTrue("Representative must be in members for ${skin.id}", skin.representative in skin.members)
        }
        assertNull(SkinRegistry.findReleaseSkin("mu-quy-do"))
        assertNull(SkinRegistry.findReleaseSkin("s-vinyl"))
        assertNull(SkinRegistry.findReleaseSkin("w-chibi"))
    }

    @Test
    fun skinMapping_preservesRoleIdentityAndNamingConvention() {
        val params = AvatarGenerator.generateAvatar(
            BotConfig(botId = "skin-1", role = "security", repoId = "androidcode", state = BotState.IDLE),
        )
        val thuyDinh = requireNotNull(SkinRegistry.findReleaseSkin("roi-nuoc"))
        assertEquals("chu-teu", thuyDinh.resolveMemberSlug(params))
        assertEquals("avatar_roi-nuoc_chu-teu_idle_96.webp", thuyDinh.webpAssetName(params, 96))

        val working = params.copy(state = BotState.WORKING)
        assertEquals("avatar_roi-nuoc_chu-teu_working_192.webp", thuyDinh.webpAssetName(working, 192))
        assertEquals(
            "avatars/skins/premium/roi-nuoc/export/webp/avatar_roi-nuoc_chu-teu_working_192.webp",
            thuyDinh.webpAssetPath(working, 192),
        )
        assertEquals(
            "avatar_roi-nuoc_chu-teu_working_192_anim.webp",
            thuyDinh.webpAnimatedAssetName(working),
        )
        assertEquals(
            "avatars/skins/premium/roi-nuoc/export/webp-animated/avatar_roi-nuoc_chu-teu_working_192_anim.webp",
            thuyDinh.webpAnimatedAssetPath(working),
        )
        assertNotNull(SkinRegistry.findReleaseSkin("gom-lam"))
    }
}
