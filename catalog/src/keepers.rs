//! Private preferences can veto a move. They never authorize one.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Choices = BTreeMap<String, String>;
const STORE: &str = "Keepers";
const DATA: &str = "keepers.json";
const INVALID: &str = "Keeper preferences are unavailable. Leave checkouts in place.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    choices: Choices,
    tag: String,
}

impl Catalog {
    fn keeper_tag(&self, choices: &Choices) -> Res<String> {
        let data = serde_json::to_string(choices).map_err(err)?;
        Ok(discovery::receipt_tag(
            &self.origin_key,
            &format!("keepers-v1\0{data}"),
        ))
    }

    // Only an absent store means first use. A missing record in an existing
    // directory, broken link or bad signature must never disable a veto.
    fn keeper_record(&self) -> Res<Option<Record>> {
        let path = self.home.join(STORE);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Ok(m) if m.is_dir() && !linked(&m) => (),
            _ => return Err(INVALID.into()),
        }
        let _pin = quarantine::lock_directory(&path)?;
        let record: Record = archive::load(&path, DATA).map_err(|_| INVALID)?;
        if self.keeper_tag(&record.choices)? != record.tag {
            return Err(INVALID.into());
        }
        Ok(Some(record))
    }

    pub fn keepers(&self) -> Res<BTreeMap<String, String>> {
        let _home = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let _key = self.pin_receipt_key()?;
        Ok(self.keeper_record()?.map(|r| r.choices).unwrap_or_default())
    }

    fn update_choices(&self, change: impl FnOnce(&mut Choices) -> Res<()>) -> Res<()> {
        let _home = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let _key = self.pin_receipt_key()?;
        let _writer = self.removal_writer()?;
        let (expected, mut choices) = match self.keeper_record()? {
            Some(r) => (Some(r.tag), r.choices),
            None => (None, Choices::new()),
        };
        change(&mut choices)?;
        let record = Record {
            tag: self.keeper_tag(&choices)?,
            choices,
        };
        let path = self.home.join(STORE);
        self.storage_check()?;
        if expected.is_none() {
            // Publish the directory and its first complete record together.
            let stage = tempfile::tempdir_in(&self.home).map_err(err)?;
            archive::save(&stage.path().join(DATA), &record)?;
            fs::rename(stage.path(), path).map_err(err)?;
            let _ = stage.keep();
        } else {
            let _pin = quarantine::lock_directory(&path)?;
            let mut stage = tempfile::NamedTempFile::new_in(&path).map_err(err)?;
            serde_json::to_writer(&mut stage, &record).map_err(err)?;
            stage.as_file().sync_all().map_err(err)?;
            if self.keeper_record()?.map(|r| r.tag) != expected {
                return Err(INVALID.into());
            }
            stage.persist(path.join(DATA)).map_err(err)?;
        }
        Ok(())
    }

    pub fn set_keeper(&self, id: &str, peer: &str, expected: Option<String>) -> Res<()> {
        self.update_choices(|choices| {
            let a = self.detail(id)?.project.candidate;
            let b = self.detail(peer)?.project.candidate;
            if a.id == b.id
                || a.path.starts_with(&b.path)
                || b.path.starts_with(&a.path)
                || a.group.is_none()
                || b.group.is_none()
                || a.group == b.group
                || [&a, &b]
                    .iter()
                    .any(|c| c.kind != DiscoveryKind::Git || c.parent.is_some())
            {
                return Err("Choose two independent Git checkouts".into());
            }
            self.live(&a)?;
            self.live(&b)?;
            let origin = |c: &Candidate| {
                let git = discovery::signals(&c.path, &self.origin_key);
                git.origin
                    .filter(|_| git.remote == "origin")
                    .ok_or("Choose checkouts with a supported origin")
            };
            let group = origin(&a)?;
            if origin(&b)? != group {
                return Err("These checkouts no longer share an origin".into());
            }
            self.live(&a)?;
            self.live(&b)?;
            if choices.get(&group) != expected.as_ref() {
                return Err("Keeper changed. Refresh and review again.".into());
            }
            if choices
                .iter()
                .any(|(key, value)| key != &group && value == id)
            {
                return Err("Clear the keeper for the previous origin first.".into());
            }
            choices.insert(group, id.to_owned());
            Ok(())
        })
    }

    pub fn clear_keeper(&self, id: &str) -> Res<()> {
        self.update_choices(|choices| {
            let before = choices.len();
            choices.retain(|_, keeper| keeper != id);
            if choices.len() == before {
                return Err("Keeper changed. Refresh and review again.".into());
            }
            Ok(())
        })
    }

    // Called under the removal writer, home and key guards at review and apply.
    pub(super) fn check_keeper(
        &self,
        source: &Candidate,
        survivor: &Candidate,
    ) -> Res<Option<String>> {
        let choices = self.keeper_record()?.map(|r| r.choices).unwrap_or_default();
        if choices.values().any(|id| id == &source.id) {
            return Err(
                "This checkout is a designated keeper. Change the keeper before retirement.".into(),
            );
        }
        if choices.is_empty() {
            return Ok(None);
        }
        let signals = discovery::signals(&source.path, &self.origin_key);
        let chosen = match (signals.remote.as_str(), signals.origin) {
            ("origin", Some(group)) => choices.get(&group).cloned(),
            ("local", None) => None,
            _ => return Err("Cannot verify keeper for this origin".into()),
        };
        if chosen.as_ref().is_some_and(|id| id != &survivor.id) {
            return Err("Choose the designated keeper or change that preference first.".into());
        }
        Ok(chosen)
    }
}
