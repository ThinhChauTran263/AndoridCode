# Human Requests (cap nhat 2026-12-18)

## Viec duy nhat can con nguoi: chay workflow packs.yml tren GitHub (dong P4-02/P4-05)
- Secret PACK_SIGNING_KEY_B64 da co tren repo.
- Hien origin/main chi co .github/workflows/build-runtime-packs.yml va ci-rust-android.yml; packs.yml (workflow_dispatch) chi co tren nhanh runtime-4-tier. Can dua packs.yml len main (hoac chay tu nhanh sau khi file co tren main), roi vao Actions > packs.yml > Run workflow va gui link run.
- Sau khi push va chay CI, agent moi co the dong P4-02 va P4-05.
