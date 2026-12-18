#!/usr/bin/env python3
"""
Single source of truth for AndroidCode's 100% original 54-Expression Motion System
(shared between `avatars/tokens/motion-expressions.json`, `avatars/gallery.html`,
and Kotlin Compose `AvatarExpressions.kt`).

Groups:
- 17 Work States (actual agent runtime states)
- 17 Reactions (emotions & onboarding/milestone feedback)
- 14 Morph Indicators (bot compacts cleanly into live HUD indicator)
-  6 Product & Brand Showcase states
"""

from __future__ import annotations
import json
from pathlib import Path
from typing import Any, Dict, List

TOOLS_DIR = Path(__file__).resolve().parent
AVATARS_DIR = TOOLS_DIR.parent

ACCENT_PALETTES: Dict[str, Dict[str, Any]] = {
    "cobalt":  {"vn": "Xanh dương", "light": ["#3B82F6", "#1D4ED8"], "dark": ["#60A5FA", "#2563EB"], "solid": ["#1D4ED8", "#60A5FA"]},
    "emerald": {"vn": "Ngọc lục",   "light": ["#22C55E", "#15803D"], "dark": ["#4ADE80", "#16A34A"], "solid": ["#15803D", "#4ADE80"]},
    "coral":   {"vn": "San hô",     "light": ["#FB7185", "#E11D48"], "dark": ["#FDA4AF", "#F43F5E"], "solid": ["#E11D48", "#FB7185"]},
    "amber":   {"vn": "Hổ phách",   "light": ["#FBBF24", "#D97706"], "dark": ["#FCD34D", "#F59E0B"], "solid": ["#D97706", "#FBBF24"]},
    "violet":  {"vn": "Tím lam",    "light": ["#8B5CF6", "#6D28D9"], "dark": ["#A78BFA", "#7C3AED"], "solid": ["#6D28D9", "#A78BFA"]},
    "teal":    {"vn": "Xanh ngọc",  "light": ["#14B8A6", "#0F766E"], "dark": ["#2DD4BF", "#0D9488"], "solid": ["#0F766E", "#2DD4BF"]},
    "orange":  {"vn": "Cam cháy",   "light": ["#FB923C", "#EA580C"], "dark": ["#FDBA74", "#F97316"], "solid": ["#EA580C", "#FB923C"]},
    "gold":    {"vn": "Vàng cúp",   "light": ["#FACC15", "#CA8A04"], "dark": ["#FDE047", "#EAB308"], "solid": ["#B45309", "#FACC15"]},
    "magenta": {"vn": "Hồng neon",  "light": ["#EC4899", "#BE185D"], "dark": ["#F472B6", "#DB2777"], "solid": ["#BE185D", "#F472B6"]},
    "cyan":    {"vn": "Thiên thanh","light": ["#06B6D4", "#0E7490"], "dark": ["#22D3EE", "#0891B2"], "solid": ["#0E7490", "#22D3EE"]},
    "slate":   {"vn": "Than chì",   "light": ["#475569", "#1E293B"], "dark": ["#CBD5E1", "#64748B"], "solid": ["#1E293B", "#E2E8F0"]},
    "neutral": {"vn": "Xám ngủ",    "light": ["#94A3B8", "#64748B"], "dark": ["#94A3B8", "#475569"], "solid": ["#64748B", "#94A3B8"]},
}

# 24 Original AndroidCode Motion Clips (parametric spring/keyframe descriptors)
MOTION_CLIPS: List[Dict[str, Any]] = [
    {"name": "IdleBreath",    "duration": 3.2, "anchor": "base",   "tracks": ["scaleY", "offsetY", "glow"],              "summary": "Thở nhịp chậm 3,2s (co dãn ±3,2%), điểm neo ở chân đế"},
    {"name": "IdleLook",      "duration": 5.4, "anchor": "base",   "tracks": ["yaw", "tiltZ", "offsetX", "scaleY"],      "summary": "Liếc nhẹ sang trái-phải rồi trở về trung tâm tự nhiên"},
    {"name": "ListenLean",    "duration": 2.4, "anchor": "base",   "tracks": ["pitch", "scale", "haloPulse"],            "summary": "Nghiêng tới trước lắng nghe, vòng sóng âm mở rộng nhẹ"},
    {"name": "ThinkSway",     "duration": 2.0, "anchor": "base",   "tracks": ["tiltZ", "yaw", "offsetY", "morph:dots"],  "summary": "Lắc nghiêng suy luận kết hợp 3 chấm nảy nhịp"},
    {"name": "StreamPulse",   "duration": 1.6, "anchor": "base",   "tracks": ["scaleY", "tiltZ", "offsetY", "cue:bars"], "summary": "Nhịp nói đều theo luồng token đang chảy ra"},
    {"name": "SearchScan",    "duration": 2.4, "anchor": "center", "tracks": ["yaw", "morph:radar"],                     "summary": "Quét trái-phải đồng bộ 3 vòng sóng radar lan rộng"},
    {"name": "ReadScan",      "duration": 2.6, "anchor": "base",   "tracks": ["yaw", "pitch", "offsetX", "cue:scan"],    "summary": "Đảo góc nhìn đọc từ trái sang phải từng dòng code/tài liệu"},
    {"name": "WorkCadence",   "duration": 0.9, "anchor": "base",   "tracks": ["offsetX", "offsetY", "tiltZ", "squash", "cue:streaks"], "summary": "Nhịp làm việc năng động 0,9s, vệt tốc độ và vòng tiến độ"},
    {"name": "CodeType",      "duration": 1.1, "anchor": "base",   "tracks": ["offsetY", "squash", "tiltZ", "cue:code"], "summary": "Nhấp nhịp gõ phím nhanh + tia ký hiệu </> bật sáng"},
    {"name": "RunCommand",    "duration": 1.2, "anchor": "base",   "tracks": ["offsetY", "tiltZ", "cue:terminal"],       "summary": "Xung terminal đều nhịp + vòng xoay tiến trình"},
    {"name": "ComputeFocus",  "duration": 2.2, "anchor": "base",   "tracks": ["yaw", "pitch", "scale", "cue:circuit"],   "summary": "Tập trung xử lý trên sandbox/máy của bot"},
    {"name": "ControlGlide",  "duration": 2.0, "anchor": "base",   "tracks": ["offsetX", "offsetY", "yaw", "cue:target"],"summary": "Lướt chính xác theo thao tác điều khiển thiết bị"},
    {"name": "OrbitWait",     "duration": 2.8, "anchor": "center", "tracks": ["offsetY", "morph:orbit"],                 "summary": "Nổi nhẹ chờ công cụ cùng 5 chấm quay theo quỹ đạo"},
    {"name": "BlockShake",    "duration": 2.1, "anchor": "base",   "tracks": ["offsetX", "yaw", "tiltZ", "cue:question"],"summary": "Lắc nghiêng bối rối chờ người dùng duyệt/trả lời"},
    {"name": "FinishBounce",  "duration": 2.2, "anchor": "base",   "tracks": ["offsetY", "squash", "tiltZ", "cue:confetti"], "summary": "Bật nhảy ăn mừng 2 nhịp đàn hồi + pháo giấy + dấu ✓"},
    {"name": "FailSlump",     "duration": 2.4, "anchor": "base",   "tracks": ["offsetX", "offsetY", "tiltZ", "cue:alert"], "summary": "Giật lắc 2 nhịp rồi cúi buồn nhẹ, hiện dấu báo lỗi đỏ"},
    {"name": "SleepDrift",    "duration": 4.8, "anchor": "base",   "tracks": ["scaleY", "offsetY", "desat", "cue:zzz"],  "summary": "Giảm bão hoà màu xám, thở sâu chậm + chữ Zzz bay lên"},
    {"name": "WakePop",       "duration": 1.6, "anchor": "base",   "tracks": ["offsetY", "squash", "cue:spark"],         "summary": "Bật dậy vươn người tỉnh táo rồi chuyển mượt về Rảnh"},
    {"name": "PlayfulTwirl",  "duration": 3.8, "anchor": "base",   "tracks": ["offsetX", "offsetY", "yaw360", "squash"], "summary": "Nhún trái-phải-lên-xuống rồi xoay tròn 360° tinh nghịch"},
    {"name": "CelebrateSpin", "duration": 3.0, "anchor": "base",   "tracks": ["offsetY", "yaw360", "squash", "cue:confetti"], "summary": "Xoay ăn mừng kèm vòng hào quang và pháo giấy đa sắc"},
    {"name": "ProudSwell",    "duration": 2.4, "anchor": "base",   "tracks": ["offsetY", "scale", "pitch", "cue:gleam"], "summary": "Ưỡn cao tự hào + vệt ánh kim quét chéo"},
    {"name": "AngryTremor",   "duration": 1.4, "anchor": "base",   "tracks": ["offsetX", "tiltZ", "squash", "cue:steam"],"summary": "Rung căng thẳng tốc độ cao + luồng hơi bực đỏ"},
    {"name": "ScaredRecoil",  "duration": 1.8, "anchor": "base",   "tracks": ["offsetX", "offsetY", "scale", "cue:sweat"], "summary": "Rụt nhỏ lùi lại kèm rung nhẹ và giọt mồ hôi lo lắng"},
    {"name": "Turntable360",  "duration": 6.0, "anchor": "center", "tracks": ["yaw360", "offsetY", "glow"],              "summary": "Xoay trưng bày 360° đều mượt như bàn xoay sản phẩm"},
]

# 54 Complete Expressions (17 Work + 17 Reactions + 14 Morph Indicators + 6 Product/Showcase)
EXPRESSIONS: List[Dict[str, Any]] = [
    # --- GROUP 1: 17 WORK STATES ---
    {"slug": "idle",        "vn": "Rảnh",              "group": "work", "src": "app", "coreState": "idle",     "clip": "IdleLook",      "morph": None,     "cue": None,        "next": None,     "holdSec": None, "gray": False, "when": "Không có việc. Thở chậm, liếc nhẹ tự nhiên; tự quay lại đây sau khi xong/huỷ."},
    {"slug": "listening",   "vn": "Đang nghe",         "group": "work", "src": "app", "coreState": "idle",     "clip": "ListenLean",    "morph": None,     "cue": "listen",    "next": None,     "holdSec": None, "gray": False, "when": "Nghiêng người chú tâm nhận lệnh thoại hoặc prompt từ người dùng."},
    {"slug": "thinking",    "vn": "Đang nghĩ",         "group": "work", "src": "app", "coreState": "thinking", "clip": "ThinkSway",     "morph": "dots",   "cue": None,        "next": None,     "holdSec": None, "gray": False, "when": "Bot nhận việc và suy luận → hiện 3 chấm nảy theo nhịp tư duy."},
    {"slug": "streaming",   "vn": "Đang trả lời",      "group": "work", "src": "app", "coreState": "working",  "clip": "StreamPulse",   "morph": None,     "cue": "stream",    "next": None,     "holdSec": None, "gray": False, "when": "Câu trả lời đang stream từng token; nhịp nhún đều kèm sóng chữ chạy."},
    {"slug": "searching",   "vn": "Đang tìm",          "group": "work", "src": "app", "coreState": "thinking", "clip": "SearchScan",    "morph": "radar",  "cue": None,        "next": None,     "holdSec": None, "gray": False, "when": "Tìm kiếm mã nguồn / tài liệu / web → 3 vòng radar quét lan toả."},
    {"slug": "reading",     "vn": "Đang đọc",          "group": "work", "src": "app", "coreState": "thinking", "clip": "ReadScan",      "morph": None,     "cue": "read",      "next": None,     "holdSec": None, "gray": False, "when": "Đọc tệp mã nguồn hoặc trang web; đảo góc nhìn quét từng đoạn."},
    {"slug": "working",     "vn": "Đang làm",          "group": "work", "src": "app", "coreState": "working",  "clip": "WorkCadence",   "morph": None,     "cue": "work",      "next": None,     "holdSec": None, "gray": False, "when": "Thực thi tác vụ chung năng động với vệt tốc độ và vòng tiến độ xoay."},
    {"slug": "coding",      "vn": "Đang viết code",    "group": "work", "src": "app", "coreState": "working",  "clip": "CodeType",      "morph": None,     "cue": "code",      "next": None,     "holdSec": None, "gray": False, "when": "Viết/sửa mã nguồn; nhịp nhấp nhanh kèm tia ký hiệu </> bật sáng."},
    {"slug": "running",     "vn": "Đang chạy lệnh",    "group": "work", "src": "app", "coreState": "working",  "clip": "RunCommand",    "morph": None,     "cue": "terminal",  "next": None,     "holdSec": None, "gray": False, "when": "Chạy build/test/CLI trên terminal; xung nhịp đều kèm dấu >_."},
    {"slug": "computing",   "vn": "Dùng máy của bot",  "group": "work", "src": "app", "coreState": "working",  "clip": "ComputeFocus",  "morph": None,     "cue": "circuit",   "next": None,     "holdSec": None, "gray": False, "when": "Bot thao tác độc lập trong môi trường sandbox/máy ảo của riêng nó."},
    {"slug": "controlling", "vn": "Điều khiển máy bạn","group": "work", "src": "app", "coreState": "working",  "clip": "ControlGlide",  "morph": None,     "cue": "target",    "next": None,     "holdSec": None, "gray": False, "when": "Bot trực tiếp thao tác công cụ/ADB trên thiết bị của người dùng."},
    {"slug": "waiting",     "vn": "Đang chờ",          "group": "work", "src": "app", "coreState": "thinking", "clip": "OrbitWait",     "morph": "orbit",  "cue": None,        "next": None,     "holdSec": None, "gray": False, "when": "Chờ phản hồi công cụ hoặc mạng → 5 chấm vệ tinh quay quanh quỹ đạo."},
    {"slug": "blocked",     "vn": "Bị chặn / chờ bạn", "group": "work", "src": "app", "coreState": "thinking", "clip": "BlockShake",    "morph": None,     "cue": "question",  "next": "drowsy", "holdSec": 120,  "gray": False, "when": "Cần bạn duyệt quyền hoặc trả lời. Lắc đầu bối rối; sau 120s tự sang Buồn ngủ."},
    {"slug": "finished",    "vn": "Xong việc",         "group": "work", "src": "app", "coreState": "success",  "clip": "FinishBounce",  "morph": None,     "cue": "confetti",  "next": "idle",   "holdSec": 8.0,  "gray": False, "when": "Hoàn thành thành công: bật nhảy mừng 2 nhịp + pháo giấy; giữ 8s rồi về Rảnh."},
    {"slug": "failed",      "vn": "Lỗi",               "group": "work", "src": "app", "coreState": "error",    "clip": "FailSlump",     "morph": None,     "cue": "alert",     "next": "idle",   "holdSec": 4.0,  "gray": False, "when": "Lượt chạy thất bại: giật lắc 2 nhịp rồi cúi buồn với dấu cảnh báo đỏ."},
    {"slug": "sleeping",    "vn": "Đang ngủ",          "group": "work", "src": "app", "coreState": "sleeping", "clip": "SleepDrift",    "morph": None,     "cue": "zzz",       "next": None,     "holdSec": None, "gray": True,  "when": "Bot tạm nghỉ hoặc >30 ngày không hoạt động → tông xám, thở chậm + Zzz."},
    {"slug": "waking",      "vn": "Vừa thức",          "group": "work", "src": "app", "coreState": "idle",     "clip": "WakePop",       "morph": None,     "cue": "spark",     "next": "idle",   "holdSec": 1.6,  "gray": False, "when": "Bot vừa khởi động dậy: bật vươn người tỉnh táo 1,6s rồi về Rảnh."},

    # --- GROUP 2: 17 REACTIONS ---
    {"slug": "happy",       "vn": "Vui",               "group": "react", "src": "lab", "coreState": "success",  "clip": "FinishBounce",  "morph": None, "cue": "sparkle",  "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Nhún nhảy đàn hồi vui vẻ kèm tia sáng vàng ấm."},
    {"slug": "excited",     "vn": "Hào hứng",          "group": "react", "src": "lab", "coreState": "success",  "clip": "FinishBounce",  "morph": None, "cue": "starburst","next": None,   "holdSec": None, "gray": False, "when": "Reactions. Bật nhảy năng lượng cao cùng hào quang tia sao bung nở."},
    {"slug": "laughing",    "vn": "Cười",              "group": "react", "src": "lab", "coreState": "success",  "clip": "CodeType",      "morph": None, "cue": "joy",      "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Co dãn nảy cười rộn ràng liên hồi."},
    {"slug": "proud",       "vn": "Tự hào",            "group": "react", "src": "lab", "coreState": "success",  "clip": "ProudSwell",    "morph": None, "cue": "gleam",    "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Ưỡn cao ngẩng đầu kiêu hãnh kèm ánh kim quét qua."},
    {"slug": "curious",     "vn": "Tò mò",             "group": "react", "src": "lab", "coreState": "thinking", "clip": "ReadScan",      "morph": None, "cue": "question", "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Nghiêng người tiến gần quan sát đầy tò mò."},
    {"slug": "playful",     "vn": "Tinh nghịch",       "group": "react", "src": "lab", "coreState": "idle",     "clip": "PlayfulTwirl",  "morph": None, "cue": "sparkle",  "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Lắc trái-phải-lên-xuống rồi xoay tròn 360° cực vui."},
    {"slug": "shy",         "vn": "Ngại",              "group": "react", "src": "lab", "coreState": "idle",     "clip": "IdleLook",      "morph": None, "cue": "blush",    "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Quay nhẹ né góc nhìn kèm vầng má hồng dịu."},
    {"slug": "surprised",   "vn": "Ngạc nhiên",        "group": "react", "src": "lab", "coreState": "thinking", "clip": "WakePop",       "morph": None, "cue": "shock",    "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Giật nảy kéo cao bất ngờ kèm dấu ! toả tia."},
    {"slug": "suspicious",  "vn": "Nghi ngờ",          "group": "react", "src": "lab", "coreState": "thinking", "clip": "ComputeFocus",  "morph": None, "cue": "squint",   "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Hạ trọng tâm soi xét chậm rãi sang hai bên."},
    {"slug": "angry",       "vn": "Bực",               "group": "react", "src": "lab", "coreState": "error",    "clip": "AngryTremor",   "morph": None, "cue": "steam",    "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Rung gằn tốc độ cao kèm hơi nóng đỏ bốc lên."},
    {"slug": "confused",    "vn": "Bối rối",           "group": "react", "src": "lab", "coreState": "thinking", "clip": "BlockShake",    "morph": None, "cue": "dizzy",    "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Lắc nghiêng hai chiều kèm dấu ? lơ lửng."},
    {"slug": "sad",         "vn": "Buồn",              "group": "react", "src": "lab", "coreState": "error",    "clip": "FailSlump",     "morph": None, "cue": "rain",     "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Hạ thấp người chậm buồn kèm giọt mưa xanh nhạt."},
    {"slug": "drowsy",      "vn": "Buồn ngủ",          "group": "react", "src": "lab", "coreState": "sleeping", "clip": "SleepDrift",    "morph": None, "cue": "zzz",      "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Gật gù chậm rãi khi chờ lâu chưa có lệnh mới."},
    {"slug": "bored",       "vn": "Chán",              "group": "react", "src": "lab", "coreState": "sleeping", "clip": "IdleBreath",    "morph": None, "cue": "sigh",     "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Nghiêng lười biếng thở dài chậm nhịp."},
    {"slug": "scared",      "vn": "Sợ",                "group": "react", "src": "lab", "coreState": "error",    "clip": "ScaredRecoil",  "morph": None, "cue": "sweat",    "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Rụt nhỏ lùi lại run nhẹ kèm giọt mồ hôi."},
    {"slug": "celebrate",   "vn": "Ăn mừng",           "group": "react", "src": "lab", "coreState": "success",  "clip": "CelebrateSpin", "morph": None, "cue": "confetti", "next": None,   "holdSec": None, "gray": False, "when": "Reactions. Xoay ăn mừng thành tựu / lên cấp Evolution + pháo giấy."},
    {"slug": "approving",   "vn": "Đồng ý",            "group": "react", "src": "lab", "coreState": "success",  "clip": "WakePop",       "morph": None, "cue": "check",    "next": "idle", "holdSec": 2.4,  "gray": False, "when": "Reactions. Gật đầu dứt khoát hai nhịp kèm vòng xác nhận xanh lá."},

    # --- GROUP 3: 14 MORPH INDICATORS ---
    {"slug": "dots",          "vn": "3 chấm suy nghĩ", "group": "morph", "src": "app", "coreState": "thinking", "clip": "IdleBreath", "morph": "dots",          "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Bot thu gọn vào lõi giữa, 3 chấm nảy sóng tư duy."},
    {"slug": "orbit",         "vn": "Quỹ đạo",         "group": "morph", "src": "app", "coreState": "thinking", "clip": "IdleBreath", "morph": "orbit",         "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. 5 chấm vệ tinh quay mượt quanh lõi bot khi đang kết nối/chờ."},
    {"slug": "radar",         "vn": "Radar",           "group": "morph", "src": "app", "coreState": "thinking", "clip": "IdleBreath", "morph": "radar",         "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. 3 vòng sóng đồng tâm lan rộng + tia quét radar."},
    {"slug": "progress",      "vn": "Tiến độ",         "group": "morph", "src": "app", "coreState": "working",  "clip": "IdleBreath", "morph": "progress",      "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Vòng tiến độ mượt lấp đầy 0% → 100% khi đang tạo nội dung/build."},
    {"slug": "spawning",      "vn": "Sinh bot",        "group": "morph", "src": "lab", "coreState": "thinking", "clip": "WakePop",    "morph": "spawning",      "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. 6 hạt sáng bay tụ vào tâm để triệu hồi subagent mới."},
    {"slug": "loading",       "vn": "Đang tải",        "group": "morph", "src": "lab", "coreState": "working",  "clip": "IdleBreath", "morph": "loading",       "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Hai cung tròn đồng tâm xoay ngược chiều siêu mượt."},
    {"slug": "dictating",     "vn": "Đọc chính tả",    "group": "morph", "src": "lab", "coreState": "working",  "clip": "ListenLean", "morph": "dictating",     "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. 5 cột sóng âm nhảy sống động theo giọng nói."},
    {"slug": "sending",       "vn": "Đang gửi",        "group": "morph", "src": "app", "coreState": "working",  "clip": "IdleBreath", "morph": "sending",       "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Gói tin phóng chéo lên góc phải khi gửi tin nhắn/PR."},
    {"slug": "receiving",     "vn": "Đang nhận",       "group": "morph", "src": "lab", "coreState": "working",  "clip": "IdleBreath", "morph": "receiving",     "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Các luồng dữ liệu hội tụ từ ngoài vào thân bot."},
    {"slug": "uploading",     "vn": "Tải lên",         "group": "morph", "src": "lab", "coreState": "working",  "clip": "IdleBreath", "morph": "uploading",     "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Dòng hạt năng lượng bay lên phía trên khi đẩy tệp/release."},
    {"slug": "writing",       "vn": "Đang viết",       "group": "morph", "src": "app", "coreState": "working",  "clip": "IdleBreath", "morph": "writing",       "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Ngòi bút chạy vẽ đường mực sóng mượt khi soạn tài liệu/code."},
    {"slug": "alerting",      "vn": "Cảnh báo",        "group": "morph", "src": "lab", "coreState": "error",    "clip": "AngryTremor","morph": "alerting",      "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Đèn hiệu dấu chấm than rung nhịp khẩn cấp."},
    {"slug": "bouncing",      "vn": "Nảy bóng",        "group": "morph", "src": "lab", "coreState": "working",  "clip": "IdleBreath", "morph": "bouncing",      "cue": None, "next": None, "holdSec": None, "gray": False, "when": "Morph. Viên năng lượng nảy đàn hồi theo quỹ đạo parabol."},
    {"slug": "powering-down", "vn": "Tắt nguồn",       "group": "morph", "src": "lab", "coreState": "sleeping", "clip": "SleepDrift", "morph": "powering-down", "cue": None, "next": None, "holdSec": None, "gray": True,  "when": "Morph. Vầng standby thở yếu dần và làm mờ bot trước khi ngủ đông."},

    # --- GROUP 4: 6 PRODUCT & SHOWCASE ---
    {"slug": "humming",   "vn": "Ngân nga",    "group": "other", "src": "lab", "coreState": "idle",    "clip": "IdleLook",      "morph": None, "cue": "music",   "next": None, "holdSec": None, "gray": False, "when": "Product. Lắc lư thư thái kèm nốt nhạc ♪ ♫ bay nhẹ."},
    {"slug": "notifying", "vn": "Báo tin",     "group": "other", "src": "lab", "coreState": "success", "clip": "WakePop",       "morph": None, "cue": "bell",    "next": None, "holdSec": None, "gray": False, "when": "Product. Bật nảy báo tin mới kèm vòng sóng chuông lan ra."},
    {"slug": "dragging",  "vn": "Đang bị kéo", "group": "other", "src": "lab", "coreState": "idle",    "clip": "ControlGlide",  "morph": None, "cue": "lift",    "next": None, "holdSec": None, "gray": False, "when": "Product. Nhấc nổi khỏi bóng sàn với độ nghiêng quán tính khi kéo thả."},
    {"slug": "logo",      "vn": "Logo",        "group": "other", "src": "lab", "coreState": "idle",    "clip": "ProudSwell",    "morph": None, "cue": "gleam",   "next": None, "holdSec": None, "gray": False, "when": "Brand. Dáng biểu trưng chuẩn mực có ánh quét kim loại sang trọng."},
    {"slug": "showcase",  "vn": "Trình diễn",  "group": "other", "src": "lab", "coreState": "success", "clip": "PlayfulTwirl",  "morph": None, "cue": "starburst","next": None,"holdSec": None, "gray": False, "when": "Brand. Chuỗi trình diễn động kết hợp xoay, nhún và ánh sáng sân khấu."},
    {"slug": "turntable", "vn": "Bàn xoay",    "group": "other", "src": "lab", "coreState": "idle",    "clip": "Turntable360",  "morph": None, "cue": "ring3d",  "next": None, "holdSec": None, "gray": False, "when": "Brand. Xoay đều 360° liên tục như tượng trưng bày trong tủ kính."},
]

WORKDAY_DEMO_SEQUENCE: List[Dict[str, Any]] = [
    {"slug": "idle",        "sec": 2.8, "caption": "Chờ lệnh trong workspace"},
    {"slug": "listening",   "sec": 2.4, "caption": "Đang nghe yêu cầu từ bạn"},
    {"slug": "thinking",    "sec": 3.0, "caption": "Phân tích kiến trúc và lập kế hoạch"},
    {"slug": "searching",   "sec": 3.0, "caption": "Quét mã nguồn & tra tài liệu"},
    {"slug": "reading",     "sec": 3.0, "caption": "Đọc các file liên quan"},
    {"slug": "coding",      "sec": 3.2, "caption": "Viết code Rust / Kotlin"},
    {"slug": "running",     "sec": 3.0, "caption": "Chạy build & unit test"},
    {"slug": "computing",   "sec": 2.8, "caption": "Xử lý trên sandbox của bot"},
    {"slug": "controlling", "sec": 2.8, "caption": "Chạy thử trên thiết bị Android"},
    {"slug": "waiting",     "sec": 2.8, "caption": "Chờ kết quả CI / công cụ"},
    {"slug": "writing",     "sec": 2.8, "caption": "Soạn báo cáo & diff"},
    {"slug": "streaming",   "sec": 3.2, "caption": "Trả lời từng dòng cho bạn"},
    {"slug": "sending",     "sec": 2.6, "caption": "Gửi kết quả & đẩy commit"},
    {"slug": "blocked",     "sec": 3.4, "caption": "Cần bạn duyệt thay đổi"},
    {"slug": "failed",      "sec": 3.0, "caption": "Gặp lỗi build — chuẩn bị sửa"},
    {"slug": "working",     "sec": 2.6, "caption": "Sửa lỗi và chạy lại test…"},
    {"slug": "finished",    "sec": 4.2, "caption": "Xong việc! Test xanh 100%"},
    {"slug": "celebrate",   "sec": 3.2, "caption": "Lên cấp Evolution mới!"},
    {"slug": "sleeping",    "sec": 3.2, "caption": "Workspace nghỉ — chế độ tiết kiệm pin"},
    {"slug": "waking",      "sec": 2.0, "caption": "Thức dậy sẵn sàng nhận việc mới"},
]

ACTIVITY_MAP: Dict[str, str] = {
    "idle": "idle",
    "listening": "listening",
    "thinking": "thinking",
    "reasoning": "thinking",
    "streaming": "streaming",
    "searching": "searching",
    "browsing": "reading",
    "reading": "reading",
    "working": "working",
    "coding": "coding",
    "editing": "coding",
    "running-commands": "running",
    "running": "running",
    "testing": "running",
    "on-its-computer": "computing",
    "computing": "computing",
    "on-your-computer": "controlling",
    "controlling": "controlling",
    "connecting": "orbit",
    "waiting": "waiting",
    "generating": "progress",
    "spawning": "spawning",
    "loading": "loading",
    "dictating": "dictating",
    "messaging": "sending",
    "sending": "sending",
    "receiving": "receiving",
    "uploading": "uploading",
    "writing": "writing",
    "blocked": "blocked",
    "awaiting-approval": "blocked",
    "finished": "finished",
    "success": "finished",
    "failed": "failed",
    "error": "failed",
    "sleeping": "sleeping",
    "hibernating": "sleeping",
    "waking": "waking",
}

TIMING_CONSTANTS: List[Dict[str, str]] = [
    {"name": "Xong việc → Rảnh",         "value": "8 000 ms",             "meaning": "Hiển thị ăn mừng 8 giây rồi tự chuyển mượt về Rảnh"},
    {"name": "Bị chặn → Buồn ngủ",       "value": "120 s",                "meaning": "Chờ người dùng phản hồi quá 2 phút → chuyển sang Buồn ngủ"},
    {"name": "Vừa thức → Rảnh",          "value": "1,6 s",                "meaning": "Vươn người tỉnh táo 1,6 giây rồi về Rảnh"},
    {"name": "Cầu chuyển trạng thái",    "value": "320 ms (spring ω=14)", "meaning": "Lò xo tắt dần tới hạn (ζ=1.0), không giật khung khi đổi biểu cảm"},
    {"name": "Biến thân Morph",          "value": "360 ms (spring ω=13)", "meaning": "Thu nhỏ bot vào tâm lõi và bật bộ chỉ báo vector mượt mà"},
    {"name": "Nhịp thở Rảnh (Idle)",     "value": "3 200 ms",             "meaning": "Co dãn nhẹ ±3,2% quanh chân đế, không làm rối danh sách"},
    {"name": "Vòng tiến độ (Progress)",  "value": "2,5 s / chu kỳ",       "meaning": "Cung tiến độ chạy mượt 0% → 100% khi build/tạo nội dung"},
    {"name": "Sinh bot (Spawning)",      "value": "2,0 s",                "meaning": "6 hạt sáng hội tụ về tâm để triệu hồi subagent"},
    {"name": "Poke Xoay / Nảy / Gật / Nháy", "value": "0,90s / 0,62s / 0,50s / 0,45s", "meaning": "Tương tác chạm trực tiếp trên hero (360° flip, squash bounce, nod 16°, pulse)"},
    {"name": "Nhìn theo con trỏ / Gyro", "value": "±24° yaw · ±16° pitch","meaning": "Nghiêng 2.5D + dịch chuyển parallax theo chuột hoặc cảm biến con quay ±4dp"},
    {"name": "Reduce Motion",            "value": "0 ms (tĩnh tức thì)",  "meaning": "Khi hệ thống tắt hoạt ảnh, dừng toàn bộ dao động, chỉ đổi khung tĩnh"},
]


def build_motion_spec() -> Dict[str, Any]:
    return {
        "schemaVersion": "2.0.0",
        "engine": "AndroidCode Original Spring & Expression Engine",
        "totalExpressions": len(EXPRESSIONS),
        "counts": {
            "work": sum(1 for e in EXPRESSIONS if e["group"] == "work"),
            "react": sum(1 for e in EXPRESSIONS if e["group"] == "react"),
            "morph": sum(1 for e in EXPRESSIONS if e["group"] == "morph"),
            "other": sum(1 for e in EXPRESSIONS if e["group"] == "other"),
            "clips": len(MOTION_CLIPS),
        },
        "accents": ACCENT_PALETTES,
        "expressions": EXPRESSIONS,
        "clips": MOTION_CLIPS,
        "workdayDemo": WORKDAY_DEMO_SEQUENCE,
        "activityMap": ACTIVITY_MAP,
        "timing": TIMING_CONSTANTS,
    }


def write_motion_spec_json() -> Path:
    out = AVATARS_DIR / "tokens" / "motion-expressions.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(build_motion_spec(), indent=2, ensure_ascii=False), encoding="utf-8")
    return out


if __name__ == "__main__":
    p = write_motion_spec_json()
    spec = build_motion_spec()
    print(f"Wrote {p} ({spec['totalExpressions']} expressions, {len(spec['clips'])} clips, {len(spec['activityMap'])} activity mappings)")
