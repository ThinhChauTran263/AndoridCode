//! P4-01: atomic pack installer (journal, rollback, dual keys, prefix/user
//! checks, refcounts, path traversal). All fixtures live in a tempdir.

mod p4_01_common;

use ac_backend::pack_installer::{JournalPhase, KeySlot, PackInstallError, RecoveryOutcome};
use p4_01_common::{build_archive, manifest_for, must, sign_manifest, snapshot, CrashAfter, Env};

const PLAY_PREFIX: &str = "/data/data/dev.androidcode.app/files/usr";

#[test]
fn installs_pack_and_leaves_no_journal_or_staging() {
    let env = Env::new();
    let (archive, m) = env.pack(
        &env.current,
        "base",
        "1.0.0",
        &[("bin/tool", b"v1"), ("lib/libz.so", b"z")],
    );
    let report = must(env.installer().install(&m, &archive), "install");
    assert_eq!(report.files_written, 2);
    assert_eq!(report.key_slot, KeySlot::Current);
    assert_eq!(
        must(std::fs::read(env.prefix().join("bin/tool")), "read"),
        b"v1"
    );
    assert!(!env.state().join("journal.json").exists());
    assert!(!env.state().join("txn").exists());
    let v = must(env.installer().installed_version("base"), "version");
    assert_eq!(v.as_deref(), Some("1.0.0"));
}

#[test]
fn crash_after_every_phase_recovers_to_exact_previous_or_committed_state() {
    for phase in JournalPhase::ALL {
        let env = Env::new();
        let (a1, m1) = env.pack(
            &env.current,
            "base",
            "1.0.0",
            &[("bin/tool", b"v1"), ("lib/old.so", b"old")],
        );
        must(env.installer().install(&m1, &a1), "install v1");
        let before_prefix = snapshot(&env.prefix());
        let before_db = must(std::fs::read(env.state().join("db.json")), "db before");

        let (a2, m2) = env.pack(
            &env.current,
            "base",
            "2.0.0",
            &[("bin/tool", b"v2"), ("bin/new", b"n")],
        );
        let err = env
            .installer()
            .install_with_hooks(&m2, &a2, &CrashAfter(phase));
        assert!(
            matches!(err, Err(PackInstallError::Interrupted(p)) if p == phase),
            "{phase:?}: {err:?}"
        );
        assert!(
            env.state().join("journal.json").exists(),
            "{phase:?}: journal must survive crash"
        );

        // Simulated process restart: a brand new installer instance recovers.
        let outcome = must(env.installer().recover(), "recover");
        let version = must(env.installer().installed_version("base"), "version");
        if phase == JournalPhase::Committed {
            assert_eq!(outcome, RecoveryOutcome::Completed, "{phase:?}");
            let after = snapshot(&env.prefix());
            assert_eq!(after.get("bin/tool").map(Vec::as_slice), Some(&b"v2"[..]));
            assert!(after.contains_key("bin/new") && !after.contains_key("lib/old.so"));
            assert_eq!(version.as_deref(), Some("2.0.0"));
        } else {
            assert_eq!(outcome, RecoveryOutcome::RolledBack(phase), "{phase:?}");
            assert_eq!(
                snapshot(&env.prefix()),
                before_prefix,
                "{phase:?}: prefix not restored"
            );
            let db = must(std::fs::read(env.state().join("db.json")), "db after");
            assert_eq!(db, before_db, "{phase:?}: refcount db not restored");
            assert_eq!(version.as_deref(), Some("1.0.0"));
        }
        assert!(!env.state().join("journal.json").exists(), "{phase:?}");
        assert!(!env.state().join("txn").exists(), "{phase:?}");
        assert_eq!(
            must(env.installer().recover(), "recover twice"),
            RecoveryOutcome::Clean
        );
    }
}

#[test]
fn crash_on_fresh_install_rolls_back_to_empty_prefix_and_install_auto_recovers() {
    let env = Env::new();
    let (archive, m) = env.pack(&env.current, "node", "20.0.0", &[("bin/node", b"elf")]);
    let err = env
        .installer()
        .install_with_hooks(&m, &archive, &CrashAfter(JournalPhase::Promoted));
    assert!(matches!(
        err,
        Err(PackInstallError::Interrupted(JournalPhase::Promoted))
    ));
    assert!(
        env.prefix().join("bin/node").exists(),
        "crash happened after promotion"
    );

    // A new install first replays the pending journal, then proceeds.
    let (a2, m2) = env.pack(&env.current, "base", "1.0.0", &[("bin/sh", b"sh")]);
    must(env.installer().install(&m2, &a2), "install after crash");
    let snap = snapshot(&env.prefix());
    assert!(
        !snap.contains_key("bin/node"),
        "half-installed pack must be rolled back"
    );
    assert!(snap.contains_key("bin/sh"));
    assert_eq!(must(env.installer().installed_version("node"), "v"), None);
}

#[test]
fn bad_signature_is_rejected_before_any_extraction() {
    let env = Env::new();
    let stranger = p4_01_common::keypair("stranger");
    // The archive also contains a traversal entry: a Signature error (not
    // PathTraversal) proves the archive was never opened for extraction.
    let (archive, m) = env.pack(
        &stranger,
        "base",
        "1.0.0",
        &[("../evil", b"x"), ("bin/a", b"a")],
    );
    let err = env.installer().install(&m, &archive);
    assert!(matches!(err, Err(PackInstallError::Signature)), "{err:?}");
    assert!(!env.prefix().exists());
    assert!(!env.tmp.path().join("evil").exists());
    assert!(!env.state().join("txn").exists());
    assert!(!env.state().join("journal.json").exists());
}

#[test]
fn tampered_archive_fails_sha256_check() {
    let env = Env::new();
    let (archive, m) = env.pack(&env.current, "base", "1.0.0", &[("bin/a", b"a")]);
    let mut bytes = must(std::fs::read(&archive), "read");
    let last = bytes.len() - 1;
    bytes[last] ^= 0xFF;
    must(std::fs::write(&archive, &bytes), "tamper");
    let err = env.installer().install(&m, &archive);
    assert!(
        matches!(err, Err(PackInstallError::Sha256Mismatch { .. })),
        "{err:?}"
    );
    assert!(!env.prefix().exists());
}

#[test]
fn next_rotation_key_is_accepted() {
    let env = Env::new();
    let (archive, m) = env.pack(&env.next, "python", "3.12.0", &[("bin/python3", b"py")]);
    let report = must(env.installer().install(&m, &archive), "next key install");
    assert_eq!(report.key_slot, KeySlot::Next);
    assert!(env.prefix().join("bin/python3").exists());
}

#[test]
fn prefix_mismatch_is_rejected_even_when_signed() {
    let env = Env::new();
    let path = env.tmp.path().join("play.tar.zst");
    let bytes = build_archive(&path, &[("bin/a", b"a")]);
    let m = sign_manifest(
        &env.current,
        manifest_for("base", "1.0.0", PLAY_PREFIX, &bytes),
    );
    let err = env.installer().install(&m, &path);
    assert!(
        matches!(&err, Err(PackInstallError::PrefixMismatch { actual, .. }) if actual == PLAY_PREFIX),
        "{err:?}"
    );
    assert!(!env.prefix().exists());
}

#[test]
fn secondary_user_or_work_profile_is_rejected() {
    let env = Env::new();
    let (archive, m) = env.pack(&env.current, "base", "1.0.0", &[("bin/a", b"a")]);
    let installer = must(
        ac_backend::pack_installer::AtomicPackInstaller::new(env.keys(), env.layout(10)),
        "new",
    );
    let err = installer.install(&m, &archive);
    assert!(
        matches!(err, Err(PackInstallError::SecondaryUser { user_id: 10 })),
        "{err:?}"
    );
    assert!(!env.prefix().exists());
}

#[test]
fn path_traversal_entries_are_rejected_and_rolled_back() {
    for bad in ["../escape.txt", "bin/../../escape.txt", "/abs-escape.txt"] {
        let env = Env::new();
        let (archive, m) = env.pack(
            &env.current,
            "base",
            "1.0.0",
            &[("bin/ok", b"ok"), (bad, b"x")],
        );
        let err = env.installer().install(&m, &archive);
        assert!(
            matches!(err, Err(PackInstallError::PathTraversal(_))),
            "{bad}: {err:?}"
        );
        assert!(!env.tmp.path().join("escape.txt").exists(), "{bad}");
        assert!(
            snapshot(&env.prefix()).is_empty(),
            "{bad}: nothing may be promoted"
        );
        assert!(!env.state().join("journal.json").exists(), "{bad}");
        assert!(!env.state().join("txn").exists(), "{bad}");
    }
}

#[test]
fn shared_files_are_refcounted_across_packs() {
    let env = Env::new();
    let shared: &[u8] = b"libshared";
    let (a, ma) = env.pack(
        &env.current,
        "base",
        "1.0.0",
        &[("lib/libshared.so", shared), ("bin/a", b"a")],
    );
    let (b, mb) = env.pack(
        &env.current,
        "node",
        "20.0.0",
        &[("lib/libshared.so", shared), ("bin/b", b"b")],
    );
    let inst = env.installer();
    must(inst.install(&ma, &a), "install base");
    must(inst.install(&mb, &b), "install node");
    assert_eq!(must(inst.refcount("lib/libshared.so"), "rc"), 2);

    must(inst.uninstall("base"), "uninstall base");
    assert!(
        env.prefix().join("lib/libshared.so").exists(),
        "still used by node"
    );
    assert!(!env.prefix().join("bin/a").exists());
    assert_eq!(must(inst.refcount("lib/libshared.so"), "rc"), 1);

    must(inst.uninstall("node"), "uninstall node");
    assert!(snapshot(&env.prefix()).is_empty());
    assert_eq!(must(inst.refcount("lib/libshared.so"), "rc"), 0);
    assert!(matches!(
        inst.uninstall("node"),
        Err(PackInstallError::NotInstalled(_))
    ));
}

#[test]
fn conflicting_shared_file_content_is_rejected() {
    let env = Env::new();
    let (a, ma) = env.pack(&env.current, "base", "1.0.0", &[("lib/libz.so", b"one")]);
    let (b, mb) = env.pack(&env.current, "node", "20.0.0", &[("lib/libz.so", b"two")]);
    let inst = env.installer();
    must(inst.install(&ma, &a), "install base");
    let before = snapshot(&env.prefix());
    let err = inst.install(&mb, &b);
    assert!(
        matches!(err, Err(PackInstallError::SharedFileConflict { .. })),
        "{err:?}"
    );
    assert_eq!(snapshot(&env.prefix()), before);
    assert_eq!(must(inst.installed_version("node"), "v"), None);
}
