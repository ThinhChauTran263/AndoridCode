# -*- coding: utf-8 -*-
"""v2 skin table: every set = 3 main colours + visor/glow + material + pattern + hat/emblem cycle.
Members are themed bots on the shared skeleton (botv2.compose); theme comes from keyword maps on
the member slug. This file is also exported to tokens/v2-skins.json for the Kotlin runtime."""
from botv2 import fit_body, shade, lum, contrast, INK

V = "#151A22"
SETS = {
 # slug: (tier, colours, visor, glow, material, pattern, hat cycle, emblem cycle)
 "doi-hinh":   ("core", ["#FF7F6E", "#1F9EA8", "#2F6FD6"], V, "#9DF7FF", "gloss", "stripes", [], []),
 "ban-ve":     ("free", ["#2F6FD6", "#F2B53C", "#5C6B7A"], V, "#BFE3FF", "paper", "check", ["beret", "visorcap", "headband", "cap", "goggles", "antenna"], ["pencil", "ruler"]),
 "den-long":   ("free", ["#E23B3B", "#F2B53C", "#B0306A"], V, "#FFE08A", "paper", "hoops", ["lantern", "star", "moon", "flame", "crown", "bow"], ["sun", "star"]),
 "giay-xep":   ("free", ["#4AA3DF", "#F28C28", "#6FBF73"], V, "#FFFFFF", "paper", "sash", ["wings", "crest", "cat_ears", "horns", "flag", "cone"], ["arrow", "leaf"]),
 "gom-lam":    ("free", ["#2F5DA8", "#3E7CC4", "#6A8CC2"], V, "#D6ECFF", "ceramic", "plain", ["bun", "lantern", "crown", "halo", "sprout", "cone"], ["flower", "wave"]),
 "h-ascii":    ("free", ["#2BA84A", "#1E7A3A", "#5BC26A"], "#050806", "#7CFF9B", "pixel", "plain", ["antenna", "mohawk", "headphones", "twin_antenna", "keycap", "goggles"], ["terminal", "bug"]),
 "mach-sang":  ("free", ["#1F9EA8", "#7B4FD6", "#2F6FD6"], V, "#7CF5FF", "neon", "stripes", ["cat_ears", "twin_antenna", "wings", "horns", "antenna", "halo"], ["chip", "bolt"]),
 "the-thao":   ("free", ["#F28C28", "#2F6FD6", "#2E9E5B"], V, "#FFFFFF", "gloss", "stripes", ["headband", "cap", "visorcap", "goggles", "helmet", "flag"], ["target", "star"]),
 "thi-nghiem": ("free", ["#6C5CE7", "#2E9E5B", "#1F9EA8"], V, "#B8FFDA", "gloss", "plain", ["goggles", "cone", "antenna", "mortar", "sprout", "bolt"], ["drop", "spark"]),
 "thoi-tiet":  ("free", ["#5AB0F2", "#F2B53C", "#7A8CA3"], V, "#FFFFFF", "clay", "plain", ["sun", "cloud", "bolt", "drop", "moon", "beanie"], ["sun", "cloud"]),
 "a-nvg":      ("premium", ["#5B6B4E", "#8A6F45", "#4E6E8E"], V, "#9CFF7A", "matte", "plain", ["goggles", "helmet", "headphones", "radar", "cap", "antenna"], ["compass", "eye"]),
 "a-patch":    ("premium", ["#6B7F4F", "#B5833C", "#4E6E8E"], V, "#FFD86B", "fabric", "plain", ["cap", "beret", "headband", "helmet", "flag", "star"], ["arrow", "shield"]),
 "co":         ("premium", ["#3A3F47", "#C9A46A", "#8E2F45"], V, "#FFFFFF", "lacquer", "check", ["crown", "crest", "tophat", "halo", "flag", "cone"], ["pawn", "rook"]),
 "h-keycap":   ("premium", ["#7B4FD6", "#F06CA8", "#2F6FD6"], V, "#FFFFFF", "gloss", "plain", ["keycap"], ["arrow", "bolt"]),
 "h-mask":     ("premium", ["#4A5260", "#1F9EA8", "#8E2F45"], "#0A0C10", "#FF6B8A", "matte", "plain", ["horns", "cat_ears", "mohawk", "crest", "antenna", "halo"], ["mask", "hex"]),
 "khoi-voxel": ("premium", ["#4CAF50", "#F2B53C", "#5AB0F2"], V, "#FFFFFF", "pixel", "check", ["ears_round", "cat_ears", "sprout", "twin_antenna", "horns", "wings"], ["box", "leaf"]),
 "roi-nuoc":   ("premium", ["#C8553D", "#2E86AB", "#D9A33A"], V, "#FFF1C2", "lacquer", "hoops", ["nonla", "bun", "headband", "flower", "fedora", "flag"], ["wave", "flower"]),
 "son-mai":    ("premium", ["#9A2232", "#3A2E2A", "#B08A3A"], V, "#FFD86B", "lacquer", "plain", ["cat_ears", "wings", "horns", "crest", "ears_round", "flower"], ["moon", "flower"]),
 "tem-thu":    ("premium", ["#D96C4A", "#3F8EA8", "#6A9F4A"], V, "#FFFFFF", "paper", "dots", ["wings", "cat_ears", "ears_round", "horns", "crest", "sprout"], ["star", "heart"]),
 "tham-tu":    ("premium", ["#8B5E3C", "#5C6B7A", "#B08D57"], V, "#FFE7A3", "matte", "check", ["fedora", "beret", "tophat", "cap", "goggles", "lantern"], ["magnifier", "key"]),
 "via-he":     ("premium", ["#F2B53C", "#E2553B", "#2E9E5B"], V, "#FFFFFF", "gloss", "stripes", ["nonla", "cap", "headband", "beanie", "chef", "bun"], ["bowl", "cup"]),
 "vo-thuat":   ("premium", ["#C0392B", "#3A3F47", "#D9A33A"], V, "#FFFFFF", "matte", "sash", ["headband", "bun", "crest", "nonla", "mohawk", "halo"], ["star", "shield"]),
 "vu-tru":     ("premium", ["#3D5A98", "#F28C28", "#7A8CA3"], V, "#9DF7FF", "gloss", "plain", ["dome", "radar", "antenna", "propeller", "star", "twin_antenna"], ["rocket", "planet"]),
 "xuc-xac":    ("premium", ["#7B4FD6", "#C0392B", "#2E9E5B"], V, "#FFE08A", "gloss", "dots", ["die", "cone", "crest", "fedora", "lantern", "halo"], ["pips", "shield"]),
 "a-convoy":   ("seasonal", ["#6B7F4F", "#A8763E", "#3F6E8F"], V, "#FFD86B", "matte", "plain", ["helmet", "radar", "propeller", "cap", "antenna", "headphones"], ["wheel", "box"]),
 "a-dogtag":   ("seasonal", ["#7D8792", "#5B6B4E", "#B08A3A"], V, "#BFFFD0", "metal", "plain", ["cap", "helmet", "headband", "antenna", "goggles", "beret"], ["arrow", "shield"]),
 "a-kit":      ("seasonal", ["#5B6B4E", "#B08A3A", "#3F6E8F"], V, "#FFE7A3", "fabric", "plain", ["helmet", "radar", "goggles", "cap", "lantern", "headband"], ["compass", "box"]),
 "a-poster":   ("seasonal", ["#B5533C", "#3F5E4A", "#C7A23A"], V, "#FFF1C2", "paper", "sash", ["cap", "helmet", "beret", "headphones", "goggles", "star"], ["star", "arrow"]),
 "bep":        ("seasonal", ["#E2553B", "#D9A33A", "#2E9E5B"], V, "#FFFFFF", "gloss", "check", ["chef", "bun", "headband", "beanie", "flame", "cap"], ["bowl", "flame"]),
 "cong-truong":("seasonal", ["#E8A317", "#F28C28", "#5C6B7A"], V, "#FFFFFF", "gloss", "hoops", ["hardhat"], ["wrench", "gear"]),
 "cuu-ho":     ("seasonal", ["#D7263D", "#E8A317", "#2F6FD6"], V, "#FFFFFF", "gloss", "hoops", ["helmet", "hardhat", "cap", "radar", "headphones", "antenna"], ["drop", "shield"]),
 "dan-nhac":   ("seasonal", ["#7B4FD6", "#B08A3A", "#1F9EA8"], V, "#FFE7A3", "lacquer", "plain", ["note", "headphones", "tophat", "beret", "bow", "star"], ["note", "star"]),
 "dua-xe":     ("seasonal", ["#D7263D", "#2F6FD6", "#E8A317"], V, "#FFFFFF", "gloss", "check", ["helmet", "visorcap", "headphones", "cap", "flag", "goggles"], ["wheel", "bolt"]),
 "h-bbs":      ("seasonal", ["#3E8E7E", "#B08A3A", "#7A8CA3"], "#06100C", "#FFB347", "pixel", "plain", ["antenna", "radar", "headphones", "twin_antenna", "keycap", "goggles"], ["terminal", "chip"]),
 "h-glitch":   ("seasonal", ["#F06CA8", "#1F9EA8", "#7B4FD6"], V, "#FFFFFF", "neon", "stripes", ["crest", "mohawk", "horns", "halo", "star", "bolt"], ["hex", "spark"]),
 "h-heist":    ("seasonal", ["#4A5260", "#5C6B7A", "#C0392B"], "#0A0C10", "#FFD86B", "matte", "plain", ["beanie", "headphones", "goggles", "cap", "fedora", "antenna"], ["key", "lock"]),
 "hang-khong": ("seasonal", ["#2F6FD6", "#7A8CA3", "#F28C28"], V, "#FFFFFF", "gloss", "stripes", ["goggles", "propeller", "cap", "wings", "radar", "headphones"], ["arrow", "cloud"]),
 "kien-truc":  ("seasonal", ["#B08D57", "#5C6B7A", "#C0392B"], V, "#FFFFFF", "matte", "check", ["hardhat", "beret", "tophat", "crest", "flag", "radar"], ["house", "ruler"]),
 "len-soi":    ("seasonal", ["#E07A5F", "#5E9C84", "#C79A4B"], V, "#FFFFFF", "fabric", "hoops", ["beanie", "cat_ears", "ears_round", "twin_antenna", "bow", "sprout"], ["heart", "bug"]),
 "mecha":      ("seasonal", ["#5C6B7A", "#F28C28", "#2F6FD6"], V, "#9DF7FF", "metal", "plain", ["helmet", "radar", "twin_antenna", "crest", "antenna", "gear"], ["gear", "bolt"]),
 "phim":       ("seasonal", ["#C0392B", "#4A5260", "#D9A33A"], V, "#FFF1C2", "gloss", "plain", ["beret", "headphones", "visorcap", "tophat", "star", "cap"], ["film", "camera"]),
 "quan-su":    ("seasonal", ["#5B6B4E", "#9C7A45", "#4E6E8E"], V, "#FFD86B", "matte", "plain", ["helmet", "cap", "beret", "headphones", "radar", "goggles"], ["star", "compass"]),
 "rap-xiec":   ("seasonal", ["#D7263D", "#E8A317", "#2F6FD6"], V, "#FFFFFF", "gloss", "stripes", ["tophat", "cone", "star", "bow", "crown", "propeller"], ["star", "spark"]),
 "tarot":      ("seasonal", ["#5B3FA6", "#B08A3A", "#2C4A7A"], V, "#FFE7A3", "lacquer", "plain", ["star", "moon", "sun", "crown", "halo", "lantern"], ["eye", "moon"]),
 "tau-ngam":   ("seasonal", ["#E8A317", "#1F6F8B", "#5C6B7A"], V, "#9DF7FF", "metal", "plain", ["periscope", "dome", "radar", "lantern", "antenna", "helmet"], ["anchor", "compass"]),
 "than-thoai": ("seasonal", ["#C0392B", "#2E86AB", "#B08A3A"], V, "#FFF1C2", "lacquer", "plain", ["crest", "bun", "halo", "crown", "nonla", "flower"], ["wave", "spark"]),
 "vuon":       ("seasonal", ["#2E9E5B", "#8B5E3C", "#C79A4B"], V, "#FFFFFF", "clay", "plain", ["sprout", "flower", "nonla", "sun", "beanie", "drop"], ["leaf", "flower"]),
 # internal-only fan-inspired sets: original shapes, no crests, no names, never released
 "mu-quy-do":      ("internal", ["#C62828", "#2B2B2B", "#D9A33A"], V, "#FFFFFF", "gloss", "plain", [], []),
 "mu-huy-hieu":    ("internal", ["#C62828", "#2B2B2B", "#D9A33A"], V, "#FFE08A", "lacquer", "plain", ["horns", "crown", "cap", "headband", "flame", "star"], ["star", "whistle"]),
 "mu-chuong-trinh":("internal", ["#C62828", "#3A3F47", "#D9A33A"], V, "#FFFFFF", "paper", "hoops", [], []),
 "s-comic":        ("internal", ["#2F6FD6", "#D7263D", "#2E9E5B"], V, "#FFFFFF", "gloss", "plain", ["crest", "halo", "horns", "goggles", "bolt", "star"], ["shield", "bolt"]),
 "s-emblem":       ("internal", ["#7B4FD6", "#B08A3A", "#1F9EA8"], V, "#FFE7A3", "metal", "plain", ["crest", "crown", "helmet", "horns", "halo", "star"], ["hex", "star"]),
 "s-vinyl":        ("internal", ["#1F9EA8", "#7B4FD6", "#E8A317"], V, "#FFFFFF", "clay", "plain", ["crest", "goggles", "halo", "helmet", "horns", "antenna"], ["hex", "shield"]),
 "w-chibi":        ("internal", ["#5B3FA6", "#8E2F45", "#B08A3A"], V, "#FFE7A3", "clay", "plain", ["cone", "mortar", "fedora", "crown", "goggles", "flower"], ["star", "moon"]),
 "w-grimoire":     ("internal", ["#3D3270", "#8E2F45", "#B08A3A"], V, "#FFE7A3", "lacquer", "plain", ["cone", "mortar", "fedora", "crown", "goggles", "flower"], ["scroll", "moon"]),
 "w-objects":      ("internal", ["#5B3FA6", "#2E86AB", "#B08A3A"], V, "#FFE7A3", "gloss", "plain", ["cone", "crown", "lantern", "star", "moon", "propeller"], ["scroll", "key"]),
}

# keyword -> hat (whole-token match on the member slug, first hit wins)
HAT_KW = [
 ("mu-bep-truong", "chef"), ("non-bao-ho", "hardhat"), ("mu-phi-hanh-gia", "dome"), ("mu-lan", "dome"), ("chuong-lan", "dome"),
 ("kinh-tiem-vong", "periscope"), ("tau-ngam", "periscope"), ("mu-sat", "helmet"), ("mu-phot", "fedora"), ("mu-quan-tro", "cone"),
 ("mu-doi-truong", "helmet"), ("mu-qua-kho", "cone"), ("mu-phan-loai", "cone"), ("mu-sung-quy", "horns"),
 ("tai-nghe", "headphones"), ("micro", "headphones"), ("bo-dam", "radar"), ("radio", "radar"), ("sonar", "radar"), ("radar", "radar"),
 ("ang-ten", "radar"), ("ve-tinh", "radar"), ("thap-dieu-khien", "radar"), ("linh-thong-tin", "headphones"),
 ("truc-thang", "propeller"), ("canh-quat", "propeller"), ("canh-quay", "propeller"), ("drone", "propeller"), ("chuon-chuon", "propeller"),
 ("phu-thuy", "cone"), ("dua-phep", "cone"), ("leu-xiec", "cone"), ("ten-lua", "cone"), ("hieu-truong", "cone"),
 ("vua", "crown"), ("hau", "crown"), ("chi-huy", "crown"), ("truong-nhom", "crown"), ("doi-truong", "crown"), ("cup", "crown"),
 ("kinh-lup", "fedora"), ("ghe-dao-dien", "beret"), ("dua-nhac-truong", "tophat"), ("ong-do", "mortar"), ("thay-do", "mortar"),
 ("meo", "cat_ears"), ("cao", "cat_ears"), ("ho", "cat_ears"), ("tho", "cat_ears"), ("gau", "ears_round"), ("voi", "ears_round"),
 ("te-te", "ears_round"), ("vooc", "ears_round"), ("chuot", "ears_round"), ("trau", "horns"), ("rong", "horns"), ("de", "horns"),
 ("oc", "twin_antenna"), ("sau", "twin_antenna"), ("bo", "twin_antenna"), ("buom", "twin_antenna"), ("giun", "twin_antenna"),
 ("bonsai", "sprout"), ("trau-ba", "sprout"), ("duong-xi", "sprout"), ("reu", "sprout"), ("tre", "sprout"), ("xuong-rong", "sprout"),
 ("nap-am", "sprout"), ("sen-da", "sprout"), ("nguoi-cay", "sprout"), ("co-thao-duoc", "sprout"), ("nam", "sprout"),
 ("huong-duong", "sun"), ("sen", "flower"), ("co-tien", "bun"), ("co-tam", "flower"), ("co-hai", "flower"),
 ("lua", "flame"), ("cu-toi", "flame"), ("bep-lo", "flame"), ("coi-chay", "flame"), ("phao-khoi", "flame"), ("dai-bac", "flame"),
 ("den", "lantern"), ("mat-troi", "sun"), ("mat-trang", "moon"), ("trang", "moon"), ("dem", "moon"),
 ("may", "cloud"), ("gio", "cloud"), ("loc-xoay", "cloud"), ("giot-mua", "drop"), ("tru-nuoc", "drop"), ("voi-rong", "drop"),
 ("set", "bolt"), ("tia-set", "bolt"), ("tia-chop", "bolt"), ("sao", "star"), ("ngoi-sao", "star"), ("huy-hieu", "star"),
 ("mecha", "helmet"), ("tay-dua", "helmet"), ("giap", "crest"), ("xe-boc-thep", "helmet"), ("xe-tang", "helmet"),
 ("kinh", "goggles"), ("nvg", "goggles"), ("vo", "headband"), ("da-bay", "headband"), ("the-tan", "headband"),
 ("len", "beanie"), ("cuu-bong", "beanie"), ("nhim", "mohawk"),
 ("hoc-gia", "mortar"), ("sach", "mortar"), ("triet-gia", "mortar"), ("huynh-truong", "mortar"), ("thu-thu", "mortar"),
 ("ganh-pho", "nonla"), ("nguoi-cau", "nonla"), ("ong-lai-do", "nonla"), ("chu-teu", "bun"), ("cau-be", "bun"), ("mai-an-tiem", "nonla"),
 ("phim", "keycap"), ("banh-rang", "gear"), ("ky-su", "gear"), ("ky-thuat", "gear"), ("tho-may", "gear"),
 ("violon", "note"), ("trong", "note"), ("piano", "note"), ("ken", "note"), ("saxophone", "note"), ("harp", "note"), ("dan-bau", "note"),
 ("lute", "note"), ("xuc-xac", "die"), ("d20", "die"), ("d12", "die"), ("d10", "die"), ("d8", "die"), ("d6", "die"), ("d4", "die"),
 ("kep-buom", "bow"), ("thien", "halo"), ("tu-si", "halo"), ("tinh-linh", "halo"),
 ("hac", "wings"), ("chim", "wings"), ("phuong", "wings"), ("hong-hoang", "wings"), ("may-bay", "wings"),
 ("co-le", "flag"), ("den-xuat-phat", "flag"), ("hiep-si", "crest"), ("thanh-giong", "crest"), ("son-tinh", "crest"), ("khien", "crest"),
 ("nu-tuong", "crest"), ("thuy-tinh", "crest"), ("spotlight", "visorcap"), ("may-quay", "visorcap"),
 ("can-cau", "hardhat"), ("may-xuc", "hardhat"), ("may-khoan", "hardhat"), ("gian-giao", "hardhat"), ("cong-binh", "hardhat"),
 ("chao-vo", "headband"), ("chef", "chef"), ("noi", "chef"), ("chao", "chef"), ("thot", "chef"),
 ("eod", "helmet"), ("quan-y", "cap"), ("trinh-sat", "goggles"), ("canh-ve", "helmet"), ("hau-can", "cap"),
 ("dinh-ba", "horns"), ("hlv", "headphones"), ("thu-mon", "visorcap"), ("trung-ve", "helmet"), ("tien-dao", "flame"),
]

EMB_KW = [
 ("kinh-lup", "magnifier"), ("ke-grep", "magnifier"), ("kinh-hien-vi", "magnifier"), ("van-tay", "magnifier"),
 ("co-le", "wrench"), ("thay-lop", "wrench"), ("tho-may", "wrench"), ("sua", "wrench"), ("cong-binh", "wrench"), ("dao-da-nang", "wrench"),
 ("but-chi", "pencil"), ("kich-ban", "pencil"), ("so-tay", "pencil"), ("giay-note", "pencil"),
 ("thuoc", "ruler"), ("compa", "ruler"), ("ong-ban-ve", "ruler"), ("kep-giay", "box"), ("dap-ghim", "box"), ("keo", "spark"), ("da-quang", "bolt"), ("tay", "pencil"),
 ("quan-y", "plus"), ("cuu-thuong", "plus"), ("y-te", "plus"), ("chu-thap", "plus"),
 ("tia-set", "bolt"), ("tia-chop", "bolt"), ("set", "bolt"), ("tia-lua", "bolt"),
 ("banh-rang", "gear"), ("ky-thuat", "gear"), ("ky-su", "gear"),
 ("tot", "pawn"), ("vua", "crown"), ("hau", "crown"), ("ma", "knight"), ("xe", "rook"), ("tuong", "rook"), ("phao", "target"),
 ("lua", "flame"), ("bep-lo", "flame"), ("coi-chay", "flame"), ("binh-chua-chay", "flame"),
 ("violon", "note"), ("trong", "note"), ("piano", "note"), ("ken", "note"), ("saxophone", "note"), ("harp", "note"), ("dan-bau", "note"), ("micro", "note"), ("lute", "note"),
 ("mat", "eye"), ("trinh-sat", "eye"), ("quan-sat", "eye"), ("chia-khoa", "key"), ("mo-khoa", "key"), ("khoa", "lock"),
 ("khien", "shield"), ("canh-ve", "shield"), ("mui-ten", "arrow"), ("cung-thu", "arrow"), ("cung", "arrow"),
 ("la-ban", "compass"), ("ban-do", "compass"), ("dan-duong", "compass"), ("neo", "anchor"), ("banh-lai", "anchor"),
 ("xuc-xac", "pips"), ("mat-trang", "moon"), ("trang", "moon"), ("dem", "moon"), ("mat-troi", "sun"), ("may", "cloud"), ("gio", "cloud"),
 ("bong-tuyet", "snow"), ("song", "wave"), ("sonar", "wave"), ("cuon-phim", "film"), ("keo-dung-phim", "film"), ("may-chieu", "film"),
 ("may-quay", "camera"), ("clapper", "film"), ("con-tro", "terminal"), ("root", "terminal"), ("laptop", "terminal"), ("cron", "terminal"),
 ("daemon", "terminal"), ("diff", "terminal"), ("pipe", "terminal"), ("ping", "wave"), ("firewall", "shield"),
 ("bug", "bug"), ("commit", "bug"), ("ten-lua", "rocket"), ("do-bo", "rocket"), ("ve-tinh", "planet"), ("tham-do", "planet"), ("thien-van", "planet"),
 ("chen", "cup"), ("ca-phe", "cup"), ("tra", "cup"), ("nuoc-mia", "cup"), ("noi", "bowl"), ("chao", "bowl"), ("bun", "bowl"), ("che", "bowl"), ("xoi", "bowl"),
 ("sen", "flower"), ("hoa", "flower"), ("huong-duong", "sun"), ("nha", "house"), ("toa", "house"), ("chua", "house"), ("thap", "house"), ("hai-dang", "house"),
 ("chip", "chip"), ("mach", "chip"), ("usb", "chip"), ("dia", "chip"), ("modem", "chip"), ("cassette", "chip"),
 ("luc-giac", "hex"), ("lang-tru", "hex"), ("hong-tam", "target"), ("bia", "target"), ("xa-thu", "target"),
 ("thung", "box"), ("hop", "box"), ("tui", "box"), ("tiep-te", "box"), ("hanh-ly", "box"), ("mre", "box"),
 ("banh-xe", "wheel"), ("vo-lang", "wheel"), ("mot-banh", "wheel"), ("xe-tai", "wheel"), ("jeep", "wheel"),
 ("mat-na", "mask"), ("cuon-giay", "scroll"), ("phong-bi", "scroll"), ("la-thu", "scroll"), ("sach", "scroll"),
 ("sao", "star"), ("ngoi-sao", "star"), ("coi", "whistle"), ("gang", "glove"), ("tim", "heart"), ("bonsai", "leaf"), ("tre", "leaf"), ("la", "leaf"),
 ("giot", "drop"), ("nuoc", "drop"), ("binh", "drop"), ("ong-nghiem", "drop"),
]

def _has(slug, kw):
    return f"-{kw}-" in f"-{slug}-"

CHESS_HAT = {"vua": "crown", "hau": "halo", "xe": "crest", "tuong": "tophat", "ma-khoi-l": "horns", "tot": "cap", "phao": "flame", "khien": "helmet", "quan-su": "beret", "tot-trinh-sat": "goggles"}
CHESS_EMB = {"vua": "crown", "hau": "crown", "xe": "rook", "tuong": "hex", "ma-khoi-l": "knight", "tot": "pawn", "phao": "target", "khien": "shield", "quan-su": "star", "tot-trinh-sat": "eye"}
CHESS_ONLY = {"vua", "hau", "xe", "tuong", "ma", "tot", "phao"}

def kw_lookup(slug, table):
    for kw, v in sorted(table, key=lambda kv: -len(kv[0])):
        if kw in CHESS_ONLY:
            continue
        if _has(slug, kw):
            return v
    return None

CORE = {
 # figure: (palette primary, secondary, hat, emblem/number)
 "thu-mon": ("#2E9E5B", "#F2F2EA", "visorcap", 1),
 "trung-ve": ("#1F9EA8", "#161A1D", "helmet", 4),
 "hau-ve-canh": ("#5AB0F2", "#F2F2EA", "headband", 2),
 "tien-ve-phong-ngu": ("#2F6FD6", "#F2C94C", "mohawk", 6),
 "tien-ve-kien-thiet": ("#5B3FA6", "#F2C94C", "antenna", 8),
 "tien-ve-canh": ("#F06CA8", "#3A3F47", "wings", 7),
 "tien-ve-tan-cong": ("#D9B54A", "#1C2A4A", "star", 10),
 "tien-dao": ("#F28C28", "#2B2B2B", "flame", 9),
 "doi-truong": ("#FF7F6E", "#FFF1D6", "crown", 5),
 "du-bi": ("#6C757D", "#FF8A3D", "beanie", 12),
 "trong-tai": ("#2B2F36", "#F2B53C", "cap", "whistle"),
 "tro-ly-trong-tai": ("#2B2F36", "#F2B53C", "flag", "whistle"),
 "huan-luyen-vien": ("#333A46", "#D8C6A0", "headphones", "scroll"),
 "tro-ly-hlv": ("#333A46", "#58A6FF", "radar", "scroll"),
}

def _acc_for(head, cand):
    c = fit_body(cand)
    if contrast(c, head) < 1.6:
        c = shade(c, 0.25 if lum(head) < 0.2 else -0.25)
    return c

# (head, jersey) colour pairs over the 3 set colours + 1 derived tint: 10 members -> 10 distinct pairs
PAIRS = [(0, 1), (1, 2), (2, 0), (3, 1), (0, 2), (1, 0), (2, 1), (3, 2), (1, 3), (2, 3)]

def member_spec(set_slug, member, index):
    tier, cols, visor, glow, material, pattern, hats, embs = SETS[set_slug]
    spec = dict(visor=visor, glow=glow, material=material, pattern=pattern, rod="#B8C0CC", grip="#5C6675", badge="#FFFFFF", badge_ink=INK, acc2="#FFFFFF")
    number = None
    if set_slug == "doi-hinh":
        p, s, hat, emb = CORE[member]
        head = fit_body(p)
        jersey = fit_body(s)
        spec.update(head=head, jersey=jersey, hat=hat, pattern=["plain", "stripes", "hoops", "sash", "halves", "chevron"][index % 6])
        if isinstance(emb, int):
            number, emblem = emb, None
        else:
            emblem = emb
        acc = _acc_for(head, s if 0.05 < lum(s) < 0.6 else ("#F2C94C" if lum(head) < 0.25 else "#1C2A4A"))
    elif set_slug in ("mu-quy-do", "mu-chuong-trinh"):
        head = fit_body(cols[index % 2 == 0 and 0 or 0])
        jersey = fit_body(cols[0] if index % 3 else cols[1])
        roles = ["visorcap", "helmet", "headband", "headband", "helmet", "crown", "antenna", "wings", "star", "flame", "beanie", "headphones"]
        hat = roles[index % len(roles)]
        spec.update(head=head, jersey=jersey, hat=hat)
        number = (index + 1) if index < 11 else None
        emblem = None if number else "whistle"
        acc = _acc_for(head, cols[2])
        spec["pattern"] = "plain" if set_slug == "mu-quy-do" else "hoops"
    else:
        cols4 = cols + [shade(fit_body(cols[0]), 0.16 if lum(fit_body(cols[0])) < 0.2 else -0.16)]
        hi, ji = PAIRS[index % len(PAIRS)]
        head = fit_body(cols4[hi])
        jersey = fit_body(cols4[ji])
        if set_slug == "co":
            hat, emblem = CHESS_HAT.get(member, hats[index % len(hats)]), CHESS_EMB.get(member, embs[index % len(embs)])
        else:
            hat = kw_lookup(member, HAT_KW) or hats[index % len(hats)]
            emblem = kw_lookup(member, EMB_KW) or embs[index % len(embs)]
        acc = _acc_for(head, cols[[k for k in (2, 0, 1) if k not in (hi, ji)][0]])
        spec.update(head=head, jersey=jersey, hat=hat)
    spec["pattern_col"] = shade(spec["jersey"], -0.12 if lum(spec["jersey"]) > 0.12 else 0.14)
    spec.update(acc=acc, emblem=emblem, number=number, foot=shade(spec["jersey"], -0.18))
    if material == "lacquer":
        spec["acc2"] = "#E8C15A"
    return spec

def dedupe_hats(set_slug, members):
    """members of one set must not share (hat, head colour): bump hat along the set cycle on collision."""
    tier, cols, *_rest = SETS[set_slug]
    hats = SETS[set_slug][6] or ["antenna", "cap", "headband", "beanie", "star", "helmet"]
    seen = set()
    out = []
    for i, m in enumerate(members):
        sp = member_spec(set_slug, m, i)
        k = 0
        pool = hats + ["antenna", "twin_antenna", "cap", "beanie", "headband", "star", "halo", "bow", "goggles", "headphones", "crest", "flower", "propeller"]
        while (sp["hat"], sp["head"]) in seen and k < len(pool):
            sp["hat"] = pool[k]
            k += 1
        seen.add((sp["hat"], sp["head"]))
        out.append(sp)
    return out
