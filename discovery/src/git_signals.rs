//! Local hints only. No Git errors, ref names, endpoints or commit IDs leave
//! this module. All Git requests are fixed and never contact a remote.
use super::*;
use sha2::{Digest, Sha256};

pub(super) fn fingerprint(key: &[u8; 32], value: &str) -> String {
    // HMAC-SHA256 with a fixed 32-byte installation key (shorter than one block).
    let mut inner = [0x36; 64];
    let mut outer = [0x5c; 64];
    for (i, b) in key.iter().enumerate() {
        inner[i] ^= b;
        outer[i] ^= b;
    }
    let hash = Sha256::new()
        .chain_update(inner)
        .chain_update(value.as_bytes())
        .finalize();
    format!(
        "{:x}",
        Sha256::new()
            .chain_update(outer)
            .chain_update(hash)
            .finalize()
    )
}

fn endpoint(raw: &str, key: &[u8; 32]) -> Option<(&'static str, Option<String>)> {
    if raw.is_empty() || raw.len() > 8192 || raw.chars().any(char::is_control) {
        return None;
    }
    if raw.starts_with("//") || raw.starts_with(r"\\") {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("file:///")
        || lower.starts_with("file://localhost/")
        || raw.starts_with('/')
        || raw.as_bytes().first()?.is_ascii_alphabetic()
            && matches!(raw.as_bytes().get(1..3), Some(b":/" | b":\\"))
    {
        return Some(("local", None));
    }
    let url = raw.split(['?', '#']).next()?;
    let (authority, path, default_port) = if let Some((scheme, rest)) = url.split_once("://") {
        let default = match scheme.to_ascii_lowercase().as_str() {
            "https" => 443,
            "ssh" => 22,
            _ => return None,
        };
        let (host, path) = rest.split_once('/')?;
        (host, path, default)
    } else if let Some((host, path)) = url.split_once(':') {
        if host.contains(['/', '\\']) {
            return None;
        }
        (host, path.strip_prefix('/').unwrap_or(path), 22)
    } else if !url.is_empty() && !url.contains(['@', '?', '#']) && !url.starts_with('-') {
        return Some(("local", None));
    } else {
        return None;
    };
    let hostport = if let Some((user, host)) = authority.rsplit_once('@') {
        if user.is_empty() || user.contains('@') {
            return None;
        }
        host
    } else {
        authority
    };
    let (host, port) = if let Some((name, p)) = hostport.split_once(':') {
        if p.is_empty() || !p.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let n = p.parse::<u16>().ok()?;
        if n == 0 {
            return None;
        }
        (name, if n == default_port { 0 } else { n })
    } else {
        (hostport, 0)
    };
    // Only fully qualified ASCII names. An SSH alias could mean a different
    // machine per user. Never expand local aliases or resolve host names.
    if !host.contains('.')
        || host.len() > 253
        || host.split('.').any(|part| {
            part.is_empty()
                || part.len() > 63
                || part.starts_with('-')
                || part.ends_with('-')
                || !part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return None;
    }
    let path = path.strip_suffix('/').unwrap_or(path);
    let path = path.strip_suffix(".git").unwrap_or(path);
    if path.split('/').any(|s| {
        matches!(s, "" | "." | "..") || !s.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
    }) {
        return None;
    }
    let canonical = format!("{}:{port}/{path}", host.to_ascii_lowercase());
    Some(("origin", Some(fingerprint(key, &canonical))))
}

#[derive(Default)]
struct Config<'a> {
    remote: bool,
    origin: bool,
    urls: Vec<&'a str>,
    ambiguous: bool,
    incomplete: bool,
}

impl<'a> Config<'a> {
    fn parse(text: &'a str) -> Option<Self> {
        let mut info = Self::default();
        for record in text.split_terminator('\0') {
            let (name, value) = record.split_once('\n')?;
            if name.starts_with("extensions.partialclone")
                || name.ends_with(".promisor")
                || name.ends_with(".partialclonefilter")
            {
                info.incomplete = true;
            }
            if let Some(remote) = name.strip_prefix("remote.") {
                let (name, field) = remote.rsplit_once('.')?;
                if name.is_empty() {
                    return None;
                }
                info.remote = true;
                if name == "origin" {
                    info.origin = true;
                    match field {
                        "url" => info.urls.push(value),
                        "pushurl" | "vcs" => info.ambiguous = true,
                        _ => (),
                    }
                }
            }
            if name.starts_with("url.")
                && (name.ends_with(".insteadof") || name.ends_with(".pushinsteadof"))
            {
                info.ambiguous = true;
            }
            if name == "core.sshcommand" || name == "core.gitproxy" {
                info.ambiguous = true;
            }
        }
        Some(info)
    }
    fn group(&self, key: &[u8; 32]) -> Option<(&'static str, Option<String>)> {
        if !self.remote {
            return Some(("no_remote", None));
        }
        if !self.origin {
            return Some(("no_origin", None));
        }
        if self.ambiguous || self.urls.len() != 1 {
            return None;
        }
        endpoint(self.urls[0], key)
    }
}

fn refs(text: &str) -> Option<(u64, Option<&str>, bool)> {
    let mut refs = HashSet::new();
    let mut upstreams = Vec::new();
    let mut stash = None;
    for line in text.lines() {
        let mut fields = line.split('\0');
        let name = fields.next()?;
        let upstream = fields.next()?;
        let id = fields.next()?;
        if fields.next().is_some() || !refs.insert(name) || refs.len() > 100_000 {
            return None;
        }
        if name.starts_with("refs/heads/") {
            upstreams.push(upstream)
        }
        if name == "refs/stash" {
            stash = Some(id)
        }
    }
    Some((
        upstreams
            .iter()
            .filter(|&&u| u.is_empty() || !refs.contains(u))
            .count() as u64,
        stash,
        refs.iter().any(|name| name.starts_with("refs/remotes/")),
    ))
}

pub fn signals(dir: &Path, key: &[u8; 32]) -> GitSignals {
    signals_with_history(dir, key, None).0
}

// Only reuse a complete bounded HEAD + local branches count from the current
// observation. Any remote refs still require a separate reachability walk.
pub fn signals_with_history(
    dir: &Path,
    key: &[u8; 32],
    local_history: Option<u64>,
) -> (GitSignals, Option<bool>, Option<bool>) {
    let mut result = GitSignals {
        remote: "unknown".into(),
        ..Default::default()
    };
    let root = Root::default();
    let cancel = AtomicBool::new(false);
    let mut scan = Scan {
        root: &root,
        excluded: &[],
        cancel: &cancel,
        progress: &|_| {},
        git: git_executable(),
        jobs: None,
        visited: None,
        batch: Batch::default(),
    };
    let mut request = |args: &[&str]| -> Option<String> {
        let out = scan.invoke(dir, args, None).ok()?;
        if !out.stderr.is_empty() || !out.status.success() {
            return None;
        }
        String::from_utf8(out.stdout).ok()
    };
    let base = [
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
        "--is-shallow-repository",
    ];
    let context = request(&[
        base[0],
        base[1],
        base[2],
        base[3],
        "--symbolic-full-name",
        "HEAD",
    ])
    // An unborn HEAD does not resolve. Retain independently known signals.
    .or_else(|| request(&base));
    let Some(context) = context else {
        return (result, None, None);
    };
    let mut lines = context.lines();
    let (Some(common), Some(depth)) = (lines.next(), lines.next()) else {
        return (result, None, None);
    };
    let shallow = depth.parse::<bool>().ok();
    let detached = match lines.next() {
        Some("HEAD") => Some(true),
        Some(name) if name.starts_with("refs/heads/") => Some(false),
        _ => None,
    };
    if lines.next().is_some() {
        return (result, None, None);
    }
    let common = Path::new(common);
    let config = common.join("config");
    if !common.is_absolute()
        || local_directory(common).is_err()
        || !metadata(&config).is_ok_and(|m| m.is_some_and(|m| m.is_file() && !linked(&m)))
        || fs::File::open(&config).is_err()
    {
        return (result, shallow, detached);
    }
    // core.repositoryformatversion is present in ordinary repositories. A
    // missing or unreadable config cannot masquerade as zero configured remotes.
    let conf = request(&[
        "config",
        "--null",
        "--get-regexp",
        r"^(remote\.|url\.|extensions\.|core\.(repositoryformatversion|sshcommand|gitproxy)$)",
    ]);
    let info = conf.as_deref().and_then(Config::parse);
    if let Some((state, group)) = info.as_ref().and_then(|i| i.group(key)) {
        result.remote = state.into();
        result.origin = group;
    }
    let mut local_only = false;
    if let Some(list) = request(&[
        "for-each-ref",
        "--format=%(refname)%00%(upstream)%00%(objectname)",
    ]) {
        if let Some((missing, stash, has_remotes)) = refs(&list) {
            local_only = !has_remotes;
            result.missing_upstream = Some(missing);
            result.stashes = match stash {
                None => Some(0),
                Some(expected) => request(&[
                    "log",
                    "-g",
                    "--format=%H",
                    "--no-show-signature",
                    "--no-notes",
                    "--max-count=100001",
                    "refs/stash",
                    "--",
                ])
                .filter(|s| s.lines().next() == Some(expected) && s.lines().count() <= 100_000)
                .map(|s| s.lines().count() as u64),
            };
        }
    }
    if shallow == Some(false)
        && info.is_some_and(|i| !i.incomplete)
        && matches!(metadata(&common.join("info/grafts")), Ok(None))
    {
        result.local_commits = local_history
            .filter(|count| local_only && *count <= 100_000)
            .or_else(|| {
                request(&[
                    "rev-list",
                    "--count",
                    "--max-count=100001",
                    "HEAD",
                    "--branches",
                    "--not",
                    "--remotes",
                    "--",
                ])
                .and_then(|s| s.trim().parse::<u64>().ok())
                .filter(|n| *n <= 100_000)
            });
    }
    (result, shallow, detached)
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: [u8; 32] = [5; 32];

    fn git(dir: &Path, args: &[&str]) {
        let mut command = Command::new("git");
        for (k, _) in env::vars_os() {
            if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                command.env_remove(k);
            }
        }
        let out = command
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", dir.join(".fixture-empty"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "fixture Git failed");
    }
    fn fixture() -> tempfile::TempDir {
        let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
        git(t.path(), &["init", "-q", "-b", "main"]);
        fs::write(t.path().join("seed"), "seed").unwrap();
        git(t.path(), &["add", "seed"]);
        git(t.path(), &["commit", "-qm", "first"]);
        t
    }
    #[test]
    fn endpoint_privacy_and_grouping() {
        let base = endpoint("https://example.invalid/Team/Repo", &KEY).unwrap();
        assert_eq!(base.0, "origin");
        for url in [
            "https://sample@EXAMPLE.invalid:443/Team/Repo.git?sample=demo#fragment",
            "ssh://git@example.invalid:22/Team/Repo/",
            "git@example.invalid:Team/Repo.git",
        ] {
            assert_eq!(endpoint(url, &KEY).unwrap(), base);
        }
        for url in [
            "ssh://example.invalid:2222/Team/Repo",
            "https://example.invalid/team/Repo",
            "https://other.invalid/Team/Repo",
        ] {
            assert_ne!(endpoint(url, &KEY).unwrap(), base);
        }
        assert_ne!(
            endpoint("https://example.invalid/Team/Repo", &[8; 32]).unwrap(),
            base
        );
        for bad in [
            "alias:org/repo",
            "ssh://alias/Repo",
            "https://example.invalid/../repo",
            "https://example.invalid:0/team/repo",
            "https://example.invalid/a%2Fb",
            "http://example.invalid/team/repo",
            "upstream::helper",
        ] {
            assert!(endpoint(bad, &KEY).is_none());
        }
        for local in ["file:///example/work", "C:/example/work", "../work"] {
            assert_eq!(endpoint(local, &KEY).unwrap(), ("local", None));
        }
    }

    #[test]
    fn unknown_is_distinct_from_missing_or_local() {
        let t = fixture();
        let d = t.path();
        let summary = signals(d, &KEY);
        assert_eq!(summary.remote, "no_remote", "{summary:?}");
        assert_eq!(summary.stashes, Some(0));
        assert_eq!(summary.local_commits, Some(1));
        assert_eq!(summary.missing_upstream, Some(1));
        git(d, &["config", "remote.backup.url", "../other"]);
        assert_eq!(signals(d, &KEY).remote, "no_origin");
        git(d, &["config", "remote.origin.url", "./local"]);
        assert_eq!(signals(d, &KEY).remote, "local");
        git(
            d,
            &[
                "config",
                "remote.origin.url",
                "https://sample@example.invalid/Team/Repo?sample=demo",
            ],
        );
        let s = signals(d, &KEY);
        assert_eq!(s.remote, "origin");
        assert_eq!(
            s.origin,
            endpoint("git@example.invalid:Team/Repo", &KEY).unwrap().1
        );
        let serialized = serde_json::to_string(&s).unwrap();
        for hidden in ["sample", "example.invalid", "Team", "Repo", "demo"] {
            assert!(!serialized.contains(hidden));
        }
        git(d, &["config", "url.ssh://alias/.insteadOf", "https://"]);
        assert_eq!(signals(d, &KEY).remote, "unknown");
        fs::write(d.join(".git/config"), "[invalid").unwrap();
        assert_eq!(signals(d, &KEY).remote, "unknown");
    }

    #[test]
    fn detached_branch_stash_and_tracking_evidence_remain_local() {
        let t = fixture();
        let d = t.path();
        // Synthetic local refs, never a transport operation.
        git(d, &["config", "remote.origin.url", "../other"]);
        git(
            d,
            &[
                "config",
                "remote.origin.fetch",
                "+refs/heads/*:refs/remotes/origin/*",
            ],
        );
        git(d, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(d, &["branch", "--set-upstream-to=origin/main", "main"]);
        let synced = signals(d, &KEY);
        assert_eq!(synced.local_commits, Some(0));
        assert_eq!(synced.missing_upstream, Some(0));
        for label in ["first change", "another change"] {
            fs::write(d.join("seed"), label).unwrap();
            git(d, &["stash", "push", "-q"]);
        }
        git(d, &["checkout", "-qb", "extra"]);
        git(d, &["commit", "--allow-empty", "-qm", "branch"]);
        git(d, &["checkout", "-q", "--detach", "main"]);
        git(d, &["commit", "--allow-empty", "-qm", "detached"]);
        let index = fs::read(d.join(".git/index")).unwrap();
        let s = signals(d, &KEY);
        assert_eq!(s.stashes, Some(2));
        assert_eq!(s.missing_upstream, Some(1));
        assert_eq!(s.local_commits, Some(2));
        assert_eq!(fs::read(d.join(".git/index")).unwrap(), index);
        fs::write(
            d.join(".git/shallow"),
            fs::read(d.join(".git/HEAD")).unwrap(),
        )
        .unwrap();
        assert_eq!(signals(d, &KEY).local_commits, None);
    }
}
