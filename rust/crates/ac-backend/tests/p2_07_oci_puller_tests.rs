//! P2-07 (RED first): `OciPuller` (Design 3.1 / Appendix C.3): streaming SHA-256 digest checks, OCI whiteouts
//! (`.wh.<name>`, `.wh..wh..opq`), hard links, device/FIFO skip, setuid strip, path traversal guard, blob cache.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use ac_backend::oci::{apply_layer, OciError, OciLayout, OciPuller, OciRegistry};
use async_trait::async_trait;
use sha2::{Digest, Sha256};
use tar::{Builder, EntryType, Header};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

// ---------------------------------------------------------------- tar helpers

type Tar = Builder<Vec<u8>>;

fn digest_of(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

fn hdr(ty: EntryType, mode: u32, size: u64) -> Header {
    let mut h = Header::new_gnu();
    h.set_entry_type(ty);
    h.set_mode(mode);
    h.set_size(size);
    h.set_uid(0);
    h.set_gid(0);
    h.set_mtime(0);
    h
}

fn add_file(t: &mut Tar, path: &str, data: &[u8], mode: u32) -> TestResult {
    let mut h = hdr(EntryType::Regular, mode, data.len() as u64);
    t.append_data(&mut h, path, data)?;
    Ok(())
}

fn add_dir(t: &mut Tar, path: &str) -> TestResult {
    let mut h = hdr(EntryType::Directory, 0o755, 0);
    t.append_data(&mut h, path, &b""[..])?;
    Ok(())
}

fn add_hardlink(t: &mut Tar, path: &str, target: &str) -> TestResult {
    let mut h = hdr(EntryType::Link, 0o755, 0);
    h.set_link_name(target)?;
    t.append_data(&mut h, path, &b""[..])?;
    Ok(())
}

#[cfg(unix)]
fn add_symlink(t: &mut Tar, path: &str, target: &str) -> TestResult {
    let mut h = hdr(EntryType::Symlink, 0o777, 0);
    h.set_link_name(target)?;
    t.append_data(&mut h, path, &b""[..])?;
    Ok(())
}

fn add_special(t: &mut Tar, path: &str, ty: EntryType) -> TestResult {
    let mut h = hdr(ty, 0o666, 0);
    t.append_data(&mut h, path, &b""[..])?;
    Ok(())
}

/// Writes `name`/`link` verbatim into the old-style header so `..` and absolute names survive.
fn add_raw(t: &mut Tar, name: &str, ty: EntryType, link: Option<&str>, data: &[u8]) -> TestResult {
    let mut h = hdr(ty, 0o644, data.len() as u64);
    h.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
    if let Some(l) = link {
        h.as_old_mut().linkname[..l.len()].copy_from_slice(l.as_bytes());
    }
    h.set_cksum();
    t.append(&h, data)?;
    Ok(())
}

fn layer(f: impl FnOnce(&mut Tar) -> TestResult) -> TestResult<Vec<u8>> {
    let mut t: Tar = Builder::new(Vec::new());
    f(&mut t)?;
    Ok(t.into_inner()?)
}

fn gz(bytes: &[u8]) -> TestResult<Vec<u8>> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(bytes)?;
    Ok(e.finish()?)
}

fn layer_gz(f: impl FnOnce(&mut Tar) -> TestResult) -> TestResult<Vec<u8>> {
    gz(&layer(f)?)
}

fn apply(
    root: &Path,
    scratch: &Path,
    name: &str,
    bytes: &[u8],
) -> Result<ac_backend::oci::LayerStats, OciError> {
    let blob: PathBuf = scratch.join(name);
    fs::write(&blob, bytes)?;
    apply_layer(&blob, root)
}

fn fixture() -> TestResult<(tempfile::TempDir, PathBuf, PathBuf)> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("rootfs");
    let scratch = tmp.path().join("scratch");
    fs::create_dir_all(&root)?;
    fs::create_dir_all(&scratch)?;
    Ok((tmp, root, scratch))
}

// ---------------------------------------------------------------- apply_layer

#[test]
fn whiteout_removes_lower_file_and_directory() -> TestResult {
    let (_tmp, root, scratch) = fixture()?;
    let l1 = layer(|t| {
        add_file(t, "etc/a", b"a", 0o644)?;
        add_file(t, "etc/b", b"b", 0o644)?;
        add_file(t, "opt/dir/f", b"f", 0o644)
    })?;
    apply(&root, &scratch, "l1", &l1)?;
    let l2 = layer(|t| {
        add_file(t, "etc/.wh.a", b"", 0o644)?;
        add_file(t, "opt/.wh.dir", b"", 0o644)
    })?;
    let stats = apply(&root, &scratch, "l2", &l2)?;

    assert!(!root.join("etc/a").exists(), "whiteout must delete etc/a");
    assert!(
        !root.join("etc/.wh.a").exists(),
        "whiteout marker must not be materialized"
    );
    assert_eq!(fs::read(root.join("etc/b"))?, b"b");
    assert!(
        !root.join("opt/dir").exists(),
        "directory whiteout removes the tree"
    );
    assert_eq!(stats.whiteouts, 2);
    Ok(())
}

#[test]
fn opaque_whiteout_clears_lower_directory_contents() -> TestResult {
    let (_tmp, root, scratch) = fixture()?;
    let l1 = layer(|t| {
        add_file(t, "d/x", b"x", 0o644)?;
        add_file(t, "d/y", b"y", 0o644)?;
        add_file(t, "keep/z", b"z", 0o644)
    })?;
    apply(&root, &scratch, "l1", &l1)?;
    let l2 = layer(|t| {
        add_file(t, "d/.wh..wh..opq", b"", 0o644)?;
        add_file(t, "d/new", b"n", 0o644)
    })?;
    apply(&root, &scratch, "l2", &l2)?;

    assert!(!root.join("d/x").exists());
    assert!(!root.join("d/y").exists());
    assert_eq!(fs::read(root.join("d/new"))?, b"n");
    assert!(!root.join("d/.wh..wh..opq").exists());
    assert_eq!(fs::read(root.join("keep/z"))?, b"z", "siblings untouched");
    Ok(())
}

#[test]
fn hard_link_is_materialized_as_independent_copy() -> TestResult {
    let (_tmp, root, scratch) = fixture()?;
    let l = layer(|t| {
        add_file(t, "bin/a", b"payload", 0o755)?;
        add_hardlink(t, "bin/b", "bin/a")
    })?;
    let stats = apply(&root, &scratch, "l", &l)?;
    assert_eq!(fs::read(root.join("bin/b"))?, b"payload");
    assert!(fs::symlink_metadata(root.join("bin/b"))?.is_file());
    assert_eq!(stats.hardlinks, 1);
    Ok(())
}

#[test]
fn devices_and_fifos_are_skipped() -> TestResult {
    let (_tmp, root, scratch) = fixture()?;
    let l = layer(|t| {
        add_dir(t, "dev/")?;
        add_special(t, "dev/null", EntryType::Char)?;
        add_special(t, "dev/sda", EntryType::Block)?;
        add_special(t, "dev/pipe", EntryType::Fifo)?;
        add_file(t, "dev/regular", b"r", 0o644)
    })?;
    let stats = apply(&root, &scratch, "l", &l)?;
    assert!(!root.join("dev/null").exists());
    assert!(!root.join("dev/sda").exists());
    assert!(!root.join("dev/pipe").exists());
    assert!(root.join("dev/regular").exists());
    assert_eq!(stats.skipped_special, 3);
    Ok(())
}

#[cfg(unix)]
#[test]
fn setuid_and_setgid_bits_are_stripped() -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, root, scratch) = fixture()?;
    let l = layer(|t| {
        add_file(t, "usr/bin/su", b"x", 0o4755)?;
        add_file(t, "usr/bin/wall", b"x", 0o2755)
    })?;
    apply(&root, &scratch, "l", &l)?;
    for name in ["su", "wall"] {
        let mode = fs::metadata(root.join("usr/bin").join(name))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o6000, 0, "{name} kept setuid/setgid: {mode:o}");
        assert_eq!(mode & 0o755, 0o755, "{name} lost exec bits: {mode:o}");
    }
    Ok(())
}

#[test]
fn path_traversal_entries_are_rejected() -> TestResult {
    let (tmp, root, scratch) = fixture()?;

    let parent = layer(|t| add_raw(t, "../evil", EntryType::Regular, None, b"x"))?;
    let Err(err) = apply(&root, &scratch, "p", &parent) else {
        return Err("expected PathTraversal error for ../evil".into());
    };
    assert!(matches!(err, OciError::PathTraversal(_)), "got {err:?}");
    assert!(!tmp.path().join("evil").exists());

    let nested = layer(|t| add_raw(t, "a/../../evil2", EntryType::Regular, None, b"x"))?;
    let Err(err) = apply(&root, &scratch, "n", &nested) else {
        return Err("expected PathTraversal error for a/../../evil2".into());
    };
    assert!(matches!(err, OciError::PathTraversal(_)), "got {err:?}");

    let abs = layer(|t| add_raw(t, "/etc/passwd", EntryType::Regular, None, b"x"))?;
    let Err(err) = apply(&root, &scratch, "abs", &abs) else {
        return Err("expected PathTraversal error for /etc/passwd".into());
    };
    assert!(matches!(err, OciError::PathTraversal(_)), "got {err:?}");

    let link_up = layer(|t| add_raw(t, "bin/h", EntryType::Link, Some("../../outside"), b""))?;
    let Err(err) = apply(&root, &scratch, "lu", &link_up) else {
        return Err("expected PathTraversal error for link ../../outside".into());
    };
    assert!(matches!(err, OciError::PathTraversal(_)), "got {err:?}");

    let link_abs = layer(|t| add_raw(t, "bin/h", EntryType::Link, Some("/etc/shadow"), b""))?;
    let Err(err) = apply(&root, &scratch, "la", &link_abs) else {
        return Err("expected PathTraversal error for link /etc/shadow".into());
    };
    assert!(matches!(err, OciError::PathTraversal(_)), "got {err:?}");

    let wh_up = layer(|t| add_raw(t, "../.wh.victim", EntryType::Regular, None, b""))?;
    let Err(err) = apply(&root, &scratch, "wu", &wh_up) else {
        return Err("expected PathTraversal error for ../.wh.victim".into());
    };
    assert!(matches!(err, OciError::PathTraversal(_)), "got {err:?}");
    Ok(())
}

#[cfg(unix)]
#[test]
fn symlink_in_lower_layer_cannot_redirect_writes_outside_rootfs() -> TestResult {
    let (tmp, root, scratch) = fixture()?;
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&outside)?;
    let target = outside.to_string_lossy().into_owned();

    let l1 = layer(|t| add_symlink(t, "evil", &target))?;
    apply(&root, &scratch, "l1", &l1)?;
    let l2 = layer(|t| add_file(t, "evil/pwn", b"pwn", 0o644))?;
    let _ = apply(&root, &scratch, "l2", &l2);

    assert!(
        !outside.join("pwn").exists(),
        "write escaped the rootfs through a symlink"
    );

    let rel = layer(|t| add_symlink(t, "up", "../../outside"))?;
    apply(&root, &scratch, "l3", &rel)?;
    let l4 = layer(|t| add_file(t, "up/pwn2", b"pwn", 0o644))?;
    let _ = apply(&root, &scratch, "l4", &l4);
    assert!(!outside.join("pwn2").exists());
    Ok(())
}

#[test]
fn layers_may_be_plain_gzip_or_zstd() -> TestResult {
    let (_tmp, root, scratch) = fixture()?;
    let plain = layer(|t| add_file(t, "p", b"plain", 0o644))?;
    let gzip = gz(&layer(|t| add_file(t, "g", b"gzip", 0o644))?)?;
    let zst = zstd::encode_all(&layer(|t| add_file(t, "z", b"zstd", 0o644))?[..], 3)?;
    apply(&root, &scratch, "plain", &plain)?;
    apply(&root, &scratch, "gzip", &gzip)?;
    apply(&root, &scratch, "zst", &zst)?;
    assert_eq!(fs::read(root.join("p"))?, b"plain");
    assert_eq!(fs::read(root.join("g"))?, b"gzip");
    assert_eq!(fs::read(root.join("z"))?, b"zstd");
    Ok(())
}

// ---------------------------------------------------------------- pull flow

/// Locks a fake-registry mutex, surfacing poisoning as an `OciError` instead of panicking.
fn locked<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>, OciError> {
    m.lock()
        .map_err(|e| OciError::Registry(format!("fake registry mutex poisoned: {e}")))
}

#[derive(Default)]
struct FakeRegistry {
    manifests: Mutex<HashMap<String, Vec<u8>>>,
    blobs: Mutex<HashMap<String, Vec<u8>>>,
    fetched: Mutex<Vec<(String, u64)>>,
    tamper: Mutex<Option<String>>,
}

#[async_trait]
impl OciRegistry for FakeRegistry {
    async fn fetch_manifest(
        &self,
        _repository: &str,
        reference: &str,
    ) -> Result<Vec<u8>, OciError> {
        locked(&self.manifests)?
            .get(reference)
            .cloned()
            .ok_or_else(|| OciError::Registry(format!("404 manifest {reference}")))
    }

    async fn fetch_blob(
        &self,
        _repository: &str,
        digest: &str,
        dest: &Path,
        offset: u64,
    ) -> Result<(), OciError> {
        locked(&self.fetched)?.push((digest.to_string(), offset));
        let mut bytes = locked(&self.blobs)?
            .get(digest)
            .cloned()
            .ok_or_else(|| OciError::Registry(format!("404 blob {digest}")))?;
        if locked(&self.tamper)?.as_deref() == Some(digest) {
            bytes[0] ^= 0xff;
        }
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dest)?;
        f.write_all(&bytes[offset as usize..])?;
        Ok(())
    }
}

impl FakeRegistry {
    fn fetch_count(&self, digest: &str) -> Result<usize, OciError> {
        Ok(locked(&self.fetched)?
            .iter()
            .filter(|(d, _)| d == digest)
            .count())
    }
}

struct Img {
    manifest: Vec<u8>,
    manifest_digest: String,
    config: Vec<u8>,
    config_digest: String,
    layers: Vec<(String, Vec<u8>)>,
}

fn build_image(layers: &[Vec<u8>], marker: &str) -> Img {
    let config = format!(
        r#"{{"architecture":"arm64","os":"linux","config":{{"Env":["PATH=/usr/bin","MARK={marker}"],"WorkingDir":"/work","Cmd":["bash"],"User":"root"}},"rootfs":{{"type":"layers"}}}}"#
    )
    .into_bytes();
    let config_digest = digest_of(&config);
    let layer_descs: Vec<String> = layers
        .iter()
        .map(|l| {
            format!(
                r#"{{"mediaType":"application/vnd.oci.image.layer.v1.tar+gzip","digest":"{}","size":{}}}"#,
                digest_of(l),
                l.len()
            )
        })
        .collect();
    let manifest = format!(
        r#"{{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json","config":{{"mediaType":"application/vnd.oci.image.config.v1+json","digest":"{config_digest}","size":{}}},"layers":[{}]}}"#,
        config.len(),
        layer_descs.join(",")
    )
    .into_bytes();
    Img {
        manifest_digest: digest_of(&manifest),
        manifest,
        config,
        config_digest,
        layers: layers.iter().map(|l| (digest_of(l), l.clone())).collect(),
    }
}

fn register(reg: &FakeRegistry, img: &Img) -> TestResult {
    locked(&reg.manifests)?.insert(img.manifest_digest.clone(), img.manifest.clone());
    let mut blobs = locked(&reg.blobs)?;
    blobs.insert(img.config_digest.clone(), img.config.clone());
    for (d, b) in &img.layers {
        blobs.insert(d.clone(), b.clone());
    }
    Ok(())
}

fn ghost_digest() -> String {
    format!("sha256:{}", "0".repeat(64))
}

/// Index listing an amd64 manifest that is NOT served (picking it would fail) and the real arm64/v8 one.
fn index_for(arm: &Img) -> Vec<u8> {
    format!(
        r#"{{"schemaVersion":2,"mediaType":"application/vnd.oci.image.index.v1+json","manifests":[{{"digest":"{}","platform":{{"architecture":"amd64","os":"linux"}}}},{{"digest":"{}","platform":{{"architecture":"arm64","os":"linux","variant":"v8"}}}}]}}"#,
        ghost_digest(),
        arm.manifest_digest
    )
    .into_bytes()
}

fn puller(tmp: &Path, reg: &Arc<FakeRegistry>) -> (OciPuller, OciLayout) {
    let layout = OciLayout::new(tmp.join("files/linux"));
    (OciPuller::new(layout.clone(), reg.clone()), layout)
}

fn base_layer() -> TestResult<Vec<u8>> {
    layer_gz(|t| {
        add_file(t, "etc/old", b"old", 0o644)?;
        add_file(t, "etc/keep", b"keep", 0o644)?;
        add_file(t, "usr/bin/tool", b"#!tool", 0o755)
    })
}

#[tokio::test]
async fn pull_selects_arm64_applies_layers_in_order_and_shares_base_blob() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let reg = Arc::new(FakeRegistry::default());
    let base = base_layer()?;
    let extra1 = layer_gz(|t| {
        add_file(t, "etc/.wh.old", b"", 0o644)?;
        add_file(t, "app/a.txt", b"A", 0o644)
    })?;
    let extra2 = layer_gz(|t| add_file(t, "app/b.txt", b"B", 0o644))?;
    let img_a = build_image(&[base.clone(), extra1], "A");
    let img_b = build_image(&[base.clone(), extra2], "B");
    register(&reg, &img_a)?;
    register(&reg, &img_b)?;
    locked(&reg.manifests)?.insert("trixie-slim".into(), index_for(&img_a));
    locked(&reg.manifests)?.insert("bookworm".into(), index_for(&img_b));
    let (puller, layout) = puller(tmp.path(), &reg);

    let a = puller.pull("library/debian", "trixie-slim").await?;
    assert_eq!(a.config_digest, img_a.config_digest);
    assert!(a.rootfs_dir.starts_with(layout.images_dir()));
    assert_eq!(fs::read(a.rootfs_dir.join("etc/keep"))?, b"keep");
    assert!(
        !a.rootfs_dir.join("etc/old").exists(),
        "whiteout from layer 2 applied"
    );
    assert_eq!(fs::read(a.rootfs_dir.join("app/a.txt"))?, b"A");
    assert!(a.config.env.contains(&"MARK=A".to_string()));
    assert_eq!(a.config.working_dir, "/work");
    assert_eq!(a.config.cmd, vec!["bash".to_string()]);
    assert_eq!(a.config.user, "root");
    assert!(a.image_dir.join("image-config.json").is_file());

    let base_digest = digest_of(&base);
    assert_eq!(reg.fetch_count(&base_digest)?, 1);

    let b = puller.pull("library/debian", "bookworm").await?;
    assert_eq!(fs::read(b.rootfs_dir.join("app/b.txt"))?, b"B");
    assert_eq!(
        reg.fetch_count(&base_digest)?,
        1,
        "shared base layer must come from the blob cache"
    );

    let again = puller.pull("library/debian", "trixie-slim").await?;
    assert_eq!(again.rootfs_dir, a.rootfs_dir);
    assert_eq!(reg.fetch_count(&base_digest)?, 1);
    Ok(())
}

#[tokio::test]
async fn pull_rejects_tampered_layer_with_digest_mismatch_and_leaves_no_trace() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let reg = Arc::new(FakeRegistry::default());
    let base = base_layer()?;
    let img = build_image(std::slice::from_ref(&base), "T");
    register(&reg, &img)?;
    *locked(&reg.tamper)? = Some(digest_of(&base));
    let (puller, layout) = puller(tmp.path(), &reg);

    let Err(err) = puller.pull("library/debian", &img.manifest_digest).await else {
        return Err("expected DigestMismatch error for tampered layer".into());
    };
    assert!(
        matches!(err, OciError::DigestMismatch { .. }),
        "got {err:?}"
    );
    assert!(
        !layout.blob_path(&digest_of(&base)).exists(),
        "bad blob must not enter the cache"
    );
    let leftovers = fs::read_dir(layout.images_dir())
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(leftovers, 0, "no image or staging dir may remain");
    Ok(())
}

#[tokio::test]
async fn pull_by_digest_verifies_manifest_bytes() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let reg = Arc::new(FakeRegistry::default());
    let img = build_image(&[base_layer()?], "M");
    register(&reg, &img)?;
    let (puller, _layout) = puller(tmp.path(), &reg);

    puller.pull("library/debian", &img.manifest_digest).await?;

    // Registry serves different bytes under a digest reference -> IntegrityFailed.
    let other = build_image(&[base_layer()?], "EVIL");
    locked(&reg.manifests)?.insert(ghost_digest(), other.manifest.clone());
    let Err(err) = puller.pull("library/debian", &ghost_digest()).await else {
        return Err("expected DigestMismatch error for substituted manifest".into());
    };
    assert!(
        matches!(err, OciError::DigestMismatch { .. }),
        "got {err:?}"
    );
    Ok(())
}

#[tokio::test]
async fn pull_rejects_malformed_digest_in_manifest() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let reg = Arc::new(FakeRegistry::default());
    let manifest =
        br#"{"schemaVersion":2,"config":{"digest":"sha256:../../etc","size":1},"layers":[]}"#
            .to_vec();
    locked(&reg.manifests)?.insert("bad".into(), manifest);
    let (puller, _layout) = puller(tmp.path(), &reg);
    let Err(err) = puller.pull("library/debian", "bad").await else {
        return Err("expected Manifest error for malformed digest".into());
    };
    assert!(matches!(err, OciError::Manifest(_)), "got {err:?}");
    Ok(())
}

#[tokio::test]
async fn pull_resumes_partial_blob_with_range_offset() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let reg = Arc::new(FakeRegistry::default());
    let base = base_layer()?;
    let img = build_image(std::slice::from_ref(&base), "R");
    register(&reg, &img)?;
    let (puller, layout) = puller(tmp.path(), &reg);

    let digest = digest_of(&base);
    let half = base.len() / 2;
    fs::create_dir_all(layout.blobs_dir())?;
    fs::write(layout.partial_path(&digest), &base[..half])?;

    let pulled = puller.pull("library/debian", &img.manifest_digest).await?;
    assert_eq!(fs::read(pulled.rootfs_dir.join("etc/keep"))?, b"keep");
    assert!(locked(&reg.fetched)?
        .iter()
        .any(|(d, off)| d == &digest && *off == half as u64));
    assert!(
        !layout.partial_path(&digest).exists(),
        ".part promoted to the final blob"
    );
    Ok(())
}

#[tokio::test]
async fn gc_removes_only_blobs_no_image_references() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let reg = Arc::new(FakeRegistry::default());
    let base = base_layer()?;
    let extra1 = layer_gz(|t| add_file(t, "app/a.txt", b"A", 0o644))?;
    let extra2 = layer_gz(|t| add_file(t, "app/b.txt", b"B", 0o644))?;
    let img_a = build_image(&[base.clone(), extra1.clone()], "A");
    let img_b = build_image(&[base.clone(), extra2.clone()], "B");
    register(&reg, &img_a)?;
    register(&reg, &img_b)?;
    let (puller, layout) = puller(tmp.path(), &reg);
    puller
        .pull("library/debian", &img_a.manifest_digest)
        .await?;
    let b = puller
        .pull("library/debian", &img_b.manifest_digest)
        .await?;

    assert_eq!(puller.gc_blobs()?, 0, "everything is referenced");

    fs::remove_dir_all(&b.image_dir)?;
    let removed = puller.gc_blobs()?;
    assert_eq!(removed, 2, "image B config + its private layer");
    assert!(layout.blob_path(&digest_of(&base)).exists());
    assert!(layout.blob_path(&digest_of(&extra1)).exists());
    assert!(!layout.blob_path(&digest_of(&extra2)).exists());
    Ok(())
}
