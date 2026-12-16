package dev.androidcode.avatars

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class AvatarExpressionsTest {

    @Test
    fun all54Expressions_haveUniqueSlugsAndCompleteGroups() {
        assertEquals(54, BotExpression.entries.size)
        val slugs = BotExpression.entries.map { it.slug }.toSet()
        assertEquals(54, slugs.size)

        assertEquals(17, BotExpression.entries.count { it.group == ExpressionGroup.WORK })
        assertEquals(17, BotExpression.entries.count { it.group == ExpressionGroup.REACTION })
        assertEquals(14, BotExpression.entries.count { it.group == ExpressionGroup.MORPH })
        assertEquals(6, BotExpression.entries.count { it.group == ExpressionGroup.PRODUCT })

        // Every MorphIndicator has at least one expression bound to it
        for (m in MorphIndicator.entries) {
            assertTrue("MorphIndicator $m missing expression", BotExpression.entries.any { it.morph == m })
        }
        // Every autoNextSlug resolves cleanly
        for (expr in BotExpression.entries) {
            if (expr.autoNextSlug != null) {
                assertNotNull("Broken autoNextSlug on ${expr.slug}", expr.autoNext)
                assertTrue("Missing positive holdSeconds on ${expr.slug}", (expr.holdSeconds ?: 0f) > 0f)
            }
        }
    }

    @Test
    fun activityResolver_mapsAgentLifecycleCleanly() {
        assertEquals(BotExpression.THINKING, BotExpression.resolveForActivity("thinking"))
        assertEquals(BotExpression.SEARCHING, BotExpression.resolveForActivity("searching"))
        assertEquals(BotExpression.READING, BotExpression.resolveForActivity("browsing"))
        assertEquals(BotExpression.CODING, BotExpression.resolveForActivity("coding"))
        assertEquals(BotExpression.RUNNING, BotExpression.resolveForActivity("running-commands"))
        assertEquals(BotExpression.ORBIT, BotExpression.resolveForActivity("connecting"))
        assertEquals(BotExpression.PROGRESS, BotExpression.resolveForActivity("generating"))
        assertEquals(BotExpression.SENDING, BotExpression.resolveForActivity("messaging"))
        assertEquals(BotExpression.FINISHED, BotExpression.resolveForActivity("success"))
        assertEquals(BotExpression.FAILED, BotExpression.resolveForActivity("error"))
        assertEquals(BotExpression.IDLE, BotExpression.resolveForActivity("unknown-xyz"))
    }

    @Test
    fun motionController_springsConvergePokesAnimateAndReduceMotionFreezes() {
        val ctrl = AvatarMotionController(BotExpression.IDLE)

        // Poke bounce produces real vertical lift and squash/stretch
        ctrl.poke(PokeKind.BOUNCE)
        var maxLift = 0f
        repeat(40) {
            ctrl.advance(1f / 60f, autoTransition = false)
            maxLift = maxOf(maxLift, abs(ctrl.snapshot().offsetY))
        }
        assertTrue("Bounce poke should lift avatar: maxLift=$maxLift", maxLift > 10f)

        // Switching to a morph expression blends morphAmount smoothly toward 1f
        ctrl.setExpression(BotExpression.RADAR)
        repeat(60) { ctrl.advance(1f / 60f, autoTransition = false) }
        val radarFrame = ctrl.snapshot()
        assertEquals(MorphIndicator.RADAR, radarFrame.activeMorph)
        assertTrue("Morph amount should converge near 1.0: ${radarFrame.morphAmount}", radarFrame.morphAmount > 0.95f)

        // Auto-transition WAKING -> IDLE after 1.6s
        ctrl.setExpression(BotExpression.WAKING)
        repeat(110) { ctrl.advance(1f / 60f, autoTransition = true) }
        assertEquals(BotExpression.IDLE, ctrl.expression)

        // Reduce motion freezes all dynamic offsets cleanly
        ctrl.reduceMotion = true
        ctrl.setExpression(BotExpression.CELEBRATE)
        ctrl.poke(PokeKind.SPIN)
        ctrl.advance(0.1f, autoTransition = false)
        val frozen = ctrl.snapshot()
        assertEquals(0f, frozen.offsetX, 0.0001f)
        assertEquals(0f, frozen.offsetY, 0.0001f)
        assertEquals(0f, frozen.yawDeg, 0.0001f)
    }

    @Test
    fun skinActorAssetPath_matchesExportLayout() {
        val params = AvatarGenerator.generateAvatar(BotConfig(botId = "actor-1", role = "security", state = BotState.IDLE))
        val skin = requireNotNull(SkinRegistry.findReleaseSkin("gom-lam"))
        assertEquals(
            "avatars/skins/free/gom-lam/export/actor/actor_gom-lam_am-tra_idle_256.webp",
            skin.actorAssetPath(params),
        )
    }

    @Test
    fun living3DEyeMoods_blinkingAndThemesForAllReleaseSkins() {
        assertEquals(10, EyeMood.entries.size)
        for (mood in EyeMood.entries) {
            assertNotNull("Missing eye geometry for $mood", LivingEyeGeometry.DEFS[mood])
        }

        val ctrl = AvatarMotionController(BotExpression.IDLE)
        ctrl.poke(PokeKind.BLINK)
        repeat(7) { ctrl.advance(1f / 60f, autoTransition = false) } // ~0.116s -> mid-blink closed
        assertTrue("Blink should close eyes cleanly: ${ctrl.snapshot().blinkAmount}", ctrl.snapshot().blinkAmount > 0.9f)
        repeat(12) { ctrl.advance(1f / 60f, autoTransition = false) } // ~0.316s -> fully open again
        assertEquals(0f, ctrl.snapshot().blinkAmount, 0.01f)

        // Switching to ANGRY smoothly morphs eyeMood over 260ms
        ctrl.setExpression(BotExpression.ANGRY)
        repeat(8) { ctrl.advance(1f / 60f, autoTransition = false) } // ~0.133s -> ~51% morph
        val mid = ctrl.snapshot()
        assertEquals(EyeMood.ANGRY, mid.eyeMood)
        assertTrue("Eye morph should interpolate smoothly: ${mid.eyeMorphT}", mid.eyeMorphT in 0.35f..0.65f)

        // Every one of the 46 release skins resolves a valid 3D theme
        val pal = AvatarTokens.PALETTES.first()
        for (skin in SkinRegistry.RELEASE_SKINS) {
            assertNotNull(LivingThemeCatalog.resolve(skin.id, pal))
        }
    }
}
