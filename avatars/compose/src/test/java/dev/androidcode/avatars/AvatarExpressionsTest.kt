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
    fun worldProfiles_preserveAuthenticPhysicsForAllReleaseSkins() {
        assertEquals(WorldPhysicsMode.TABLETOP, WorldProfileCatalog.resolve("doi-hinh").physics)
        assertEquals(WorldPhysicsMode.PENDULUM, WorldProfileCatalog.resolve("den-long").physics)
        assertEquals(WorldPhysicsMode.KEYCAP, WorldProfileCatalog.resolve("h-keycap").physics)
        assertEquals(WorldPhysicsMode.WATER, WorldProfileCatalog.resolve("roi-nuoc").physics)
        assertEquals(WorldPhysicsMode.HOVER, WorldProfileCatalog.resolve("vu-tru").physics)

        // Every one of the 46 release skins resolves a valid WorldProfile
        for (skin in SkinRegistry.RELEASE_SKINS) {
            val wp = WorldProfileCatalog.resolve(skin.id)
            assertNotNull("Missing WorldProfile for ${skin.id}", wp)
            assertTrue("World title must not be blank for ${skin.id}", wp.worldTitleVi.isNotBlank())
        }

        val ctrl = AvatarMotionController(BotExpression.IDLE)
        ctrl.poke(PokeKind.BLINK)
        repeat(7) { ctrl.advance(1f / 60f, autoTransition = false) }
        assertTrue("Blink should close eyes cleanly: ${ctrl.snapshot().blinkAmount}", ctrl.snapshot().blinkAmount > 0.9f)
        repeat(12) { ctrl.advance(1f / 60f, autoTransition = false) }
        assertEquals(0f, ctrl.snapshot().blinkAmount, 0.01f)
    }

    @Test
    fun articulatedJoints_animateSmoothlyAndFreezeUnderReduceMotion() {
        val ctrl = AvatarMotionController(BotExpression.WORKING)
        var maxArmSwing = 0f
        var maxLegStride = 0f
        var minBallY = 0f
        var sawCounterPhase = false
        repeat(50) {
            ctrl.advance(1f / 60f, autoTransition = false)
            val f = ctrl.snapshot()
            maxArmSwing = maxOf(maxArmSwing, abs(f.armLeftDeg))
            maxLegStride = maxOf(maxLegStride, abs(f.legStrideDeg))
            minBallY = minOf(minBallY, f.ballBounceY)
            if (f.armLeftDeg * f.armRightDeg < -1f) sawCounterPhase = true
        }
        assertTrue("WORKING should swing arms counter-phase", sawCounterPhase)
        assertTrue("WORKING should animate arms: maxArmSwing=$maxArmSwing", maxArmSwing > 8f)
        assertTrue("WORKING should stride legs: maxLegStride=$maxLegStride", maxLegStride > 4f)
        assertTrue("WORKING should bounce football: minBallY=$minBallY", minBallY < -8f)

        ctrl.setExpression(BotExpression.CELEBRATE)
        var minCelebrateBall = 0f
        repeat(45) {
            ctrl.advance(1f / 60f, autoTransition = false)
            minCelebrateBall = minOf(minCelebrateBall, ctrl.snapshot().ballBounceY)
        }
        assertTrue("CELEBRATE should bounce football high: $minCelebrateBall", minCelebrateBall < -14f)

        ctrl.reduceMotion = true
        ctrl.advance(1f / 60f, autoTransition = false)
        val frozen = ctrl.snapshot()
        assertEquals(0f, frozen.headTiltDeg, 0.0001f)
        assertEquals(0f, frozen.armLeftDeg, 0.0001f)
        assertEquals(0f, frozen.armRightDeg, 0.0001f)
        assertEquals(0f, frozen.legStrideDeg, 0.0001f)
        assertEquals(0f, frozen.ballBounceY, 0.0001f)
    }

    @Test
    fun tactileGrabFlingAndKeycapHold_behavePhysicallyAndFreezeOnReduceMotion() {
        // 1. Tabletop elastic grab + fling
        val tabletop = AvatarMotionController(BotExpression.IDLE)
        tabletop.startGrab(WorldPhysicsMode.TABLETOP)
        tabletop.moveGrab(0.85f, -0.55f)
        repeat(24) { tabletop.advance(1f / 60f, autoTransition = false) }
        val stretched = tabletop.snapshot()
        assertTrue("Grab should pull avatar horizontally: ${stretched.offsetX}", stretched.offsetX > 20f)
        assertTrue("Upward pull should stretch avatar vertically: ${stretched.scaleY}", stretched.scaleY > 1.04f)
        tabletop.releaseGrab(velX = -320f, velY = 120f, physics = WorldPhysicsMode.TABLETOP)
        repeat(45) { tabletop.advance(1f / 60f, autoTransition = false) }
        assertTrue("Released avatar should return near center: ${tabletop.snapshot().offsetX}", abs(tabletop.snapshot().offsetX) < 12f)

        // 2. Pendulum pull + harmonic swing
        val lantern = AvatarMotionController(BotExpression.IDLE)
        lantern.startGrab(WorldPhysicsMode.PENDULUM)
        lantern.moveGrab(0.90f, 0f)
        repeat(20) { lantern.advance(1f / 60f, autoTransition = false) }
        assertTrue("Pendulum pull should tilt lantern strongly: ${lantern.snapshot().rotationDeg}", abs(lantern.snapshot().rotationDeg) > 18f)
        lantern.releaseGrab(velX = 280f, velY = 0f, physics = WorldPhysicsMode.PENDULUM)

        // 3. Mechanical keycap press-hold + rebound
        val keycap = AvatarMotionController(BotExpression.IDLE)
        keycap.startGrab(WorldPhysicsMode.KEYCAP)
        repeat(15) { keycap.advance(1f / 60f, autoTransition = false) }
        assertTrue("Keycap hold should depress keyPressAmount: ${keycap.snapshot().keyPressAmount}", keycap.snapshot().keyPressAmount > 0.85f)
        keycap.releaseGrab(0f, 0f, WorldPhysicsMode.KEYCAP)
        repeat(25) { keycap.advance(1f / 60f, autoTransition = false) }
        assertTrue("Keycap release should rebound to 0: ${keycap.snapshot().keyPressAmount}", keycap.snapshot().keyPressAmount < 0.1f)

        // 4. Reduce motion freezes grab/keycap completely
        keycap.reduceMotion = true
        keycap.startGrab(WorldPhysicsMode.KEYCAP)
        keycap.advance(1f / 60f, autoTransition = false)
        assertEquals(0f, keycap.snapshot().keyPressAmount, 0.0001f)
    }
}
