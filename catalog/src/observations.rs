//! Local hints for review. No action draft is created or consumed here.
use super::*;
use std::io::Read;

pub(super) fn origin_key(home: &Path, initialize: bool) -> Res<[u8; 32]> {
    let path = home.join("origin.key");
    let mut key = [0; 32];
    for chunk in key.chunks_mut(16) {
        chunk.copy_from_slice(uuid::Uuid::new_v4().as_bytes())
    }
    if !path.try_exists().map_err(err)? {
        // Older read-only catalogs can still group within a single client session.
        if !initialize {
            return Ok(key);
        }
        // Never replace a missing receipt key during an upgrade or partial
        // restore. Grouping can use a session key and ZIP recovery still works.
        // Checkout moves require the original on-disk key.
        for entry in fs::read_dir(home).map_err(err)? {
            let name = entry.map_err(err)?.file_name();
            if name.to_string_lossy().starts_with("checkout-")
                || name.to_string_lossy().eq_ignore_ascii_case("Keepers")
            {
                return Ok(key);
            }
        }
        let mut staged = tempfile::NamedTempFile::new_in(home).map_err(err)?;
        staged.write_all(&key).map_err(err)?;
        staged.as_file().sync_all().map_err(err)?;
        match staged.persist_noclobber(&path) {
            Ok(_) => return Ok(key),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(err(e)),
        }
    }
    let meta = path.symlink_metadata().map_err(err)?;
    if !meta.is_file() || linked(&meta) || meta.len() != 32 {
        return Err("Invalid local grouping key".into());
    }
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut key))
        .map_err(err)?;
    Ok(key)
}

impl Catalog {
    pub fn observe(&self, id: &str, months: u32) -> Res<Observation> {
        self.observe_with(id, months, false)
    }
    /// Observation hints, reused from the last pass while the project is
    /// unchanged (see `analysis`). `force` measures again.
    pub fn observe_with(&self, id: &str, months: u32, force: bool) -> Res<Observation> {
        let c = self.detail(id)?.project.candidate;
        if !(1..=120).contains(&months) {
            return Err("Choose 1 to 120 months".into());
        }
        if self.folder(&c.id)? != c.path {
            return Err("Catalog path changed. Refresh first.".into());
        }
        // Activity older than the window cannot change with the calendar.
        let window = i64::from(months) * 31 * 24 * 60 * 60;
        let timeless = |o: &Observation| {
            let latest = o
                .activity
                .last_write
                .max(o.activity.last_commit)
                .max(o.activity.folder_modified);
            latest.is_some_and(|t| t < evidence::now().unwrap_or(0) - window - 24 * 60 * 60)
        };
        let mut o = self.analyzed(&c, &format!("observe:{months}"), force, timeless, || {
            self.live(&c)?;
            let (git, activity) = if self.individual(&c)? {
                (
                    GitSignals {
                        remote: "not_applicable".into(),
                        ..Default::default()
                    },
                    activity::assess_individual(&c, months, evidence::now()?)?,
                )
            } else {
                activity::observe(&c, months, evidence::now()?, &self.origin_key)?
            };
            self.live(&c)?;
            Ok(Observation {
                id: c.id.clone(),
                git,
                activity,
                protected: false,
            })
        })?;
        // Cheap and safety related: always current.
        o.protected = actions::check_keep(&c.path).is_err() || locations::inventory_only(&c.path);
        Ok(o)
    }
    pub fn archive_summary(&self, id: &str) -> Res<serde_json::Value> {
        let (c, members, state, optional) = self.snapshot(id)?;
        let dirs = members.iter().filter(|m| m.directory).count();
        let bytes = members
            .iter()
            .try_fold(0u64, |total, m| total.checked_add(m.bytes))
            .ok_or("Size overflow")?;
        Ok(
            serde_json::json!({"files":members.len()-dirs,"directories":dirs,"bytes":bytes,
          "optional":optional.len(),"git":state.is_some(),"protected":actions::check_keep(&c.path).is_err()}),
        )
    }
    pub fn verify_archive(&self, id: &str) -> Res<bool> {
        let _lock = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let receipt = self.receipt(id, &mut vec![])?;
        let base = receipt.destination.parent().ok_or("Missing archive")?;
        let mut file = source::open_file(base, &archive::zip_in(base, &receipt)?)?;
        Ok(archive::digest(&mut file, &|| Ok(()))? == receipt.sha256)
    }
}
