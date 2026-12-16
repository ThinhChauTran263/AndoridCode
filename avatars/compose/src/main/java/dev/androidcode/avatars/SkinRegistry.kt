package dev.androidcode.avatars

/**
 * Release-safe skin catalog mapping core [AvatarParams] onto public skins (Bible Section 3.6 & 9).
 *
 * SECURITY / IP RULE:
 * The 9 fan-inspired `internal-only` sets (`mu-*`, `s-*`, `w-*`) are STRICTLY excluded from
 * [RELEASE_SKINS] and must never be shipped in public builds.
 */
enum class SkinTier(val slug: String) {
    CORE("core"),
    FREE("free"),
    PREMIUM("premium"),
    SEASONAL("seasonal"),
}

data class SkinDefinition(
    val id: String,
    val titleVi: String,
    val tier: SkinTier,
    val members: List<String>,
    val representative: String,
) {
    /**
     * Deterministically maps a core [AvatarParams.figure] onto this skin's member roster
     * so switching skins never changes a bot's role identity (Bible Section 3.6).
     */
    fun resolveMemberSlug(params: AvatarParams): String {
        if (members.isEmpty()) return representative
        val idx = params.figure.ordinal % members.size
        return members[idx]
    }

    /**
     * Exact static WebP asset filename for this skin member & state (Bible Section 6.6).
     */
    fun webpAssetName(params: AvatarParams, sizePx: Int): String {
        val member = resolveMemberSlug(params)
        val st = params.effectiveState
        // Skins carry all 6 states on representative and idle on every member
        val effectiveMember = if (st == BotState.IDLE) member else representative
        return "avatar_${id}_${effectiveMember}_${st.slug}_${sizePx}.webp"
    }

    /** Relative path inside `assets/` for the static WebP export. */
    fun webpAssetPath(params: AvatarParams, sizePx: Int): String =
        "avatars/skins/${tier.slug}/${id}/export/webp/${webpAssetName(params, sizePx)}"

    /** Exact multi-frame looping Animated WebP filename (`192px`, API 28+ `AnimatedImageDrawable`). */
    fun webpAnimatedAssetName(params: AvatarParams): String =
        "avatar_${id}_${representative}_${params.effectiveState.slug}_192_anim.webp"

    /** Relative path inside `assets/` for the multi-frame looping Animated WebP export. */
    fun webpAnimatedAssetPath(params: AvatarParams): String =
        "avatars/skins/${tier.slug}/${id}/export/webp-animated/${webpAnimatedAssetName(params)}"

    /** Clean ringless actor WebP sprite filename (`256px`) for 60fps spring-physics & morph compositing. */
    fun actorAssetName(params: AvatarParams): String {
        val member = resolveMemberSlug(params)
        val st = params.effectiveState
        val effectiveMember = if (st == BotState.IDLE) member else representative
        return "actor_${id}_${effectiveMember}_${st.slug}_256.webp"
    }

    /** Relative path inside `assets/` for the clean ringless actor WebP sprite. */
    fun actorAssetPath(params: AvatarParams): String =
        "avatars/skins/${tier.slug}/${id}/export/actor/${actorAssetName(params)}"
}

object SkinRegistry {

    val INTERNAL_ONLY_PREFIXES = listOf("mu-", "s-", "w-")

    val FREE_SKINS: List<SkinDefinition> = listOf(
        SkinDefinition("gom-lam", "Gốm Lam", SkinTier.FREE, listOf("am-tra", "chum", "lo-la", "nghien-muc", "bat-nap", "ho-lo", "lu-huong", "ca-cham", "chuong", "chen-doi"), "am-tra"),
        SkinDefinition("giay-xep", "Giấy Xếp", SkinTier.FREE, listOf("hac-ngoac", "cao-lambda", "chim-mui-ten", "oc", "ech-cham-phay", "ca-voi-tilde", "tho-thang", "buom-gach", "rua-ngoac", "ca-chep-vo-cuc"), "hac-ngoac"),
        SkinDefinition("den-long", "Đèn Lồng", SkinTier.FREE, listOf("den-tron", "den-tru", "den-thoi", "den-sen", "den-sao", "den-trong", "den-cu-toi", "den-luc-giac", "den-ca", "den-trang"), "den-tron"),
        SkinDefinition("mach-sang", "Mạch Sáng", SkinTier.FREE, listOf("meo-mach", "chuon-chuon", "ca-ngua", "tac-ke", "cu", "sua", "cao", "oc", "chim-ruoi", "tinh-linh-sen"), "meo-mach"),
        SkinDefinition("the-thao", "Đồ Nghề", SkinTier.FREE, listOf("dong-ho", "bia-cung", "vot", "giay-chay", "qua-ta", "cau-long", "kinh-boi", "van-truot", "bong-chuyen", "coi"), "dong-ho"),
        SkinDefinition("thoi-tiet", "Trạm Khí Tượng", SkinTier.FREE, listOf("mat-troi", "may", "set", "giot-mua", "bong-tuyet", "loc-xoay", "cau-vong", "trang", "gio", "nhiet-ke"), "mat-troi"),
        SkinDefinition("thi-nghiem", "Phòng Giả Kim", SkinTier.FREE, listOf("binh-cau", "ong-nghiem", "noi-phu-thuy", "den-con", "kinh-hien-vi", "nam-cham", "da-triet-gia", "ong-chung-cat", "sach-cong-thuc", "binh-tam-giac"), "binh-cau"),
        SkinDefinition("ban-ve", "Bàn Vẽ Kỹ Thuật", SkinTier.FREE, listOf("but-chi", "thuoc", "compa", "dap-ghim", "kep-giay", "tay", "giay-note", "keo", "da-quang", "kep-buom"), "but-chi"),
        SkinDefinition("h-ascii", "Bóng Ma Phốt Pho", SkinTier.FREE, listOf("con-tro-nhap-nhay", "dau-root", "ke-grep", "tho-pipe", "bong-cron", "daemon", "ke-diff", "tho-go-roi", "nguoi-gac-firewall", "ke-ping"), "con-tro-nhap-nhay"),
    )

    val PREMIUM_SKINS: List<SkinDefinition> = listOf(
        SkinDefinition("son-mai", "Sơn Mài", SkinTier.PREMIUM, listOf("meo", "ca-chep", "rua", "hac", "rong-nho", "cu", "trau", "tho", "cao", "phuong"), "meo"),
        SkinDefinition("khoi-voxel", "Khối Voxel", SkinTier.PREMIUM, listOf("tac-ke", "te-te", "nghe", "chim-se", "sua", "cua", "tac-ke-hoa", "oc-sen", "ech-dam-sen", "voi-con"), "tac-ke"),
        SkinDefinition("tem-thu", "Tem Thư", SkinTier.PREMIUM, listOf("diec", "tac-ke", "meo", "trau", "rai-ca", "te-te", "gau-cho", "hong-hoang", "ca-chep", "vooc-cha-va"), "diec"),
        SkinDefinition("vu-tru", "Sứ Mệnh", SkinTier.PREMIUM, listOf("ten-lua", "xe-tu-hanh", "kinh-thien-van", "ve-tinh", "tram-khong-gian", "tau-do-bo", "khoang-tau", "mu-phi-hanh-gia", "tau-tham-do", "chao-ang-ten"), "ten-lua"),
        SkinDefinition("vo-thuat", "Võ Đường", SkinTier.PREMIUM, listOf("chao-vo", "da-bay", "the-tan", "do-don", "con", "thien", "doi-luyen", "hac-lap", "quat", "chat-gach"), "chao-vo"),
        SkinDefinition("co", "Kỳ Thủ", SkinTier.PREMIUM, listOf("vua", "hau", "xe", "tuong", "ma-khoi-l", "tot", "phao", "khien", "quan-su", "tot-trinh-sat"), "vua"),
        SkinDefinition("tham-tu", "Văn Phòng Thám Tử", SkinTier.PREMIUM, listOf("kinh-lup", "mu-phot", "bong-ao-khoac", "den-ban", "may-chu", "van-tay", "o-khoa", "bang-manh-moi", "den-pin", "phong-bi"), "kinh-lup"),
        SkinDefinition("roi-nuoc", "Thủy Đình", SkinTier.PREMIUM, listOf("chu-teu", "co-tien", "nguoi-cay", "ong-lai-do", "nguoi-cau", "linh-kieu", "nhac-cong", "co-hai-sen", "thay-do", "cau-be-tha-dieu"), "chu-teu"),
        SkinDefinition("xuc-xac", "Hội Phiêu Lưu", SkinTier.PREMIUM, listOf("phu-thuy-d20", "hiep-si-khien-d12", "thi-si-lute-d10", "cung-thu-d8", "hoc-gia-cuon-d6", "dao-tac-chia-d4", "tu-si-chen", "nguoi-dan-duong-ban-do", "den-dau", "la-ban"), "phu-thuy-d20"),
        SkinDefinition("via-he", "Phố Ẩm Thực", SkinTier.PREMIUM, listOf("xe-banh-mi", "ganh-pho", "xe-nuoc-mia", "xe-ca-phe", "noi-bun", "xe-xoi", "xe-kem", "tra-da", "bap-nuong", "noi-che"), "xe-banh-mi"),
        SkinDefinition("h-mask", "Mặt Nạ Neon", SkinTier.PREMIUM, listOf("mat-na-luc-giac", "mat-na-khe", "mat-na-vong", "mat-na-chu-thap", "mat-na-mach", "mat-na-khoa", "mat-na-khien", "mat-na-mat", "mat-na-trang", "mat-na-song"), "mat-na-luc-giac"),
        SkinDefinition("h-keycap", "Hội Phím Cơ", SkinTier.PREMIUM, listOf("phim-esc", "phim-enter", "phim-tab", "phim-space", "phim-mui-ten", "phim-khien", "phim-kinh-lup", "phim-tia-set", "phim-banh-rang", "phim-bo"), "phim-esc"),
        SkinDefinition("a-patch", "Phù Hiệu Thêu", SkinTier.PREMIUM, listOf("patch-mui-ten-vang", "patch-chu-thap", "patch-banh-rang", "patch-tia-chop", "patch-ong-nhom", "patch-hong-tam", "patch-ngoi-no", "patch-thung-hang", "patch-du", "patch-nui"), "patch-mui-ten-vang"),
        SkinDefinition("a-nvg", "Đội Mắt Đêm", SkinTier.PREMIUM, listOf("truong-nhom", "nguoi-dan-duong", "trinh-sat", "linh-thong-tin", "quan-y", "cong-binh", "eod", "quan-sat-vien", "nguoi-dieu-khien-drone", "hau-can"), "truong-nhom"),
    )

    val SEASONAL_PUBLIC_SKINS: List<SkinDefinition> = listOf(
        SkinDefinition("len-soi", "Len Sợi", SkinTier.SEASONAL, listOf("sau-commit", "muc-nhanh", "nhim-gai", "ngai-ngu", "bo-bug", "nam-sprite", "cuu-bong", "giun-khan", "oc-len", "doi-dem"), "sau-commit"),
        SkinDefinition("quan-su", "Biệt Đội", SkinTier.SEASONAL, listOf("chi-huy", "cong-binh", "trinh-sat", "linh-thong-tin", "quan-y", "canh-ve", "hau-can", "tang-mini", "drone", "xe-jeep"), "chi-huy"),
        SkinDefinition("dua-xe", "Đội Đua", SkinTier.SEASONAL, listOf("tay-dua", "ky-su-duong-dua", "thay-lop", "bang-pit", "vo-lang", "tiep-nhien-lieu", "den-xuat-phat", "co-le", "bam-gio", "tai-nghe-radio"), "tay-dua"),
        SkinDefinition("cuu-ho", "Đội Cứu Hộ", SkinTier.SEASONAL, listOf("xe-thang", "voi-rong", "tru-nuoc", "mu-doi-truong", "coi-hu", "binh-chua-chay", "phao", "cang", "riu-cuu-ho", "bo-dam"), "xe-thang"),
        SkinDefinition("bep", "Lữ Đoàn Bếp", SkinTier.SEASONAL, listOf("mu-bep-truong", "chao-wok", "noi-ham", "phoi", "thot", "muoi-nem", "coi-chay", "xung-hap", "bep-lo", "chuong-goi-mon"), "mu-bep-truong"),
        SkinDefinition("dan-nhac", "Dàn Nhạc", SkinTier.SEASONAL, listOf("dua-nhac-truong", "violon", "trong", "piano", "ken-trumpet", "saxophone", "harp", "dan-bau", "sao", "micro"), "dua-nhac-truong"),
        SkinDefinition("phim", "Đoàn Phim", SkinTier.SEASONAL, listOf("ghe-dao-dien", "bang-clapper", "may-quay", "spotlight", "micro-boom", "cuon-phim", "loa-cam-tay", "may-chieu", "keo-dung-phim", "kich-ban"), "ghe-dao-dien"),
        SkinDefinition("cong-truong", "Công Trường", SkinTier.SEASONAL, listOf("can-cau", "may-xuc", "xe-ui", "xe-lu", "xe-tron", "xe-ben", "non-bao-ho", "coc-tieu", "gian-giao", "may-khoan"), "can-cau"),
        SkinDefinition("tau-ngam", "Thủy Thủ Đoàn", SkinTier.SEASONAL, listOf("tau-ngam", "mu-lan", "chuong-lan", "kinh-tiem-vong", "sonar", "la-ban", "neo", "den-bien-sau", "banh-lai", "binh-duong-khi"), "tau-ngam"),
        SkinDefinition("hang-khong", "Phi Đội", SkinTier.SEASONAL, listOf("thap-dieu-khien", "may-bay-cho-khach", "may-bay-canh-quat", "truc-thang", "khinh-khi-cau", "tau-luon", "ong-gio", "den-duong-bang", "xe-hanh-ly", "khi-cau-zeppelin"), "thap-dieu-khien"),
        SkinDefinition("tarot", "Bộ Bài Arcana", SkinTier.SEASONAL, listOf("ngoi-sao", "thap", "mat-trang", "mat-troi", "dua-phep", "chen", "banh-xe", "den-long", "chia-khoa", "cuon-giay"), "ngoi-sao"),
        SkinDefinition("than-thoai", "Truyền Thuyết", SkinTier.SEASONAL, listOf("thanh-giong", "son-tinh", "thuy-tinh", "chu-cuoi", "mai-an-tiem", "thach-sanh", "co-tam", "nu-tuong", "ong-do", "tao-quan"), "thanh-giong"),
        SkinDefinition("rap-xiec", "Rạp Xiếc Giấy", SkinTier.SEASONAL, listOf("mu-quan-tro", "leu-xiec", "chuy-tung-hung", "xe-mot-banh", "vong-nhay", "bong-thang-bang", "mat-na-hai", "mat-na-bi", "du-day", "dai-bac"), "mu-quan-tro"),
        SkinDefinition("vuon", "Vườn Kính", SkinTier.SEASONAL, listOf("bonsai", "xuong-rong", "trau-ba", "sen", "duong-xi", "reu-cau", "tre", "huong-duong", "nap-am", "sen-da"), "bonsai"),
        SkinDefinition("kien-truc", "Phố Mô Hình", SkinTier.SEASONAL, listOf("toa-choc-troi", "nha-ong", "nha-san", "hai-dang", "thap-dong-ho", "mai-vom", "cau-vom", "chua-tang", "dai-quan-sat", "coi-xay-gio"), "toa-choc-troi"),
        SkinDefinition("mecha", "Phi Công Mecha", SkinTier.SEASONAL, listOf("mecha-chi-huy", "mecha-ky-thuat", "mecha-trinh-sat", "mecha-hacker", "mecha-khien", "mecha-toc-do", "mecha-van-tai", "mecha-y-te", "mecha-radar", "mecha-hang-nang"), "mecha-chi-huy"),
        SkinDefinition("h-glitch", "Hồ Ma Glitch", SkinTier.SEASONAL, listOf("lang-tru", "cau-luoi", "khoi-lap-phuong", "vong-xuyen", "kim-tu-thap", "xoan-kep", "manh-vo", "tia-quet", "cong", "hat-nhan"), "lang-tru"),
        SkinDefinition("h-heist", "Băng Phá Két", SkinTier.SEASONAL, listOf("ong-ban-ve", "bo-mo-khoa", "the-tu", "mat-so-ket", "moc-day", "usb", "tai-nghe", "den-pin", "gang-tay", "tui-do"), "ong-ban-ve"),
        SkinDefinition("h-bbs", "Phreaker 1985", SkinTier.SEASONAL, listOf("modem", "dia-mem", "bot-dien-thoai", "cassette", "can-dieu-khien", "bo-ghep-am", "may-nhan-tin", "dia-cd", "laptop-doi-dau", "ang-ten"), "modem"),
        SkinDefinition("a-poster", "Áp Phích 1943", SkinTier.SEASONAL, listOf("trung-si", "quan-y", "cong-binh", "linh-thong-tin", "trinh-sat", "xa-thu-chinh-xac-khong-sung-ong-nhom", "ra-pha-bom-eod", "hau-can", "linh-du", "tho-may"), "trung-si"),
        SkinDefinition("a-dogtag", "Thẻ Bài", SkinTier.SEASONAL, listOf("the-mui-ten", "the-chu-thap", "the-co-le", "the-song", "the-kinh-lup", "the-hong-tam", "the-tia-lua", "the-hop", "the-khien", "the-la-ban"), "the-mui-ten"),
        SkinDefinition("a-convoy", "Đoàn Xe Đúc", SkinTier.SEASONAL, listOf("xe-boc-thep", "jeep", "truc-thang", "xe-tang-tron", "xe-tai", "may-bay-canh-quay", "xe-cuu-thuong", "thung-tiep-te", "xuong", "xe-cau"), "xe-boc-thep"),
        SkinDefinition("a-kit", "Ba Lô Dã Chiến", SkinTier.SEASONAL, listOf("mu-sat", "radio", "la-ban", "ban-do", "ong-nhom", "hop-cuu-thuong", "dao-da-nang", "den-pin", "bi-dong", "mre"), "mu-sat"),
    )

    /** All 46 release-safe public skins (9 Free + 14 Premium + 23 Seasonal; ZERO internal-only sets). */
    val RELEASE_SKINS: List<SkinDefinition> = FREE_SKINS + PREMIUM_SKINS + SEASONAL_PUBLIC_SKINS

    private val byId: Map<String, SkinDefinition> = RELEASE_SKINS.associateBy { it.id }

    fun findReleaseSkin(skinId: String): SkinDefinition? = byId[skinId]

    fun isInternalOnlySkin(skinId: String): Boolean =
        INTERNAL_ONLY_PREFIXES.any { skinId.startsWith(it) }
}
