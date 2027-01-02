// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use std::fs::{self, File};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;

pub(super) mod disposable;

pub(super) fn temporary() -> tempfile::Builder<'static, 'static> {
    let builder = tempfile::Builder::new();
    #[cfg(unix)]
    let mut builder = builder;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder
}
pub(super) const LOCK: &str = ".rs-key-lab";

fn digest(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
}

// Released Native 0.1.2 executables and their embedded source archives.
// Windows packaged different source bytes. Never mix hashes across the pairs.
fn native_012(saved: &Value, current: &Value) -> bool {
    let source = match saved["artifacts"]["native"].as_str() {
        Some("b651bf9fbc71c96a022993c120ebca1ad86311dd76ecdc8dab502adbc3079ae9") => {
            "c6ab69d24b15ca316f0923ebff288c81bf8018b24dd247b872bbcc6120fe57d9"
        }
        Some(
            "a77bf871e65c63ba710ce125d5b1b680f06702989d42b63b9670f123023c6db3"
            | "ec0b392a8e7f2c8d2da98af107502628c7ff3071e0dfe6012c2c1b130677132f"
            | "ebdff543e3031dbf6da23f40d80fdd9a443cea86196947609a1d2a024c3cc5e2",
        ) => "7ef4d1704076517489b127b95219854d35dba39a01cd44026a0f94d7eca2a158",
        _ => return false,
    };
    saved["source_hash"] == source
        && saved["revision"] == "1ed9e693f2f7b96016502a42ac807d67c5629ea7"
        && matches!(
            saved["board"].as_str(),
            Some("default" | "waveshare-rp2350-touch-lcd-2.8")
        )
        && saved["features"].as_array().is_some_and(Vec::is_empty)
        && current["version"] == "0.1.3"
        && current["backend"] == "native"
        && current["worker"]["protocol"] == 1
        && current["worker"]["build_id"] == "builtin"
}

// The built-in worker shares an executable with the GUI. Repackaging or signing
// it changes the executable digest even when all device inputs are identical.
pub(super) fn compatible(saved: &Value, backend: &str, current: &Value) -> bool {
    let artifact = &saved["artifacts"][backend];
    if saved["board"] != current["board"] || saved["features"] != current["features"] {
        return false;
    }
    if !digest(&current["sha256"]) {
        return false;
    }
    if artifact == &current["sha256"] {
        return true;
    }
    backend == "native"
        && current["source"] == "builtin"
        && saved["build_id"].is_null()
        && saved["requested_revision"].is_null()
        && digest(artifact)
        && digest(&current["source_hash"])
        && (saved["source_hash"] == current["source_hash"] || native_012(saved, current))
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
#[cfg(windows)]
pub(super) mod windows;
#[cfg(windows)]
pub(super) fn user_sid() -> Result<String> {
    let root = std::env::var_os("SystemRoot").context("missing Windows directory")?;
    let result = crate::child::command(PathBuf::from(root).join(r"System32\whoami.exe"))
        .args(["/user", "/fo", "csv", "/nh"])
        .output()?;
    ensure!(
        result.status.success(),
        "cannot identify the current Windows user"
    );
    let csv = String::from_utf8_lossy(&result.stdout);
    let (_, field) = csv
        .trim()
        .rsplit_once(',')
        .context("missing Windows user SID")?;
    let sid = field.trim_matches('"');
    ensure!(
        sid.strip_prefix("S-1-").is_some_and(|s| s
            .split('-')
            .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))),
        "invalid Windows user SID"
    );
    Ok(sid.to_owned())
}
pub fn private(dir: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(dir)?;
    let st = fs::symlink_metadata(dir)?;
    ensure!(st.is_dir(), "expected a private directory");
    #[cfg(unix)]
    ensure!(
        st.uid() == rustix::process::getuid().as_raw() && st.mode() & 0o077 == 0,
        "directory must belong to this user and have mode 0700"
    );
    Ok(())
}
pub fn secret_file(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(meta.is_file(), "expected a regular secrets file");
    #[cfg(unix)]
    ensure!(
        meta.mode() & 0o077 == 0 && meta.uid() == rustix::process::getuid().as_raw(),
        "use a private secrets file (0600)"
    );
    Ok(())
}
pub fn lock(dir: &Path) -> Result<File> {
    private(dir)?;
    let marker = dir.join(LOCK);
    if !marker.exists() {
        ensure!(
            fs::read_dir(dir)?.next().is_none(),
            "use an empty directory or an emulator store"
        );
        File::create_new(&marker)?;
    }
    for entry in fs::read_dir(dir)? {
        ensure!(
            entry?.file_type()?.is_file(),
            "store may contain only regular files"
        )
    }
    let f = File::options().read(true).write(true).open(marker)?;
    f.try_lock().context("device store in use")?;
    Ok(f)
}
pub fn read(path: &Path) -> Result<Value> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "expected a regular metadata file"
    );
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
pub(super) fn copy_state(source: &Path, target: &Path) -> Result<()> {
    for item in fs::read_dir(source)? {
        let item = item?;
        let name = item.file_name();
        let name = name.to_str().context("invalid store filename")?;
        if matches!(
            name,
            "native.store"
                | "picoem.store"
                | "picoem.store.otp"
                | "native.store.otp"
                | ".build.json"
                | "manifest.json"
        ) {
            ensure!(item.file_type()?.is_file(), "invalid snapshot file");
            let mut out = File::create_new(target.join(name))?;
            std::io::copy(&mut File::open(item.path())?, &mut out)?;
            out.sync_all()?;
            ensure!(
                profile::digest(target.join(name))? == profile::digest(item.path())?,
                "state copy incomplete"
            );
        }
    }
    Ok(())
}
pub fn snapshot(source: &Path, dest: &Path, stopping: &AtomicBool) -> Result<Value> {
    ensure!(!stopping.load(Ordering::Relaxed), "preparation interrupted");
    ensure!(
        source.join(LOCK).is_file(),
        "snapshot requires an existing store"
    );
    let _locked = lock(source)?;
    ensure!(
        source.join("native.store").is_file() || source.join("picoem.store").is_file(),
        "empty store"
    );
    ensure!(!dest.exists(), "snapshot destination must be new");
    let parent = std::path::absolute(dest)?;
    let tmp = temporary()
        .prefix(".rsk-snapshot-")
        .tempdir_in(parent.parent().context("missing parent")?)?;
    private(tmp.path())?;
    copy_state(source, tmp.path())?;
    File::create_new(tmp.path().join(LOCK))?;
    ensure!(!stopping.load(Ordering::Relaxed), "preparation interrupted");
    fs::rename(tmp.path(), dest)?;
    Ok(json!({"snapshot":dest}))
}

pub(super) struct Disposable {
    guard: File,
    directory: TempDir,
}

pub struct Workspace {
    _lock: File,
    _temp: Option<TempDir>,
    pub root: PathBuf,
    baseline: Option<Disposable>,
}
pub(super) const SESSION: &str = ".rsk-session";

pub(super) fn marked(root: &Path) -> Result<bool> {
    match fs::symlink_metadata(root.join(SESSION)) {
        Ok(m) => {
            ensure!(m.is_file() && m.len() == 0, "invalid session marker");
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

impl Workspace {
    // Lives in the writable generation. Copies and restored snapshots start clean.
    pub fn begin_session(&self) -> Result<bool> {
        if marked(&self.root)? {
            return Ok(true);
        }
        File::create_new(self.root.join(SESSION))?.sync_all()?;
        Ok(false)
    }

    pub fn end_session(&self) -> Result<()> {
        fs::remove_file(self.root.join(SESSION))?;
        Ok(())
    }

    pub fn open(args: &NewKey, build: &profile::Build) -> Result<Self> {
        let (root, guard, temp) = if let Some(root) = &args.store {
            (root.clone(), lock(root)?, None)
        } else {
            let Disposable { guard, directory } = Disposable::new("rsk-")?;
            (directory.path().to_owned(), guard, Some(directory))
        };
        let backend = args.backend.name();
        let filename = format!("{backend}.store");
        let existing = root.join(".build.json").exists()
            || root.join("native.store").exists()
            || root.join("picoem.store").exists();
        ensure!(
            !existing || args.profile.is_none() && args.restore.is_none(),
            "cannot prepare an existing key"
        );
        ensure!(
            !root.join("manifest.json").exists(),
            "use --restore for prepared snapshots"
        );
        if existing {
            ensure!(
                root.join(&filename).is_file(),
                "store belongs to another backend"
            )
        }
        if let Some(src) = &args.restore {
            ensure!(src.join(LOCK).is_file(), "unmarked snapshot");
            let _source = lock(src)?;
            ensure!(src.join(&filename).is_file(), "snapshot missing backend");
            if src.join("manifest.json").exists() {
                let m = read(&src.join("manifest.json"))?;
                let recorded = &m["builds"][backend];
                ensure!(
                    m["format"] == "rs-key-lab-store-v1"
                        && m["version"] == 1
                        && m["provisioner"] == 1
                        && m["lab"].is_string()
                        && recorded["backend"] == backend
                        && recorded["board"] == build.metadata["board"]
                        && recorded["features"] == build.metadata["features"]
                        && recorded["sha256"] == build.metadata["sha256"],
                    "incompatible prepared snapshot"
                );
                let files = m["state"][backend]
                    .as_object()
                    .context("missing file list")?;
                let otp = format!("{filename}.otp");
                ensure!(
                    files.contains_key(&filename)
                        && (args.backend != Backend::Picoem || files.contains_key(&otp))
                        && files.contains_key(&otp) == src.join(&otp).exists(),
                    "incomplete prepared snapshot"
                );
                for (file, hash) in files {
                    ensure!(
                        file == &filename || *file == format!("{filename}.otp"),
                        "invalid file in snapshot"
                    );
                    ensure!(
                        hash == &profile::digest(src.join(file))?,
                        "snapshot changed"
                    );
                }
            }
            copy_state(src, &root)?;
            if root.join("manifest.json").exists() {
                fs::remove_file(root.join("manifest.json"))?;
            }
        }
        let path = root.join(".build.json");
        if path.exists() {
            let previous = read(&path)?;
            ensure!(
                compatible(&previous, backend, &build.metadata),
                "incompatible store or build. Keep a copy and reopen it with its original {backend} build"
            );
            if args.backend == Backend::Native {
                crate::store::check_image(&root.join(&filename))?;
            }
        }
        Ok(Self {
            _temp: temp,
            _lock: guard,
            root,
            baseline: None,
        })
    }
    pub fn commit(&self, build: &profile::Build, args: &NewKey) -> Result<()> {
        let path = self.root.join(".build.json");
        if !path.exists() {
            let backend = args.backend.name();
            let info = json!({"board":build.metadata["board"],"features":build.metadata["features"],
                "build_id":build.metadata["build_id"],"requested_revision":build.metadata["requested_revision"],"revision":build.metadata["revision"],"source_hash":build.metadata["source_hash"],"artifacts":{(backend):build.metadata["sha256"]},"identity":build.identity,"usb":build.usb});
            let mut file = tempfile::NamedTempFile::new_in(&self.root)?;
            serde_json::to_writer(&mut file, &info)?;
            file.as_file().sync_all()?;
            file.persist_noclobber(path)?;
        }
        Ok(())
    }
    pub fn freeze(&mut self) -> Result<&Path> {
        let baseline = self
            .baseline
            .insert(Disposable::copy(disposable::BASE, &self.root)?);
        Ok(baseline.directory.path())
    }
    pub fn prepare_restore(&self) -> Result<Disposable> {
        let initial = self
            .baseline
            .as_ref()
            .context("only disposable keys can restore")?;
        Disposable::copy("rsk-copy-", initial.directory.path())
    }
    pub fn install(&mut self, restore: Disposable) {
        self.root = restore.directory.path().to_owned();
        self._lock = restore.guard;
        self._temp = Some(restore.directory);
    }
}
