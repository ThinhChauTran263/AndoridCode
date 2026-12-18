//! Journaled, atomic install and uninstall transactions (P4-01).
//!
//! Every transaction walks the phases of [`JournalPhase`] and durably records
//! each one in `journal.json`. A crash before `Committed` is rolled back by
//! [`AtomicPackInstaller::recover`]; a crash at `Committed` is finished.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::extract::extract_to_staging;
use super::keys::{verify_pack, PackKeys};
use super::store::{
    load_db, move_rel, prune_empty_parents, read_json, remove_dir_all_if_exists,
    remove_file_if_exists, state_err, write_atomic, write_json, Db, Journal, PackRecord, Plan,
    StatePaths,
};
use super::types::{
    InstallHooks, InstallLayout, InstallReport, JournalPhase, NoHooks, PackInstallError,
    PackManifestV2, RecoveryOutcome,
};

const JOURNAL_FORMAT: u32 = 1;

/// Verifies signed packs, then installs them atomically into the prefix.
pub struct AtomicPackInstaller {
    keys: PackKeys,
    layout: InstallLayout,
    paths: StatePaths,
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

impl AtomicPackInstaller {
    pub fn new(keys: PackKeys, layout: InstallLayout) -> Result<Self, PackInstallError> {
        let invalid = |msg: &str| Err(PackInstallError::InvalidLayout(msg.to_string()));
        if layout.prefix_dir.as_os_str().is_empty() || layout.state_dir.as_os_str().is_empty() {
            return invalid("prefix_dir and state_dir must be set");
        }
        if layout.state_dir.starts_with(&layout.prefix_dir)
            || layout.prefix_dir.starts_with(&layout.state_dir)
        {
            return invalid("prefix_dir and state_dir must not nest");
        }
        if !layout.expected_prefix.starts_with('/') {
            return invalid("expected_prefix must be absolute");
        }
        let paths = StatePaths::new(&layout.state_dir);
        Ok(Self {
            keys,
            layout,
            paths,
        })
    }

    pub fn install(
        &self,
        m: &PackManifestV2,
        archive: &Path,
    ) -> Result<InstallReport, PackInstallError> {
        self.install_with_hooks(m, archive, &NoHooks)
    }

    /// Replays any pending journal, verifies the pack (user, signature,
    /// prefix, SHA-256) before opening the archive, then runs the transaction.
    pub fn install_with_hooks(
        &self,
        m: &PackManifestV2,
        archive: &Path,
        hooks: &dyn InstallHooks,
    ) -> Result<InstallReport, PackInstallError> {
        self.recover()?;
        let key_slot = verify_pack(&self.keys, &self.layout, m, archive)?;
        let db = load_db(&self.paths)?;
        let files_written = self.transact(&m.pack_name, hooks, || {
            let staged = extract_to_staging(archive, &self.paths.staging())?;
            self.install_plan(&db, m, staged)
        })?;
        Ok(InstallReport {
            pack_name: m.pack_name.clone(),
            version: m.version.clone(),
            files_written,
            key_slot,
        })
    }

    /// Removes a pack; files still owned by another pack stay in place.
    pub fn uninstall(&self, name: &str) -> Result<(), PackInstallError> {
        self.recover()?;
        let db = load_db(&self.paths)?;
        let Some(record) = db.packs.get(name) else {
            return Err(PackInstallError::NotInstalled(name.to_string()));
        };
        let mut plan = Plan::default();
        for rel in record.files.keys() {
            if db.other_owner(rel, name).is_none() && exists(&self.layout.prefix_dir.join(rel)) {
                plan.backed_up.push(rel.clone());
            }
        }
        let mut new_db = db.clone();
        new_db.packs.remove(name);
        plan.new_db = new_db;
        self.transact(name, &NoHooks, || Ok(plan)).map(|_| ())
    }

    /// Committed state only; call `recover()` first after a crash.
    pub fn installed_version(&self, name: &str) -> Result<Option<String>, PackInstallError> {
        Ok(load_db(&self.paths)?
            .packs
            .get(name)
            .map(|r| r.version.clone()))
    }

    /// Number of installed packs that own the prefix-relative `path`.
    pub fn refcount(&self, path: &str) -> Result<usize, PackInstallError> {
        Ok(load_db(&self.paths)?.refcount(path))
    }

    /// Finishes or undoes an interrupted transaction. Idempotent.
    pub fn recover(&self) -> Result<RecoveryOutcome, PackInstallError> {
        let Some(journal) = read_json::<Journal>(&self.paths.journal())? else {
            remove_dir_all_if_exists(&self.paths.txn())?;
            return Ok(RecoveryOutcome::Clean);
        };
        if journal.format != JOURNAL_FORMAT {
            return Err(state_err(format!(
                "unsupported journal format {}",
                journal.format
            )));
        }
        if journal.phase == JournalPhase::Committed {
            let plan = journal
                .plan
                .as_ref()
                .ok_or_else(|| state_err("committed journal without plan"))?;
            self.finish_commit(plan)?;
            return Ok(RecoveryOutcome::Completed);
        }
        self.rollback(&journal)?;
        Ok(RecoveryOutcome::RolledBack(journal.phase))
    }

    fn install_plan(
        &self,
        db: &Db,
        m: &PackManifestV2,
        staged: BTreeMap<String, String>,
    ) -> Result<Plan, PackInstallError> {
        let name = m.pack_name.as_str();
        let prefix = &self.layout.prefix_dir;
        let mut plan = Plan::default();
        for (rel, hash) in &staged {
            if let Some((owner, owned)) = db.other_owner(rel, name) {
                if owned != hash {
                    return Err(PackInstallError::SharedFileConflict {
                        path: rel.clone(),
                        owner: owner.to_string(),
                    });
                }
                continue;
            }
            if exists(&prefix.join(rel)) {
                plan.backed_up.push(rel.clone());
            } else {
                plan.created.push(rel.clone());
            }
            plan.promote.push(rel.clone());
        }
        if let Some(old) = db.packs.get(name) {
            for rel in old.files.keys() {
                let unowned = db.other_owner(rel, name).is_none();
                if !staged.contains_key(rel) && unowned && exists(&prefix.join(rel)) {
                    plan.backed_up.push(rel.clone());
                }
            }
        }
        let mut new_db = db.clone();
        let record = PackRecord {
            version: m.version.clone(),
            files: staged,
        };
        new_db.packs.insert(name.to_string(), record);
        plan.new_db = new_db;
        Ok(plan)
    }

    /// Runs one transaction; any failure other than a simulated crash is
    /// rolled back inline before the error is returned.
    fn transact(
        &self,
        name: &str,
        hooks: &dyn InstallHooks,
        make_plan: impl FnOnce() -> Result<Plan, PackInstallError>,
    ) -> Result<usize, PackInstallError> {
        match self.run(name, hooks, make_plan) {
            Err(e)
                if !matches!(e, PackInstallError::Interrupted(_))
                    && self.paths.journal().exists() =>
            {
                match self.recover() {
                    Ok(_) => Err(e),
                    Err(re) => Err(state_err(format!("{e}; rollback failed: {re}"))),
                }
            }
            other => other,
        }
    }

    fn run(
        &self,
        name: &str,
        hooks: &dyn InstallHooks,
        make_plan: impl FnOnce() -> Result<Plan, PackInstallError>,
    ) -> Result<usize, PackInstallError> {
        let p = &self.paths;
        let prefix = &self.layout.prefix_dir;
        remove_dir_all_if_exists(&p.txn())?;
        fs::create_dir_all(p.txn())?;
        let db_existed = p.db().exists();
        if db_existed {
            write_atomic(&p.db_backup(), &fs::read(p.db())?)?;
        }
        let mut journal = Journal {
            format: JOURNAL_FORMAT,
            pack_name: name.to_string(),
            phase: JournalPhase::Prepared,
            db_existed,
            plan: None,
        };
        self.advance(&mut journal, JournalPhase::Prepared, hooks)?;
        let plan = make_plan()?;
        journal.plan = Some(plan.clone());
        self.advance(&mut journal, JournalPhase::Staged, hooks)?;
        for rel in &plan.backed_up {
            move_rel(prefix, &p.backup(), rel)?;
        }
        self.advance(&mut journal, JournalPhase::BackedUp, hooks)?;
        for rel in &plan.promote {
            move_rel(&p.staging(), prefix, rel)?;
        }
        self.advance(&mut journal, JournalPhase::Promoted, hooks)?;
        write_json(&p.db(), &plan.new_db)?;
        self.advance(&mut journal, JournalPhase::DbUpdated, hooks)?;
        self.advance(&mut journal, JournalPhase::Committed, hooks)?;
        self.finish_commit(&plan)?;
        Ok(plan.promote.len())
    }

    fn advance(
        &self,
        journal: &mut Journal,
        phase: JournalPhase,
        hooks: &dyn InstallHooks,
    ) -> Result<(), PackInstallError> {
        journal.phase = phase;
        write_json(&self.paths.journal(), journal)?;
        hooks.after_phase(phase)
    }

    fn finish_commit(&self, plan: &Plan) -> Result<(), PackInstallError> {
        for rel in plan.backed_up.iter().filter(|r| !plan.promote.contains(r)) {
            prune_empty_parents(&self.layout.prefix_dir, rel);
        }
        remove_dir_all_if_exists(&self.paths.txn())?;
        remove_file_if_exists(&self.paths.journal())
    }

    /// State-based undo: safe to rerun after a crash at any point inside it.
    /// The journal is removed before `txn/` so the backups outlive it.
    fn rollback(&self, journal: &Journal) -> Result<(), PackInstallError> {
        let p = &self.paths;
        let prefix = &self.layout.prefix_dir;
        if let Some(plan) = &journal.plan {
            for rel in &plan.created {
                remove_file_if_exists(&prefix.join(rel))?;
                prune_empty_parents(prefix, rel);
            }
            for rel in &plan.backed_up {
                if exists(&p.backup().join(rel)) {
                    remove_file_if_exists(&prefix.join(rel))?;
                    move_rel(&p.backup(), prefix, rel)?;
                }
            }
        }
        if journal.db_existed {
            write_atomic(&p.db(), &fs::read(p.db_backup())?)?;
        } else {
            remove_file_if_exists(&p.db())?;
        }
        remove_file_if_exists(&p.journal())?;
        remove_dir_all_if_exists(&p.txn())
    }
}
