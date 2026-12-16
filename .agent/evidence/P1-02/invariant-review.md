# Self-Review Invariant Checklist — P1-02

- [x] I-1..I-4: Play compliance PASS, 16KB 4/4 ELF PASS, anti-fake 0 violations.
- [x] I-5/I-6: `WsPath` blocks `..`, absolute paths, Windows drive prefixes, NUL bytes, and real symlink/junction escapes (tested on read, write_atomic, list, search_text).
- [x] Durability: `LocalFs::write_atomic` flushes with `sync_data()` before atomic rename and leaves zero `.ac_tmp` debris on error.
- [x] Search & Git: `LocalFs::search_text` uses `grep-searcher` + `ignore` (respects `.gitignore`, skips `.git`/`node_modules`); `git_exec` executes real `git`.
