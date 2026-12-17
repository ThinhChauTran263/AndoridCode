# EMULATOR_BLOCKED (P3-05)

emulator-5554 dang bi khoa man hinh bang PIN (uiautomator thay "Enter PIN"). Khong biet PIN va khong doan/xoa khoa nen khong chup duoc man hinh onboarding sideload.

- Cai dat: adb install -r app-sideload-debug.apk -> Success (package dev.androidcode.app.sideload).
- App chay: pidof co PID, logcat khong co FATAL EXCEPTION cua app.
- Anh chup truoc do chi la man hinh den/keyguard, da xoa khoi evidence.
- Viec con lai: nguoi dung mo khoa emulator hoac cung cap cach mo khoa, roi chup lai onboarding sideload va kiem chuoi onboarding_step2_title/runtime_termux_desc.
