package dev.androidcode.avatars

import dev.androidcode.avatars.v2.BotV2Color
import dev.androidcode.avatars.v2.BotV2Geometry
import dev.androidcode.avatars.v2.BotV2HatPaths
import dev.androidcode.avatars.v2.BotV2Icon
import dev.androidcode.avatars.v2.BotPose
import dev.androidcode.avatars.v2.BotV2Looks
import dev.androidcode.avatars.v2.BotV2Motion
import dev.androidcode.avatars.v2.BotV2SkinData
import dev.androidcode.avatars.v2.BotV2States
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.sqrt

/** v2 skeleton contract: crop circle, distinct states, contrast, motion budget, release-safe data. */
class BotV2SpecTest {

    private fun inCrop(x: Float, y: Float) = sqrt((x - 256f) * (x - 256f) + (y - 256f) * (y - 256f)) <= BotV2Geometry.CROP_R

    private fun corners(r: BotV2Geometry.RR): List<Pair<Float, Float>> {
        val out = ArrayList<Pair<Float, Float>>()
        val cs = listOf(r.x + r.r to r.y + r.r, r.right - r.r to r.y + r.r, r.right - r.r to r.bottom - r.r, r.x + r.r to r.bottom - r.r)
        for ((i, c) in cs.withIndex()) for (k in 0..8) {
            val a = Math.toRadians(180.0 + 90.0 * i + k * 90.0 / 8)
            out += (c.first + r.r * cos(a).toFloat()) to (c.second + r.r * sin(a).toFloat())
        }
        return out
    }

    private fun posed(p: Pair<Float, Float>, state: BotState, m: BotV2Geometry.Master): Pair<Float, Float> {
        val pose = if (m.icon) BotPose() else BotV2States.pose(state)   // the icon master never tilts / bobs
        val a = Math.toRadians(pose.rotationDeg.toDouble())
        val dx = p.first - m.pivotX; val dy = p.second - m.pivotY
        val x = m.pivotX + dx * cos(a) - dy * sin(a) + pose.dx
        val y = m.pivotY + dx * sin(a) + dy * cos(a) + pose.dy
        return x.toFloat() to y.toFloat()
    }

    @Test
    fun skeleton_staysInsideThe440CropCircle_forEveryStateAndBothMasters() {
        for (m in listOf(BotV2Geometry.NORMAL, BotV2Geometry.ICON)) for (st in BotState.entries) {
            for (part in listOf(m.head, m.visor, m.torso, m.foot)) for (pt in corners(part)) {
                val (x, y) = posed(pt, st, m)
                assertTrue("${st.slug} icon=${m.icon} point ($x,$y) outside R220", inCrop(x, y))
            }
        }
    }

    @Test
    fun heroFillsAboutEightyPercentOfTheFrame() {
        val m = BotV2Geometry.NORMAL
        val height = m.foot.bottom - m.head.y
        assertTrue("figure height $height should be >= 0.75 * 440", height >= 0.75f * 440f)
        val icon = BotV2Geometry.ICON
        assertTrue("icon head must be bigger", icon.head.w > m.head.w && icon.eyeH > m.eyeH)
        assertTrue("icon blob should span >= 75 % of the frame width", icon.head.w >= 0.75f * 512f)
    }

    @Test
    fun everyStateChangesFaceOrPose() {
        val idleFace = BotV2States.face(BotState.IDLE)
        val faces = BotState.entries.map { BotV2States.face(it).eyes }.toSet()
        assertEquals("each state needs its own eye shape", BotState.entries.size, faces.size)
        for (st in BotState.entries.filter { it != BotState.IDLE }) {
            assertTrue(st.slug, BotV2States.face(st) != idleFace)
            assertTrue("pose for ${st.slug}", BotV2States.pose(st) != BotV2States.pose(BotState.IDLE))
        }
        assertTrue(BotV2States.face(BotState.SLEEPING).zzz)
        assertTrue(BotV2States.face(BotState.THINKING).thinkingDots)
        assertFalse("no default status ring when idle", BotV2States.showsStatusDot(BotState.IDLE, false))
        assertTrue(BotV2States.showsStatusDot(BotState.WORKING, false))
        assertFalse(BotV2States.showsStatusDot(BotState.WORKING, true))
    }

    @Test
    fun headColours_readOnBothBackgrounds_forAllPalettesAndReleaseSkins() {
        for ((pri, _) in BotV2Looks.PALETTE_ARGB) {
            val c = BotV2Color.fitBody(pri)
            assertTrue(BotV2Color.contrast(c, BotV2Color.BG_LIGHT) >= 1.9)
            assertTrue(BotV2Color.contrast(c, BotV2Color.BG_DARK) >= 1.9)
        }
        for ((set, members) in BotV2SkinData.SETS) for ((m, look) in members) {
            assertTrue("$set/$m light", BotV2Color.contrast(look.head, BotV2Color.BG_LIGHT) >= 1.9)
            assertTrue("$set/$m dark", BotV2Color.contrast(look.head, BotV2Color.BG_DARK) >= 1.9)
            assertNotNull("$set/$m hat ${look.hat}", BotV2HatPaths.NORMAL[look.hat])
            assertNotNull("$set/$m icon hat ${look.hat}", BotV2HatPaths.ICON[look.hat])
            look.emblem?.let { assertNotNull("$set/$m emblem $it", BotV2HatPaths.EMBLEMS[it]) }
        }
    }

    @Test
    fun motionBudget_loopsAreCheap_andReduceMotionIsStatic() {
        assertTrue(BotV2Motion.TRANSITION_MS < 300)
        assertTrue(BotV2Motion.LOOP_MS in 1000..2000)
        for (st in BotState.entries) {
            val a = BotV2Motion.sample(st, 0f, 0.5f)
            val b = BotV2Motion.sample(st, 0.9999f, 0.5f)
            assertEquals("${st.slug} loop must be seamless", a.dy, b.dy, 0.05f)
            assertEquals("${st.slug} loop must be seamless", a.rotationDeg, b.rotationDeg, 0.05f)
            assertEquals(BotV2Motion.Sample(), BotV2Motion.sample(st, 0.37f, 0.01f, reduceMotion = true))
        }
        assertEquals(0.12f, BotV2Motion.sample(BotState.IDLE, 0.2f, 0.02f).blink, 0.001f)
        assertEquals(0f to 0f, BotV2Motion.glance(1f, 1f, reduceMotion = true))
        assertEquals(1f, BotV2Motion.tapSquash(0f), 0f)
        assertTrue(BotV2Motion.tapSquash(0.5f) < 1f)
    }

    @Test
    fun releaseData_matchesSkinRegistry_andHasNoInternalOnlySets() {
        val releaseIds = SkinRegistry.RELEASE_SKINS.map { it.id }.toSet()
        for (id in BotV2SkinData.SETS.keys.filter { it != "doi-hinh" }) {
            assertFalse("internal set leaked: $id", SkinRegistry.isInternalOnlySkin(id))
            assertTrue("unknown release set $id", id in releaseIds)
        }
        for (skin in SkinRegistry.RELEASE_SKINS) {
            val table = BotV2SkinData.SETS[skin.id]
            assertNotNull(skin.id, table)
            assertEquals(skin.id, skin.members.toSet(), table!!.keys)
        }
    }

    @Test
    fun lookResolution_isDeterministic_andKeepsJerseyNumberDedupe() {
        val bots = (0 until 40).map { BotConfig(botId = "squad-$it", role = if (it % 3 == 0) "worker" else "", repoId = "androidcode") }
        val a = AvatarGenerator.generateWorkspaceAvatars(bots, nowMillis = 0L)
        val b = AvatarGenerator.generateWorkspaceAvatars(bots, nowMillis = 0L)
        assertEquals(a.map { BotV2Looks.forParams(it) }, b.map { BotV2Looks.forParams(it) })
        val pairs = a.mapNotNull { p -> p.number?.let { p.paletteIndex to it } }
        assertEquals("(palette, number) must stay unique in a workspace", pairs.size, pairs.toSet().size)
        val skinned = a.first().copy(skinId = "roi-nuoc")
        assertEquals(BotV2SkinData.SETS.getValue("roi-nuoc").getValue(SkinRegistry.findReleaseSkin("roi-nuoc")!!.resolveMemberSlug(skinned)).hat,
            BotV2Looks.forParams(skinned).hat)
    }

    @Test
    fun smallSizes_useTheIconMaster() {
        for (dp in listOf(16f, 24f, 32f)) assertTrue("" + dp, BotV2Geometry.forSizeDp(dp).icon)
        for (dp in listOf(48f, 96f, 192f)) assertEquals("" + dp, BotV2Geometry.NORMAL, BotV2Geometry.forSizeDp(dp))
    }

    @Test
    fun iconStatusDot_onlyWhenNotIdle_andDistinctPerState() {
        assertNull(BotV2Icon.dotColor(BotState.IDLE, false))
        val busy = BotState.entries.filter { it != BotState.IDLE }
        for (st in busy) {
            assertNotNull(st.slug, BotV2Icon.dotColor(st, false))
            assertNull("disabled hides the dot: " + st.slug, BotV2Icon.dotColor(st, true))
        }
        assertEquals("each busy state needs its own dot colour", busy.size, busy.map { BotV2Icon.dotColor(it, false) }.toSet().size)
        val r = sqrt((BotV2Icon.DOT_X - 256f) * (BotV2Icon.DOT_X - 256f) + (BotV2Icon.DOT_Y - 256f) * (BotV2Icon.DOT_Y - 256f)) + BotV2Icon.DOT_R
        assertTrue("dot inside the crop circle", r <= BotV2Geometry.CROP_R)
        assertTrue(BotV2Icon.DOT_CUT > BotV2Icon.DOT_R)
    }

    @Test
    fun iconEyes_sitInsideTheVisor() {
        val m = BotV2Geometry.ICON
        val left = 256f - m.eyeDx - m.eyeW / 2f
        val right = 256f + m.eyeDx + m.eyeW / 2f
        assertTrue(left >= m.visor.x && right <= m.visor.right)
        assertTrue(m.eyeCy - m.eyeH / 2f >= m.visor.y && m.eyeCy + m.eyeH / 2f <= m.visor.bottom)
        assertTrue("two separate eyes", m.eyeDx * 2f > m.eyeW)
    }

    private fun ch(c: Long, sh: Int) = ((c shr sh) and 0xFF).toInt()

    @Test
    fun iconHatColour_matchesGeneratedData_andSeparatesFromTheHead() {
        var n = 0
        for ((set, members) in BotV2SkinData.SETS) for ((m, look) in members) {
            val k = BotV2Color.iconHat(look.acc, look.head)
            for (sh in listOf(0, 8, 16)) assertEquals(set + "/" + m + " channel " + sh, ch(look.iconHat, sh).toFloat(), ch(k, sh).toFloat(), 1f)
            assertNotEquals(set + "/" + m + " hat must differ from head", look.head and 0xFFFFFF, look.iconHat and 0xFFFFFF)
            n++
        }
        assertTrue("every release member checked: " + n, n >= 400)
        val bl = BotV2Looks.forParams(AvatarGenerator.generateWorkspaceAvatars(listOf(BotConfig(botId = "x", role = "", repoId = "r")), nowMillis = 0L).first())
        assertEquals(BotV2Color.iconHat(bl.acc, bl.head).toFloat(), bl.iconHat.toFloat(), 0f)
    }
}
