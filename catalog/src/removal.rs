//! A single reversible rename. The catalog index is only a lookup key.
use super::*;
use evidence::now;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Mutex;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Session(Mutex<Option<Draft>>);

#[derive(Clone, Serialize, Debug)]
pub struct RemovalPlan {
    pub id: String,
    pub source: PathBuf,
    pub keeper: PathBuf,
    pub archive: PathBuf,
    pub destination: PathBuf,
    pub head: String,
    pub phrase: String,
    pub expires: i64,
    pub bytes: u64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct RemovalReceipt {
    pub id: String,
    pub source: PathBuf,
    pub keeper: PathBuf,
    pub archive: PathBuf,
    pub destination: PathBuf,
    pub state: String,
    pub reviewed: i64,
}
#[derive(Serialize, Deserialize)]
struct Record {
    receipt: RemovalReceipt,
    original_id: String,
    parent_id: String,
    digest: String,
}
#[derive(Serialize, Deserialize)]
struct Signed {
    record: Record,
    tag: String,
}

struct Draft {
    plan: RemovalPlan,
    id: String,
    keeper: String,
    evidence: Proof,
}
#[derive(PartialEq)]
struct Proof {
    designated: Option<String>,
    source: PathBuf,
    keeper: PathBuf,
    parent_id: String,
    head: String,
    files: Vec<Member>,
    kept: Vec<Member>,
    archive: PathBuf,
    checksum: String,
}
fn fingerprint(files: &[Member]) -> Res<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(files).map_err(err)?)
    ))
}
fn veto(path: &Path, files: &[Member]) -> Res<()> {
    actions::check_keep(path)?;
    if files.iter().any(|m| {
        m.path
            .split('/')
            .any(|n| n.eq_ignore_ascii_case(".projectarium-keep"))
    }) {
        return Err("A keep marker protects this checkout".into());
    }
    Ok(())
}
fn vacant(path: &Path) -> Res<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("Destination occupied or inaccessible. Nothing was overwritten.".into()),
    }
}
fn fresh(plan: &RemovalPlan) -> Res<()> {
    fresh_at(plan.expires, now()?)
}
fn fresh_at(expires: i64, check: i64) -> Res<()> {
    if check >= expires || check < expires.saturating_sub(300) {
        return Err("Removal review expired".into());
    }
    Ok(())
}
fn parent(path: &Path) -> Res<&Path> {
    path.parent().ok_or_else(|| "Missing parent".into())
}

// Inspect names and exact bytes once more after Git checks. Holding a directory
// handle alone does not prevent writes to its children.
fn seal(root: &Path, files: &[Member], stored: bool) -> Res<()> {
    if source::inventory(root, true, &|| Ok(()), stored)? != files {
        return Err("Checkout contents changed during verification".into());
    }
    Ok(())
}

impl Catalog {
    // Do not journal a move with a session key that cannot survive a restart.
    pub(super) fn pin_receipt_key(&self) -> Res<File> {
        use std::io::Read;
        let mut file = source::open_file(&self.home, "origin.key")?;
        let mut bytes = [0; 32];
        file.read_exact(&mut bytes).map_err(err)?;
        if file.metadata().map_err(err)?.len() != 32 || bytes != self.origin_key {
            return Err("Catalog key changed. Leave checkouts in place.".into());
        }
        Ok(file)
    }

    // A successful rename can trigger watcher reconciliation just before the
    // user requests recovery. Only retry lock acquisition, never a move.
    pub(super) fn removal_writer(&self) -> Res<WriterGuard> {
        self.patient_writer(5)
    }

    /// The writer for something the user asked for: a background check or
    /// scan that holds it briefly must not turn into an error.
    pub(super) fn patient_writer(&self, seconds: u64) -> Res<WriterGuard> {
        let start = std::time::Instant::now();
        loop {
            match self.writer() {
                Err(e)
                    if e.starts_with("Catalog busy.")
                        && start.elapsed() < std::time::Duration::from_secs(seconds) =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(50))
                }
                result => return result,
            }
        }
    }
    fn location_for_removal(&self, path: &Path) -> Res<String> {
        let base = parent(path)?;
        let roots = self.configured()?;
        if locations::blocked(path)
            || locations::inventory_only(path)
            || roots.iter().any(|r| r.path.starts_with(path))
            || !roots.iter().any(|r| {
                base.starts_with(&r.path) && checked_directory(&r.path).as_ref() == Ok(&r.id)
            })
        {
            return Err(
                "Choose an independent checkout below a current root, outside protected locations"
                    .into(),
            );
        }
        let parent_id = checked_directory(base)?;
        if plain_path(base)? != base {
            return Err("Original parent changed".into());
        }
        actions::check_keep(base)?;
        for ancestor in base.ancestors() {
            vacant(&ancestor.join(".git")).map_err(|_| "Nested or unverifiable Git parent")?;
        }
        Ok(parent_id)
    }
    fn removal_proof(&self, id: &str, keeper: &str) -> Res<(Proof, [File; 3])> {
        self.storage_check()?;
        let a = self.detail(id)?.project.candidate;
        let b = self.detail(keeper)?.project.candidate;
        if a.id == b.id
            || a.group.is_none()
            || a.group == b.group
            || a.path.starts_with(&b.path)
            || b.path.starts_with(&a.path)
            || [&a, &b].iter().any(|c| {
                c.kind != DiscoveryKind::Git
                    || c.parent.is_some()
                    || locations::inventory_only(&c.path)
            })
        {
            return Err("Choose two separate, independent local Git checkouts".into());
        }
        let parent_id = self.location_for_removal(&a.path)?;
        if !a.id.starts_with("w-") || a.id.split('-').nth(1) != self.home_id.split('-').nth(1) {
            return Err("Quarantine requires the same local NTFS volume as the catalog".into());
        }
        self.live(&a)?;
        self.live(&b)?;
        let designated = self.check_keeper(&a, &b)?;
        actions::check_keep(&a.path)?;
        let (files, git) = source::inspect(&a.path, true, &|| Ok(()))?;
        veto(&a.path, &files)?;
        let (kept, _) = source::inspect(&b.path, true, &|| Ok(()))?;
        let head = redundancy::prove(&a.path, &files, &b.path, &kept, &self.origin_key)?;
        let r = self
            .archives()?
            .into_iter()
            .find(|r| r.source == a.path && r.excluded.is_empty())
            .ok_or("Create a verified ZIP of this checkout with no omissions before removal.")?;
        let guard = self.prove_backup(&r, &files, &git)?;
        self.live(&b)?;
        self.live(&a)?;
        Ok((
            Proof {
                designated,
                source: a.path,
                keeper: b.path,
                head,
                parent_id,
                files,
                kept,
                archive: r.destination,
                checksum: r.sha256,
            },
            guard,
        ))
    }
    pub fn removal_review(&self, id: &str, keeper: &str) -> Res<RemovalPlan> {
        let _writer = self.removal_writer()?;
        let _home = quarantine::lock_directory(&self.home)?;
        let _key = self.pin_receipt_key()?;
        let mut slot = self.removal.0.lock().map_err(|_| "Review unavailable")?;
        *slot = None;
        let (evidence, _zip) = self.removal_proof(id, keeper)?;
        let nonce = Uuid::new_v4().to_string();
        let destination = self.home.join(format!("checkout-{nonce}")).join("project");
        let plan = RemovalPlan {
            id: nonce,
            source: evidence.source.clone(),
            keeper: evidence.keeper.clone(),
            archive: evidence.archive.clone(),
            destination,
            head: evidence.head.clone(),
            bytes: evidence
                .files
                .iter()
                .try_fold(0u64, |v, m| v.checked_add(m.bytes))
                .ok_or("Size overflow")?,
            phrase: format!("QUARANTINE {}", &Uuid::new_v4().simple().to_string()[..10]),
            expires: now()? + 300,
        };
        *slot = Some(Draft {
            plan: plan.clone(),
            id: id.into(),
            keeper: keeper.into(),
            evidence,
        });
        Ok(plan)
    }
    fn sign_record(&self, record: &Record) -> Res<String> {
        Ok(discovery::receipt_tag(
            &self.origin_key,
            &serde_json::to_string(record).map_err(err)?,
        ))
    }
    pub fn removal_apply(&self, id: &str, confirmation: &str) -> Res<RemovalReceipt> {
        let d = self
            .removal
            .0
            .lock()
            .map_err(|_| "Review unavailable")?
            .take()
            .ok_or("Review this checkout again")?;
        if d.plan.id != id || d.plan.phrase != confirmation {
            return Err("Confirmation does not match. Review again.".into());
        }
        fresh(&d.plan)?;
        let _writer = self.removal_writer()?;
        let _home = quarantine::lock_directory(&self.home)?;
        let _key = self.pin_receipt_key()?;
        let (proof, _zip) = self.removal_proof(&d.id, &d.keeper)?;
        if proof != d.evidence {
            return Err("Checkout, surviving copy or archive changed. Review again.".into());
        }
        let _keeper = quarantine::lock_directory(&proof.keeper)?;
        actions::check_keep(&self.home)?;
        let dir = parent(&d.plan.destination)?;
        fs::create_dir(dir).map_err(err)?;
        let _pin = quarantine::lock_directory(dir)?;
        let receipt = RemovalReceipt {
            id: id.into(),
            source: proof.source.clone(),
            keeper: proof.keeper.clone(),
            archive: proof.archive,
            destination: d.plan.destination.clone(),
            state: "pending".into(),
            reviewed: d.plan.expires - 300,
        };
        let record = Record {
            receipt: receipt.clone(),
            original_id: d.id.clone(),
            parent_id: proof.parent_id.clone(),
            digest: fingerprint(&proof.files)?,
        };
        let signed = Signed {
            tag: self.sign_record(&record)?,
            record,
        };
        archive::save(&dir.join("receipt.json"), &signed)?;
        let _ledger = source::open_file(dir, "receipt.json")?;
        let kept_stamp = listing(&proof.keeper, &proof.kept)?;
        let stamp = listing(&proof.source, &proof.files)?;
        seal(&proof.keeper, &proof.kept, false)?;
        seal(&proof.source, &proof.files, false)?;
        self.storage_check()?;
        quarantine::move_checkout(&proof.source, &receipt.destination, &d.id, &|| {
            fresh(&d.plan)?;
            if self.location_for_removal(&proof.source)? != proof.parent_id
                || identity(&proof.keeper)? != d.keeper
            {
                return Err("Source parent or survivor changed".into());
            }
            if listing(&proof.keeper, &proof.kept)? != kept_stamp
                || listing(&proof.source, &proof.files)? != stamp
            {
                return Err("Checkout changed during the final check".into());
            }
            actions::check_keep(dir)?;
            actions::check_keep(&proof.source)?;
            fresh(&d.plan)
        })?;
        if seal(&receipt.destination, &proof.files, true).is_err()
            || checked_directory(&receipt.destination).as_ref() != Ok(&d.id)
        {
            return Err("Checkout moved to quarantine, but its contents need inspection. Use checkout history and the verified ZIP.".into());
        }
        Ok(RemovalReceipt {
            state: "quarantined".into(),
            ..receipt
        })
    }
    fn removal_record(&self, id: &str) -> Res<Record> {
        if Uuid::parse_str(id).map_err(err)?.to_string() != id {
            return Err("Invalid removal ID".into());
        }
        let dir = self.home.join(format!("checkout-{id}"));
        let _pin = quarantine::lock_directory(&dir)?;
        let Signed { mut record, tag } = archive::load(&dir, "receipt.json")?;
        if self.sign_record(&record)? != tag
            || record.receipt.id != id
            || record.receipt.destination != dir.join("project")
        {
            return Err("Invalid removal receipt".into());
        }
        let r = &mut record.receipt;
        r.state = if checked_directory(&r.destination).as_ref() == Ok(&record.original_id) {
            "quarantined"
        } else if vacant(&r.destination).is_ok()
            && checked_directory(&r.source).as_ref() == Ok(&record.original_id)
            && checked_directory(parent(&r.source)?).as_ref() == Ok(&record.parent_id)
        {
            if archive::load::<String>(&dir, "restored.json").as_ref()
                == Ok(&discovery::receipt_tag(
                    &self.origin_key,
                    &format!("restored-{id}"),
                ))
            {
                "restored"
            } else {
                "pending"
            }
        } else {
            "unavailable"
        }
        .into();
        Ok(record)
    }
    pub fn removals(&self) -> Res<Vec<RemovalReceipt>> {
        let _pin = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let mut rows = vec![];
        for e in fs::read_dir(&self.home).map_err(err)? {
            let entry = e.map_err(err)?;
            let name = entry.file_name();
            if let Some(id) = name.to_str().and_then(|n| n.strip_prefix("checkout-")) {
                if let Ok(record) = self.removal_record(id) {
                    rows.push(record.receipt)
                } else {
                    rows.push(RemovalReceipt {
                        id: id.to_owned(),
                        source: PathBuf::new(),
                        keeper: PathBuf::new(),
                        archive: PathBuf::new(),
                        destination: entry.path(),
                        state: "unavailable".into(),
                        reviewed: 0,
                    });
                }
            }
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.reviewed));
        Ok(rows)
    }
    pub fn recover_checkout(&self, id: &str) -> Res<RemovalReceipt> {
        let _writer = self.removal_writer()?;
        let _home = quarantine::lock_directory(&self.home)?;
        let _key = self.pin_receipt_key()?;
        self.storage_check()?;
        let record = self.removal_record(id)?;
        let r = record.receipt;
        if r.state != "quarantined" {
            return Err("Quarantined checkout unavailable".into());
        }
        let base = parent(&r.destination)?;
        let _pin = quarantine::lock_directory(base)?;
        let _receipt = source::open_file(base, "receipt.json")?;
        let original = || {
            if self.location_for_removal(&r.source)? != record.parent_id {
                return Err("Original parent changed".into());
            }
            vacant(&r.source)
        };
        original()?;
        vacant(&base.join("restored.json"))?;
        let files = source::inventory(&r.destination, true, &|| Ok(()), true)?;
        if fingerprint(&files)? != record.digest {
            return Err("Quarantined checkout changed. Use verified ZIP recovery.".into());
        }
        veto(&r.destination, &files)?;
        let stamp = listing(&r.destination, &files)?;
        seal(&r.destination, &files, true)?;
        quarantine::move_checkout(&r.destination, &r.source, &record.original_id, &|| {
            self.storage_check()?;
            original()?;
            if listing(&r.destination, &files)? != stamp {
                return Err("Quarantine changed during recovery".into());
            }
            actions::check_keep(&r.destination)
        })?;
        seal(&r.source, &files, false).map_err(|_| {
            "Recovered to original location but content verification failed. Inspect before using."
        })?;
        archive::save(
            &base.join("restored.json"),
            &discovery::receipt_tag(&self.origin_key, &format!("restored-{id}")),
        )
        .map_err(|_| {
            "Recovered to the original location but could not write the completion record"
        })?;
        Ok(RemovalReceipt {
            state: "restored".into(),
            ..r
        })
    }
}
// Re-enumerate under the rename handle. A new entry, including a new
// directory with a keep marker, must invalidate the earlier inventory.
type Listing = std::collections::BTreeMap<String, (String, u64, std::time::SystemTime)>;
fn listing(root: &Path, files: &[Member]) -> Res<Listing> {
    let expected: std::collections::HashMap<_, _> =
        files.iter().map(|f| (f.path.as_str(), f)).collect();
    let mut stack = vec![String::new()];
    let mut seen = Listing::new();
    while let Some(prefix) = stack.pop() {
        let base = if prefix.is_empty() {
            root.to_owned()
        } else {
            root.join(&prefix)
        };
        if linked(&fs::symlink_metadata(&base).map_err(err)?) {
            return Err("Linked checkout member".into());
        }
        for item in fs::read_dir(base).map_err(err)? {
            let entry = item.map_err(err)?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Unsupported name")?;
            let rel = format!("{prefix}{name}");
            let member = expected
                .get(rel.as_str())
                .ok_or("A checkout entry appeared after review")?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(err)?;
            if linked(&meta)
                || meta.is_dir() != member.directory
                || (!member.directory && (!meta.is_file() || meta.len() != member.bytes))
            {
                return Err("Checkout member changed".into());
            }
            if member.directory {
                stack.push(format!("{rel}/"))
            }
            if seen
                .insert(
                    rel,
                    (identity(&path)?, meta.len(), meta.modified().map_err(err)?),
                )
                .is_some()
            {
                return Err("Ambiguous entry".into());
            }
        }
    }
    if seen.len() != files.len() {
        return Err("Checkout contents changed".into());
    }
    Ok(seen)
}

#[test]
fn approval_requires_clock_inside_review_window() {
    assert!(fresh_at(400, 99).is_err());
    assert!(fresh_at(400, 100).is_ok());
    assert!(fresh_at(400, 399).is_ok());
    assert!(fresh_at(400, 400).is_err());
}
