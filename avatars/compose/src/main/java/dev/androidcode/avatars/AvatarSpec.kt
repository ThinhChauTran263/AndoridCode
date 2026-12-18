package dev.androidcode.avatars

import androidx.compose.ui.graphics.Color

/**
 * Core parametric avatar grammar for AndroidCode ("Đội Hình" — Table Football XI).
 *
 * Strictly follows `AndroidCode-Avatar-Production-Bible.md` sections 3, 4, 5, and 6.
 */
enum class Figure(
    val slug: String,
    val displayNameVi: String,
    val isCoat: Boolean = false,
    val isRefereeKit: Boolean = false,
) {
    THU_MON("thu-mon", "Thủ Môn"),
    TRUNG_VE("trung-ve", "Trung Vệ"),
    HAU_VE_CANH("hau-ve-canh", "Hậu Vệ Cánh"),
    TIEN_VE_PHONG_NGU("tien-ve-phong-ngu", "Tiền Vệ Phòng Ngự"),
    TIEN_VE_KIEN_THIET("tien-ve-kien-thiet", "Tiền Vệ Kiến Thiết"),
    TIEN_VE_CANH("tien-ve-canh", "Tiền Vệ Cánh"),
    TIEN_VE_TAN_CONG("tien-ve-tan-cong", "Tiền Vệ Tấn Công"),
    TIEN_DAO("tien-dao", "Tiền Đạo"),
    DOI_TRUONG("doi-truong", "Đội Trưởng"),
    DU_BI("du-bi", "Dự Bị"),
    TRONG_TAI("trong-tai", "Trọng Tài", isRefereeKit = true),
    TRO_LY_TRONG_TAI("tro-ly-trong-tai", "Trợ Lý Trọng Tài", isRefereeKit = true),
    HUAN_LUYEN_VIEN("huan-luyen-vien", "Huấn Luyện Viên", isCoat = true),
    TRO_LY_HLV("tro-ly-hlv", "Trợ Lý HLV", isCoat = true),
}

enum class Pattern(val slug: String, val displayNameVi: String) {
    PLAIN("plain", "Trơn"),
    PINSTRIPES("pinstripes", "Sọc dọc"),
    HOOPS("hoops", "Sọc ngang"),
    SASH("sash", "Chéo"),
    HALVES("halves", "Chia đôi"),
    CHEVRON("chevron", "Chevron"),
}

enum class Accessory(val slug: String, val displayNameVi: String) {
    KHONG("khong", "Không"),
    BANG_DOI_TRUONG("bang-doi-truong", "Băng đội trưởng"),
    KHAN_CO_VU("khan-co-vu", "Khăn cổ vũ"),
    BANG_DEO_TAY("bang-deo-tay", "Băng đeo tay"),
    TAT_SOC("tat-soc", "Tất sọc"),
    BONG_DUOI_CHAN("bong-duoi-chan", "Bóng dưới chân"),
    GANG_THU_MON("gang-thu-mon", "Găng thủ môn"),
    COI("coi", "Còi"),
}

enum class BotState(
    val slug: String,
    val displayNameVi: String,
    val riveValue: Int,
) {
    IDLE("idle", "Rảnh", 0),
    THINKING("thinking", "Đang nghĩ", 1),
    WORKING("working", "Đang làm", 2),
    SUCCESS("success", "Xong", 3),
    ERROR("error", "Lỗi", 4),
    SLEEPING("sleeping", "Ngủ", 5),
}

enum class MedalId(
    val id: String,
    val displayNameVi: String,
    val badgeColor: Color,
) {
    BUG("medal-bug", "Huy chương Sửa Lỗi", Color(0xFFD7263D)),
    RELEASE("medal-release", "Huy chương Release", Color(0xFF2E9E5B)),
    REVIEW("medal-review", "Huy chương Review", Color(0xFF2F6FD6)),
    NIGHT("medal-night", "Huy chương Cú Đêm", Color(0xFF7B4FD6)),
    STREAK("medal-streak", "Huy chương Chuỗi", Color(0xFFD4A73A)),
}

data class AvatarPalette(
    val index: Int,
    val slug: String,
    val primary: Color,
    val secondary: Color,
)

data class AvatarBaseColor(
    val index: Int,
    val slug: String,
    val color: Color,
)

/**
 * Persisted bot activity stats (maps 1-1 to Bible Section 4.5 `bot_avatar_stats`).
 */
data class BotStats(
    val xp: Int = 0,
    val tasksDone: Int = 0,
    val testsPassed: Int = 0,
    val bugsFixed: Int = 0,
    val releases: Int = 0,
    val reviews: Int = 0,
    val nightTasks: Int = 0,
    val streakDays: Int = 0,
    val lastActiveAt: Long = 0L,
    val evolutionEnabled: Boolean = true,
)

/**
 * Pure derived visual evolution overlay state computed by [EvolutionEngine.computeEvolution].
 */
data class EvolutionState(
    val level: Int = 0,              // 0..5
    val levelNameVi: String = "Tân Binh",
    val dustLevel: Int = 0,          // 0 = clean, 1 = dusty (3-7d), 2 = faded (>7d)
    val hibernating: Boolean = false,// true when inactive > 30 days (forces SLEEPING)
    val streakGlowTier: Int = 0,     // 0 = none, 1 = >=3d, 2 = >=7d, 3 = >=30d
    val earnedMedals: List<MedalId> = emptyList(),
    val visibleMedals: List<MedalId> = emptyList(), // capped at 3 on avatar
) {
    companion object {
        val DEFAULT = EvolutionState()
    }
}

/**
 * Input configuration for deterministic avatar generation (Bible Section 3.5 & 4.5).
 */
data class BotConfig(
    val botId: String,
    val name: String = "",
    val role: String = "",
    val systemPromptHash: String = "",
    val repoId: String = "",
    val avatarSeed: ULong? = null,
    val skinId: String = "doi-hinh",
    val paletteOverride: Int? = null,
    val numberOverride: Int? = null,
    val accessoryOverride: Int? = null,
    val state: BotState = BotState.IDLE,
    val progress: Float? = null,
    val disabled: Boolean = false,
    val stats: BotStats = BotStats(),
    val reduceMotion: Boolean = false,
)

/**
 * Resolved parametric avatar descriptor — cached per bot, never re-hashed per frame.
 */
data class AvatarParams(
    val seed: ULong,
    val figure: Figure,
    val paletteIndex: Int,      // 0..15
    val pattern: Pattern,
    val number: Int?,           // 1..99, null = unnumbered (referee, coach)
    val accessory: Accessory,
    val baseIndex: Int,         // 0..7, grouped by repoId
    val captain: Boolean,
    val skinId: String = "doi-hinh",
    val evolution: EvolutionState = EvolutionState.DEFAULT,
    val state: BotState = BotState.IDLE,
    val progress: Float? = null,
    val disabled: Boolean = false,
    val botName: String = "",
) {
    /** Effective state taking disabled and >30-day hibernation into account. */
    val effectiveState: BotState
        get() = when {
            disabled -> BotState.SLEEPING
            evolution.hibernating -> BotState.SLEEPING
            else -> state
        }

    /** TalkBack accessibility description (Bible Section 8.3). */
    fun contentDescription(): String {
        val label = botName.ifBlank { figure.displayNameVi }
        val stateLabel = if (disabled) "Tạm tắt" else effectiveState.displayNameVi
        return "$label — $stateLabel"
    }
}

/**
 * Design tokens from Bible Section 3.4 & 6.4 (`avatars/tokens/`).
 */
object AvatarTokens {
    val PALETTES: List<AvatarPalette> = listOf(
        AvatarPalette(0,  "san-ho-kem",      Color(0xFFFF7F6E), Color(0xFFFFF1D6)),
        AvatarPalette(1,  "teal-den",        Color(0xFF1F9EA8), Color(0xFF161A1D)),
        AvatarPalette(2,  "tim-nhat-trang",  Color(0xFFB9A3E3), Color(0xFFFFFFFF)),
        AvatarPalette(3,  "mu-tat-navy",     Color(0xFFD9B54A), Color(0xFF1C2A4A)),
        AvatarPalette(4,  "do-trang",        Color(0xFFD7263D), Color(0xFFFFFFFF)),
        AvatarPalette(5,  "xanh-la-trang",   Color(0xFF2E9E5B), Color(0xFFFFFFFF)),
        AvatarPalette(6,  "cam-than",        Color(0xFFF28C28), Color(0xFF2B2B2B)),
        AvatarPalette(7,  "hong-xam",        Color(0xFFF06CA8), Color(0xFF3A3F47)),
        AvatarPalette(8,  "lam-vang",        Color(0xFF2F6FD6), Color(0xFFF2C94C)),
        AvatarPalette(9,  "den-vang",        Color(0xFF1B1B1B), Color(0xFFE0B84C)),
        AvatarPalette(10, "bac-ha-navy",     Color(0xFF7FD3B0), Color(0xFF1C2A4A)),
        AvatarPalette(11, "do-ruou-kem",     Color(0xFF8E2F45), Color(0xFFF3E9D2)),
        AvatarPalette(12, "xanh-troi-trang", Color(0xFF5AB0F2), Color(0xFFFFFFFF)),
        AvatarPalette(13, "tim-dam-vang",    Color(0xFF5B3FA6), Color(0xFFF2C94C)),
        AvatarPalette(14, "xam-cam",         Color(0xFF6C757D), Color(0xFFFF8A3D)),
        AvatarPalette(15, "nau-kem",         Color(0xFF8B5E3C), Color(0xFFF3E9D2)),
    )

    val BASES: List<AvatarBaseColor> = listOf(
        AvatarBaseColor(0, "xanh-ni", Color(0xFF2E7D32)),
        AvatarBaseColor(1, "xam",     Color(0xFF6C757D)),
        AvatarBaseColor(2, "than",    Color(0xFF2B2B2B)),
        AvatarBaseColor(3, "cat",     Color(0xFFD8C6A0)),
        AvatarBaseColor(4, "navy",    Color(0xFF1C2A4A)),
        AvatarBaseColor(5, "do-sam",  Color(0xFF7A1F2B)),
        AvatarBaseColor(6, "trang",   Color(0xFFF5F5F0)),
        AvatarBaseColor(7, "tim",     Color(0xFF5B3FA6)),
    )

    val BgAppLight = Color(0xFFFAF9F5)
    val BgAppDark = Color(0xFF0E1116)
    val BgSurfaceLight = Color(0xFFFFFFFF)
    val BgSurfaceDark = Color(0xFF161B22)
    val TextPrimaryLight = Color(0xFF141413)
    val TextPrimaryDark = Color(0xFFE6EDF3)

    val Outline = Color(0xFF1A1D24)
    val RimLight = Color(0xFFD8DFE8)
    val SkinBase = Color(0xFFF4E5D2)
    val SkinShade = Color(0xFFDEC4A4)
    val SkinLeg = Color(0xFFEAD4BA)
    val GloveNeon = Color(0xFF39FF88)
    val GloveDark = Color(0xFF17B85A)
    val Gold = Color(0xFFFFD54A)
    val BootDark = Color(0xFF22262E)
    val BibOrange = Color(0xFFF28C28)

    fun stateColor(state: BotState, dark: Boolean): Color = when (state) {
        BotState.IDLE -> if (dark) Color(0xFF8B949E) else Color(0xFF9AA0A6)
        BotState.THINKING -> if (dark) Color(0xFFFFD166) else Color(0xFFF2B53C)
        BotState.WORKING -> if (dark) Color(0xFF58A6FF) else Color(0xFF2F6FD6)
        BotState.SUCCESS -> if (dark) Color(0xFF3FB950) else Color(0xFF2E9E5B)
        BotState.ERROR -> if (dark) Color(0xFFFF6B6B) else Color(0xFFD7263D)
        BotState.SLEEPING -> if (dark) Color(0xFF6E7681) else Color(0xFFB8BCC2)
    }

    fun evoGlow(dark: Boolean): Color = if (dark) Color(0xFFFFE082) else Color(0xFFFFD54A)
    fun evoMedalGold(dark: Boolean): Color = if (dark) Color(0xFFE6C15A) else Color(0xFFD4A73A)
    fun evoDust(dark: Boolean): Color = if (dark) Color(0xFF7D766B) else Color(0xFFA89F91)
}
