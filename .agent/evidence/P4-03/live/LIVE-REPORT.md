# P4-03 live check tren Termux THAT (emulator-5554, API 35, x86_64)

- Termux: official GitHub release v0.119.0-beta.3 (android-7, x86_64), SHA-256 khop file checksum cong bo (termux-apk-sha256.log).
- Ket qua cuoi (live-run4.log): OK (3 tests): detectsTermuxAndPermission, runCommandExecutesInRealTermux, startSshdOpensPort8022WithSshBanner.
  Banner SSH-2.0-OpenSSH_10.6, cong 8022 LISTEN.
- Run 1: sshd fail do bootstrap Termux cu thieu libcrypto.so.4 (moi truong). Sua bang apt upgrade openssl/openssh (termux-fix-libcrypto.log, termux-fix-dpkg.log).
- Run 2: 3/3 fail PermissionNotGranted vi Gradle connected test go app sau moi lan chay nen quyen RUN_COMMAND (adb pm grant) bi mat. Khong phai loi code.
- Run 3: sshd fail 'no hostkeys available'. openssh.postinst cua Termux CO sinh host key (rsa/ecdsa/ed25519) (termux-openssh-postinst.log);
  postinst khong sinh duoc vi toi cai bang run-as tren bootstrap cu (ssh-keygen khong link duoc libcrypto.so.4). Luong that (nguoi dung dan lenh one-tap trong Termux) khong gap loi nay.
  => KHONG mo FIX. Sinh key thu cong bang ssh-keygen -A (keys o lai trong emulator, khong sao chep ra, fingerprint da redact).
- Run 4: pass 3/3 sau khi co host key.
- Luu y: am instrument tra exit 0 ca khi test fail; PASS/FAIL lay tu noi dung log (OK (3 tests)).
- Chay lai bang gradle connected can grant lai RUN_COMMAND sau install; dung am instrument truc tiep nhu run 3/4.
