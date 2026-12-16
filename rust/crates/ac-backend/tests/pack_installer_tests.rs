use std::collections::BTreeMap;
use std::io::Write;

use ac_backend::{
    AndroidRuntimePaths, BackendError, ExecutionBackend, LocalPackBackend, PackInstaller,
    PackManifest,
};
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use tempfile::tempdir;

fn build_signed_zst_pack(
    signing_key: &SigningKey,
    dir: &std::path::Path,
    file_rel: &str,
    payload: &[u8],
) -> (std::path::PathBuf, PackManifest) {
    let archive_path = dir.join("pack-base.tar.zst");
    let out_file = std::fs::File::create(&archive_path).expect("create zst");
    let encoder = zstd::stream::write::Encoder::new(out_file, 3).expect("zstd enc");
    let mut tar_builder = tar::Builder::new(encoder);

    let mut header = tar::Header::new_gnu();
    header.set_size(payload.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    tar_builder
        .append_data(&mut header, file_rel, payload)
        .expect("append entry");

    let encoder = tar_builder.into_inner().expect("finish tar");
    let mut finished = encoder.finish().expect("finish zstd");
    finished.flush().expect("flush");

    let raw = std::fs::read(&archive_path).expect("read archive");
    let sha256 = hex::encode(Sha256::digest(&raw));

    let mut manifest = PackManifest {
        pack_name: "base".into(),
        version: "1.0.0".into(),
        abi: "arm64-v8a".into(),
        sha256,
        ed25519_signature_b64: String::new(),
        download_url: "https://github.com/ThinhChauTran263/AndoridCode/releases".into(),
        size_bytes: raw.len() as u64,
    };
    let sig_payload = PackInstaller::canonical_signing_payload(&manifest);
    let sig = signing_key.sign(&sig_payload);
    manifest.ed25519_signature_b64 =
        base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());
    (archive_path, manifest)
}

#[test]
fn verifies_ed25519_signature_and_extracts_pack_atomically() {
    let tmp = tempdir().expect("tmp");
    let signing_key = SigningKey::from_bytes(&[7u8; 32]);
    let verifying_bytes = signing_key.verifying_key().to_bytes();

    let (archive, manifest) = build_signed_zst_pack(
        &signing_key,
        tmp.path(),
        "bin/hello.sh",
        b"#!/bin/sh\necho ok\n",
    );

    let prefix = tmp.path().join("usr");
    let staging = tmp.path().join("staging");
    let installer = PackInstaller::new(verifying_bytes, prefix.clone(), staging).expect("new");

    let outcome = installer
        .install_from_archive(&manifest, &archive)
        .expect("valid pack must install");
    assert_eq!(outcome.files_extracted, 1);
    assert!(prefix.join("bin").join("hello.sh").exists());
}

#[test]
fn rejects_tampered_archive_and_deletes_temp_file() {
    let tmp = tempdir().expect("tmp");
    let signing_key = SigningKey::from_bytes(&[9u8; 32]);
    let verifying_bytes = signing_key.verifying_key().to_bytes();

    let (archive, manifest) = build_signed_zst_pack(&signing_key, tmp.path(), "bin/tool", b"legit");

    // Tamper 1 byte after signing
    let mut bytes = std::fs::read(&archive).expect("read");
    bytes[0] ^= 0xFF;
    std::fs::write(&archive, &bytes).expect("tamper");

    let prefix = tmp.path().join("usr");
    let staging = tmp.path().join("staging");
    let installer = PackInstaller::new(verifying_bytes, prefix.clone(), staging).expect("new");

    let err = installer
        .install_from_archive(&manifest, &archive)
        .expect_err("tampered pack must be rejected");
    assert!(matches!(err, BackendError::PackVerification(_)));
    assert!(!archive.exists(), "tampered archive must be deleted");
    assert!(!prefix.join("bin").join("tool").exists());
}

#[test]
fn env_scrubber_strips_secrets_and_injects_termux_exec_and_esbuild() {
    let tmp = tempdir().expect("tmp");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    paths.ensure_layout().expect("layout");

    // Simulate installed libtermux-exec-ld-preload.so and esbuild
    let lib_dir = paths.prefix_dir().join("lib");
    let bin_dir = paths.prefix_dir().join("bin");
    std::fs::create_dir_all(&lib_dir).expect("lib");
    std::fs::create_dir_all(&bin_dir).expect("bin");
    let preload = lib_dir.join("libtermux-exec-ld-preload.so");
    let esbuild = bin_dir.join("esbuild");
    std::fs::write(&preload, b"so").expect("preload");
    std::fs::write(&esbuild, b"bin").expect("esbuild");

    let backend = LocalPackBackend::new(paths);
    let mut extra = BTreeMap::new();
    extra.insert("ANTHROPIC_API_KEY".into(), "must-not-leak".into());
    extra.insert("GITHUB_TOKEN".into(), "must-not-leak".into());
    extra.insert("PORT".into(), "5173".into());

    let env = backend.build_child_env(&extra);
    assert!(!env.contains_key("ANTHROPIC_API_KEY"));
    assert!(!env.contains_key("GITHUB_TOKEN"));
    assert_eq!(env.get("PORT").map(String::as_str), Some("5173"));
    assert!(env
        .get("LD_PRELOAD")
        .expect("LD_PRELOAD")
        .contains("libtermux-exec-ld-preload.so"));
    assert!(env
        .get("ESBUILD_BINARY_PATH")
        .expect("ESBUILD_BINARY_PATH")
        .contains("esbuild"));
}
