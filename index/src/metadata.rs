use model::*;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const CAP: u64 = 256 * 1024;

pub fn safe(item: &Candidate) -> bool {
    if locations::blocked(&item.path)
        || !item.path.is_absolute()
        || item
            .path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return false;
    }
    let mut ancestors = item.path.ancestors().collect::<Vec<_>>();
    ancestors.reverse();
    ancestors
        .into_iter()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !linked(&m)))
        && identity(&item.path).is_ok_and(|id| id == item.id)
}

pub struct Documents {
    readme: Option<PathBuf>,
    licenses: Vec<PathBuf>,
    incomplete: bool,
}

pub fn documents(path: &Path) -> Documents {
    let readme = path.join("README.md");
    let mut docs = Documents {
        readme: match fs::symlink_metadata(&readme) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            _ => Some(readme),
        },
        licenses: vec![],
        incomplete: false,
    };
    let Ok(entries) = fs::read_dir(path) else {
        docs.incomplete = true;
        return docs;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            docs.incomplete = true;
            continue;
        };
        let name = entry.file_name().to_string_lossy().to_ascii_uppercase();
        // Restrict payload reads to known text-document names. LICENSE.rs,
        // COPYING.pdf and similarly named source/assets are out of scope.
        let stem = [".TXT", ".MD", ".RST"]
            .iter()
            .find_map(|suffix| name.strip_suffix(suffix))
            .unwrap_or(&name);
        if matches!(stem, "LICENSE" | "LICENCE" | "COPYING")
            || ["LICENSE-", "LICENCE-", "COPYING-"].iter().any(|prefix| {
                stem.strip_prefix(prefix).is_some_and(|s| {
                    matches!(
                        s,
                        "MIT" | "APACHE" | "APACHE-2.0" | "BSD" | "ISC" | "GPL" | "MPL"
                    )
                })
            })
        {
            if docs.licenses.len() >= 8 {
                docs.incomplete = true;
                break;
            }
            docs.licenses.push(entry.path());
        }
    }
    docs.licenses.sort();
    docs
}

fn stamp(paths: &[PathBuf]) -> String {
    let mut parts = Vec::new();
    for path in paths {
        let Ok(m) = fs::symlink_metadata(path) else {
            return String::new();
        };
        if !m.is_file() || linked(&m) {
            return String::new();
        }
        let Some(time) = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        else {
            return String::new();
        };
        let Ok(id) = identity(path) else {
            return String::new();
        };
        parts.push((
            path.file_name().and_then(|n| n.to_str()),
            id,
            m.len(),
            time.as_nanos().to_string(),
        ));
    }
    serde_json::to_string(&parts).unwrap_or_default()
}

fn bounded(path: &Path, counters: &mut Counters) -> Option<(String, bool)> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || linked(&meta) {
        return None;
    }
    let mut opts = File::options();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = opts.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || linked(&meta) {
        return None;
    }
    let mut data = Vec::new();
    file.take(CAP).read_to_end(&mut data).ok()?;
    counters.bytes += data.len() as u64;
    let body = String::from_utf8_lossy(&data)
        .trim_start_matches('\u{feff}')
        .replace('\0', "�");
    Some((body, meta.len() > CAP))
}

/// Recognize a common license from its standard wording. Words only:
/// case, punctuation, line breaks and the copyright line do not matter.
pub fn recognize(body: &str) -> Option<&'static str> {
    let words = body
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|w| w.trim_matches('.'))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let has = |phrase: &str| words.contains(phrase);
    if has("apache license") && (has("version 2.0 january 2004") || has("licensed under the apache license version 2.0")) {
        Some("Apache-2.0")
    } else if has("permission is hereby granted free of charge to any person obtaining a copy")
        && has("the above copyright notice and this permission notice shall be included")
    {
        Some("MIT")
    } else if has("permission to use copy modify and or distribute this software for any purpose with or without fee is hereby granted")
        || has("permission to use copy modify and distribute this software for any purpose with or without fee is hereby granted")
    {
        Some("ISC")
    } else if has("redistribution and use in source and binary forms with or without modification are permitted") {
        Some(if has("neither the name of") || has("the name of the copyright holder nor") {
            "BSD-3-Clause"
        } else {
            "BSD-2-Clause"
        })
    } else if has("mozilla public license version 2.0") {
        Some("MPL-2.0")
    } else if has("gnu general public license") && has("version 3 29 june 2007") && !has("gnu lesser general public license") && !has("gnu affero") {
        Some("GPL-3.0")
    } else if has("gnu general public license") && has("version 2 june 1991") {
        Some("GPL-2.0")
    } else if has("this is free and unencumbered software released into the public domain") {
        Some("Unlicense")
    } else {
        None
    }
}

impl Documents {
    pub fn stamps(&self) -> (String, String) {
        (
            stamp(self.readme.as_slice()),
            if self.incomplete {
                String::new()
            } else {
                // The recognizer version: newer rules read licenses again.
                format!("t2:{}", stamp(&self.licenses))
            },
        )
    }
    pub fn readme(&self, counters: &mut Counters) -> Res<(String, bool)> {
        let Some(path) = &self.readme else {
            return Ok(Default::default());
        };
        if fs::symlink_metadata(path).is_ok_and(|m| linked(&m) || !m.is_file()) {
            return Ok(Default::default());
        }
        let data = bounded(path, counters).ok_or("README unavailable during refresh")?;
        counters.readmes += 1;
        Ok(data)
    }
    pub fn license(&self, counters: &mut Counters) -> (String, String) {
        if self.incomplete {
            return (
                "unknown".into(),
                "Incomplete root listing or too many license documents".into(),
            );
        }
        if self.licenses.is_empty() {
            return ("absent".into(), "No root license file".into());
        }
        let mut labels = std::collections::BTreeSet::new();
        let mut evidence = Vec::new();
        for path in &self.licenses {
            let name = path.file_name().unwrap().to_string_lossy();
            let Some((body, truncated)) = bounded(path, counters) else {
                return ("unknown".into(), format!("{name} unreadable or linked"));
            };
            if truncated || body.contains('�') {
                return (
                    "unknown".into(),
                    format!("{name} exceeds limit or invalid text"),
                );
            }
            let mut found = false;
            for id in body
                .lines()
                .filter_map(|line| line.trim().strip_prefix("SPDX-License-Identifier:"))
                .map(str::trim)
            {
                let label = match id {
                    "MIT" | "Apache-2.0" | "BSD-2-Clause" | "BSD-3-Clause" | "ISC"
                    | "GPL-2.0-only" | "GPL-3.0-only" | "MPL-2.0" => id,
                    v if v.starts_with("LicenseRef-") => "custom",
                    _ => "unrecognized",
                };
                labels.insert(label.to_owned());
                found = true;
            }
            let text = if found { None } else { recognize(&body) };
            if let Some(id) = text {
                labels.insert(id.to_owned());
            } else if !found {
                labels.insert("unrecognized".to_string());
            }
            evidence.push(match (found, text) {
                (true, _) => format!("{name} (SPDX declaration)"),
                (false, Some(id)) => format!("{name} ({id} text)"),
                _ => name.to_string(),
            });
        }
        // LICENSE-MIT beside LICENSE-APACHE offers a choice of licenses.
        let dual = labels.len() > 1
            && self.licenses.len() == labels.len()
            && !labels.iter().any(|l| l == "unrecognized" || l == "custom")
            && self.licenses.iter().all(|p| {
                let n = p
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_ascii_uppercase();
                ["LICENSE-", "LICENCE-", "COPYING-"]
                    .iter()
                    .any(|prefix| n.starts_with(prefix))
            });
        let label = if dual {
            labels.into_iter().collect::<Vec<_>>().join(" OR ")
        } else if labels.len() > 1 {
            "conflicting".into()
        } else {
            labels.pop_first().unwrap()
        };
        (label, evidence.join(", "))
    }
}
