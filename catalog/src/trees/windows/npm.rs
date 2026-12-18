//! Verify installed v3 metadata or a corroborated project v2 lock.
//! References select exact inventory keys only. Never follow URLs or execute a shim.
use super::*;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatMarker {
    #[serde(rename = "type")]
    format: String,
}

fn package(name: &str) -> bool {
    let valid = |n: &str| component(n) && !matches!(n, "node_modules" | "package.json");
    match name.split('/').collect::<Vec<_>>().as_slice() {
        [n] => valid(n),
        [scope, n] => scope.strip_prefix('@').is_some_and(valid) && valid(n),
        _ => false,
    }
}

fn relative(value: &str) -> Res<&str> {
    let path = value.strip_prefix("./").unwrap_or(value);
    if path.len() > 4096
        || !path
            .split('/')
            .all(|p| component(p) && !p.eq_ignore_ascii_case("node_modules"))
    {
        return Err(UNKNOWN.into());
    }
    Ok(path)
}

fn module(path: &str) -> bool {
    [".js", ".mjs", ".cjs", ".jsx", ".ts", ".cts", ".mts", ".tsx"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

fn npm_release(value: &str) -> bool {
    let label = |s: &str| {
        s.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    };
    let (version, build) = value
        .split_once('+')
        .map_or((value, None), |(v, b)| (v, Some(b)));
    let (core, pre) = version
        .split_once('-')
        .map_or((version, None), |(v, p)| (v, Some(p)));
    value.len() <= 256
        && release(core)
        && core.split('.').all(|s| s == "0" || !s.starts_with('0'))
        && build.is_none_or(label)
        && pre.is_none_or(|s| {
            label(s)
                && s.split('.').all(|part| {
                    part == "0"
                        || !part.starts_with('0')
                        || !part.bytes().all(|b| b.is_ascii_digit())
                })
        })
}

// Pattern-based exports and typesVersions are common in dual builds.
// Never expand a wildcard over the local disk. Its installed targets must
// also be named individually by another field or they remain unclaimed.
fn reference(target: &str, refs: &mut BTreeSet<String>) -> Res<()> {
    if target.contains('*') {
        relative(&target.replace('*', "x"))?;
    } else {
        refs.insert(relative(target)?.to_owned());
    }
    Ok(())
}

fn conditions(value: &Value, refs: &mut BTreeSet<String>, depth: usize) -> Res<()> {
    if depth > 12 || refs.len() > MAX_MEMBERS {
        return Err(UNKNOWN.into());
    }
    match value {
        Value::Null => (),
        Value::String(s) if s.starts_with("./") => reference(s, refs)?,
        Value::Object(o) => {
            for v in o.values() {
                conditions(v, refs, depth + 1)?;
            }
        }
        Value::Array(a) => {
            for v in a {
                conditions(v, refs, depth + 1)?;
            }
        }
        _ => return Err(UNKNOWN.into()),
    }
    Ok(())
}

fn manifest_targets(pkg: &Value) -> Res<BTreeSet<String>> {
    let mut refs = BTreeSet::new();
    for key in ["module", "types", "typings", "unpkg", "jsdelivr"] {
        if let Some(value) = pkg.get(key) {
            refs.insert(relative(value.as_str().ok_or(UNKNOWN)?)?.to_owned());
        }
    }
    for key in ["exports", "imports"] {
        if let Some(value) = pkg.get(key) {
            conditions(value, &mut refs, 0)?;
        }
    }
    match pkg.get("browser") {
        None | Some(Value::Bool(false)) => (),
        Some(Value::String(target)) => {
            refs.insert(relative(target)?.to_owned());
        }
        Some(Value::Object(remaps)) => {
            for value in remaps.values() {
                if value != false {
                    let target = value
                        .as_str()
                        .filter(|s| s.starts_with("./"))
                        .ok_or(UNKNOWN)?;
                    refs.insert(relative(target)?.to_owned());
                }
            }
        }
        _ => return Err(UNKNOWN.into()),
    }
    if let Some(versions) = pkg.get("typesVersions") {
        for routes in versions.as_object().ok_or(UNKNOWN)?.values() {
            for list in routes.as_object().ok_or(UNKNOWN)?.values() {
                for candidate in list.as_array().ok_or(UNKNOWN)? {
                    let target = candidate.as_str().ok_or(UNKNOWN)?;
                    if !target.contains('*')
                        && ![".d.ts", ".d.mts", ".d.cts"]
                            .iter()
                            .any(|suffix| target.ends_with(suffix))
                    {
                        return Err(UNKNOWN.into());
                    }
                    reference(target, &mut refs)?;
                }
            }
        }
    }
    refs.remove("package.json");
    Ok(refs)
}

type Packages = serde_json::Map<String, Value>;
const V2: &str = "The npm v2 lock and installed packages cannot be reconciled";

// Require both independent representations in a project lock. This compares
// recorded integrity metadata only; it cannot verify a remote tarball.
fn legacy_entries(nodes: &Value, prefix: &str, packages: &Packages) -> Res<usize> {
    let mut count = 0;
    for (name, legacy) in nodes.as_object().ok_or(V2)? {
        if !package(name) || name.len() > 214 || prefix.len() > 4096 {
            return Err(V2.into());
        }
        let key = format!("{prefix}node_modules/{name}");
        let record = packages.get(&key).ok_or(V2)?;
        let digest = record["integrity"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha512-"))
            .and_then(|s| s.strip_suffix("=="))
            .ok_or(V2)?;
        if digest.len() != 86
            || !digest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
            || ["version", "resolved", "integrity"]
                .iter()
                .any(|k| legacy.get(k) != record.get(k))
            || legacy.get("requires") != record.get("dependencies")
            || ["link", "bundled", "inBundle"]
                .iter()
                .any(|k| legacy.get(k).is_some() || record.get(k).is_some())
        {
            return Err(V2.into());
        }
        count += 1;
        if let Some(children) = legacy.get("dependencies") {
            count += legacy_entries(children, &format!("{key}/"), packages)?;
        }
    }
    Ok(count)
}

// A small subset of npm ranges. No implicit tag, URL, workspace or alias
// resolution. Prereleases require the exact installed spelling.
fn satisfies(spec: &str, installed: &str) -> bool {
    if spec == installed {
        return npm_release(installed);
    }
    let Some(base) = spec.strip_prefix(['^', '~']) else {
        return false;
    };
    let triplet = |s: &str| -> Option<[u32; 3]> {
        if !npm_release(s) {
            return None;
        }
        let mut parts = s.split('.');
        Some([
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        ])
    };
    let (Some(low), Some(actual)) = (triplet(base), triplet(installed)) else {
        return false;
    };
    actual >= low
        && low[0] == actual[0]
        && (low[1] == actual[1] || (spec.starts_with('^') && low[0] > 0))
        && !(spec.starts_with('^') && low[0] == 0 && low[1] == 0 && low != actual)
}

// Walk only declared dependencies, resolving the nearest locked ancestor
// for hoisted packages. Unreachable, missing and optional-only graphs stay put.
fn reachable(packages: &Packages) -> Res<()> {
    let mut seen = BTreeSet::from([""]);
    let mut stack = vec![""];
    while let Some(path) = stack.pop() {
        let record = packages.get(path).ok_or(V2)?;
        for key in ["dependencies", "devDependencies"] {
            if key == "devDependencies" && !path.is_empty() {
                continue;
            }
            let Some(deps) = record.get(key) else {
                continue;
            };
            for (name, spec) in deps.as_object().ok_or(V2)? {
                let spec = spec.as_str().ok_or(V2)?;
                if name.len() > 214 || !package(name) {
                    return Err(V2.into());
                }
                let mut base = path;
                let (id, found) = loop {
                    let target = if base.is_empty() {
                        format!("node_modules/{name}")
                    } else {
                        format!("{base}/node_modules/{name}")
                    };
                    if let Some(entry) = packages.get_key_value(&target) {
                        break entry;
                    }
                    if base.is_empty() {
                        return Err(V2.into());
                    }
                    base = base
                        .rsplit_once("/node_modules/")
                        .map_or("", |(parent, _)| parent);
                };
                if !satisfies(spec, found["version"].as_str().ok_or(V2)?) {
                    return Err(V2.into());
                }
                if seen.insert(id.as_str()) {
                    stack.push(id.as_str());
                }
            }
        }
    }
    if seen.len() != packages.len() {
        return Err(V2.into());
    }
    Ok(())
}

fn project_lock(root: &Path) -> Res<(Value, [u8; 32], [File; 2])> {
    let mut digest = Sha256::new();
    let mut read = |name| -> Res<(Value, File)> {
        let f = source::open_file(root, name).map_err(|_| V2)?;
        let mut bytes = Vec::new();
        const LIMIT: u64 = 4 * 1024 * 1024;
        (&f).take(LIMIT + 1).read_to_end(&mut bytes).map_err(err)?;
        if bytes.len() as u64 > LIMIT {
            return Err(V2.into());
        }
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(&bytes);
        Ok((serde_json::from_slice(&bytes).map_err(|_| V2)?, f))
    };
    let (manifest, owner) = read("package.json")?;
    let (lock, pin) = read("package-lock.json")?;
    let packages = lock["packages"].as_object().ok_or(V2)?;
    let project = packages.get("").ok_or(V2)?;
    if lock["lockfileVersion"] != 2
        || lock["requires"] != true
        || !(2..=MAX_MEMBERS).contains(&packages.len())
        || !lock["name"].as_str().is_some_and(package)
        || lock["name"] != manifest["name"]
        || lock["version"] != manifest["version"]
        || ["name", "version", "dependencies", "devDependencies"]
            .iter()
            .any(|k| project.get(k) != manifest.get(k))
        || [
            "workspaces",
            "overrides",
            "optionalDependencies",
            "peerDependencies",
        ]
        .iter()
        .any(|k| manifest.get(k).is_some() || project.get(k).is_some())
        || legacy_entries(&lock["dependencies"], "", packages)? + 1 != packages.len()
    {
        return Err(V2.into());
    }
    reachable(packages)?;
    Ok((lock, digest.finalize().into(), [owner, pin]))
}

fn bins(name: &str, field: Option<&Value>) -> Res<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    let mut add = |cmd: &str, path: &str| -> Res<()> {
        if !component(cmd) || cmd.contains('.') {
            return Err(UNKNOWN.into());
        }
        let path = relative(path)?;
        if !matches!(path.rsplit('.').next(), Some("js" | "cjs" | "mjs")) {
            return Err(UNKNOWN.into());
        }
        result.insert(cmd.to_owned(), path.to_owned());
        Ok(())
    };
    match field {
        None => (),
        Some(Value::String(s)) => add(name.rsplit('/').next().ok_or(UNKNOWN)?, s)?,
        Some(Value::Object(map)) => {
            for (cmd, v) in map {
                add(cmd, v.as_str().ok_or(UNKNOWN)?)?;
            }
        }
        _ => return Err(UNKNOWN.into()),
    }
    Ok(result)
}

impl Layout {
    pub(super) fn npm(&mut self, root: &Path) -> Res<()> {
        // Never fall back from a malformed installed lock to a project lock.
        let (lock, _pins) = if self.pending.contains(".package-lock.json") {
            let lock: Value =
                serde_json::from_str(&self.text(".package-lock.json")?).map_err(err)?;
            if lock["lockfileVersion"] != 3 {
                return Err(UNKNOWN.into());
            }
            (lock, None)
        } else {
            let (lock, digest, pins) = project_lock(root)?;
            self.tree.npm_lock = Some(digest);
            (lock, Some(pins))
        };
        let v2 = self.tree.npm_lock.is_some();
        let packages = lock["packages"].as_object().ok_or(UNKNOWN)?;
        if packages.is_empty()
            || packages.len() > MAX_MEMBERS
            || lock.get("requires").is_some_and(|v| v != true)
            || lock.as_object().ok_or(UNKNOWN)?.keys().any(|key| {
                !(matches!(
                    key.as_str(),
                    "packages" | "lockfileVersion" | "name" | "version" | "requires"
                ) || v2 && key == "dependencies")
            })
        {
            return Err(UNKNOWN.into());
        }
        for (key, entry) in packages {
            if v2 && key.is_empty() {
                continue;
            }
            let path = key.strip_prefix("node_modules/").ok_or(UNKNOWN)?;
            let (base, name) = if let Some((parent, name)) = path.rsplit_once("/node_modules/") {
                if !packages.contains_key(&format!("node_modules/{parent}")) {
                    return Err(UNKNOWN.into());
                }
                (format!("{parent}/node_modules/"), name)
            } else {
                (String::new(), path)
            };
            let version = entry["version"].as_str().ok_or(UNKNOWN)?;
            if !package(name)
                || !npm_release(version)
                || entry.get("link").is_some()
                || entry.get("name").is_some_and(|v| v != name)
                || entry
                    .get("resolved")
                    .is_some_and(|v| !v.as_str().is_some_and(|s| s.starts_with("https://")))
            {
                return Err(UNKNOWN.into());
            }
            let pkg: Value =
                serde_json::from_str(&self.text(&format!("{path}/package.json"))?).map_err(err)?;
            if pkg["name"] != name
                || pkg["version"] != version
                || (v2 && pkg.get("dependencies") != entry.get("dependencies"))
            {
                return Err(UNKNOWN.into());
            }
            self.package_files(path, name, &base, entry, &pkg)?;
        }
        Ok(())
    }

    fn package_files(
        &mut self,
        path: &str,
        name: &str,
        base: &str,
        entry: &Value,
        pkg: &Value,
    ) -> Res<()> {
        let mut refs = manifest_targets(pkg)?;
        if let Some(main) = pkg.get("main") {
            let value = main.as_str().ok_or(UNKNOWN)?;
            let main = relative(value.strip_suffix('/').unwrap_or(value))?;
            if module(main) {
                refs.insert(main.to_owned());
            } else {
                // Refuse ambiguous CommonJS shorthand instead of guessing.
                let candidates = [format!("{main}.js"), format!("{main}/index.js")];
                let mut hits = candidates
                    .into_iter()
                    .filter(|p| self.pending.contains(&format!("{path}/{p}")));
                refs.insert(hits.next().ok_or(UNKNOWN)?);
                if hits.next().is_some() {
                    return Err(UNKNOWN.into());
                }
            }
        } else if self.pending.contains(&format!("{path}/index.js")) {
            refs.insert("index.js".into());
        }
        if name.starts_with("@types/") && self.pending.contains(&format!("{path}/index.d.ts")) {
            refs.insert("index.d.ts".into());
        }
        let commands = bins(name, pkg.get("bin"))?;
        if commands != bins(name, entry.get("bin"))? {
            return Err(UNKNOWN.into());
        }
        let executables: BTreeSet<_> = commands.values().cloned().collect();
        refs.extend(executables.iter().cloned());
        if refs.is_empty() {
            return Err(UNKNOWN.into());
        }

        // A directory or glob in "files" is not ownership evidence for
        // arbitrary edits below it. Only exact named modules can extend refs.
        if let Some(files) = pkg.get("files") {
            for file in files.as_array().ok_or(UNKNOWN)? {
                let s = file.as_str().ok_or(UNKNOWN)?;
                if module(s) && !s.contains('*') {
                    refs.insert(relative(s)?.to_owned());
                }
            }
        }
        for target in refs {
            if !module(&target) {
                return Err(UNKNOWN.into());
            }
            // Dual packages may set the interpretation of .js in one
            // output directory. A second project manifest is never a marker.
            if let Some((dir, _)) = target.strip_suffix(".js").and_then(|s| s.rsplit_once('/')) {
                let marker = format!("{path}/{dir}/package.json");
                if self.pending.contains(&marker)
                    && dir.split('/').all(|part| {
                        matches!(part, "dist" | "lib" | "esm" | "cjs" | "commonjs" | "es")
                    })
                {
                    let text = self.text(&marker)?;
                    let doc: FormatMarker = serde_json::from_str(&text).map_err(err)?;
                    if !text.trim_start().starts_with('{')
                        || !matches!(doc.format.as_str(), "module" | "commonjs")
                    {
                        return Err(UNKNOWN.into());
                    }
                }
            }
            let body = self.claim(&format!("{path}/{target}"), 16 * 1024 * 1024)?;
            let code = std::str::from_utf8(&body).map_err(err)?;
            if code.trim().is_empty() || body.contains(&0) {
                return Err(UNKNOWN.into());
            }
            if executables.contains(&target)
                && !body.starts_with(b"#!/usr/bin/env node\n")
                && !body.starts_with(b"#!/usr/bin/env node\r\n")
            {
                return Err(UNKNOWN.into());
            }
            // Accept only a paired generated map named by this exact module.
            let map = format!("{path}/{target}.map");
            if self.pending.contains(&map) {
                let leaf = target.rsplit('/').next().ok_or(UNKNOWN)?;
                let doc: Value = serde_json::from_str(&self.text(&map)?).map_err(err)?;
                if !code
                    .trim_end()
                    .ends_with(&format!("//# sourceMappingURL={leaf}.map"))
                    || doc["version"] != 3
                    || doc["file"] != leaf
                    || !doc["sources"].is_array()
                    || !doc["mappings"].is_string()
                {
                    return Err(UNKNOWN.into());
                }
            }
        }
        for doc in [
            "README.md",
            "README",
            "readme.md",
            "LICENSE",
            "LICENSE.md",
            "LICENSE.txt",
            "CHANGELOG.md",
            "changelog.md",
        ] {
            let key = format!("{path}/{doc}");
            if self.pending.contains(&key) {
                let text = self.text(&key)?;
                if text.trim().is_empty() || text.contains('\0') {
                    return Err(UNKNOWN.into());
                }
            }
        }
        for (command, target) in commands {
            let stem = format!("{base}.bin/{command}");
            if ["", ".cmd", ".ps1"]
                .iter()
                .any(|ext| self.pending.contains(&format!("{stem}{ext}")))
            {
                for (suffix, template) in [("", SH), (".cmd", CMD), (".ps1", PS)] {
                    let body = self.text(&format!("{stem}{suffix}"))?;
                    let mut expected = format!("../{name}/{target}");
                    if suffix == ".cmd" {
                        expected = expected.replace('/', "\\");
                    }
                    if !body
                        .lines()
                        .map(|line| line.trim_end_matches(' '))
                        .eq(template.replace("@TARGET@", &expected).lines())
                    {
                        return Err(UNKNOWN.into());
                    }
                }
            }
        }
        Ok(())
    }
}

// Complete, static command signatures. Match only the known Node launchers,
// allowing CRLF or LF. Unknown versions, extra lines and redirections veto.
const CMD: &str = r#"@ECHO off
GOTO start
:find_dp0
SET dp0=%~dp0
EXIT /b
:start
SETLOCAL
CALL :find_dp0

IF EXIST "%dp0%\node.exe" (
  SET "_prog=%dp0%\node.exe"
) ELSE (
  SET "_prog=node"
  SET PATHEXT=%PATHEXT:;.JS;=;%
)

endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\@TARGET@" %*"#;

const SH: &str = r#"#!/bin/sh
basedir=$(dirname "$(echo "$0" | sed -e 's,\\,/,g')")

case `uname` in
    *CYGWIN*|*MINGW*|*MSYS*)
        if command -v cygpath > /dev/null 2>&1; then
            basedir=`cygpath -w "$basedir"`
        fi
    ;;
esac

if [ -x "$basedir/node" ]; then
  exec "$basedir/node"  "$basedir/@TARGET@" "$@"
else
  exec node  "$basedir/@TARGET@" "$@"
fi"#;

const PS: &str = r#"#!/usr/bin/env pwsh
$basedir=Split-Path $MyInvocation.MyCommand.Definition -Parent

$exe=""
if ($PSVersionTable.PSVersion -lt "6.0" -or $IsWindows) {
  # Fix case when both the Windows and Linux builds of Node
  # are installed in the same directory
  $exe=".exe"
}
$ret=0
if (Test-Path "$basedir/node$exe") {
  # Support pipeline input
  if ($MyInvocation.ExpectingInput) {
    $input | & "$basedir/node$exe"  "$basedir/@TARGET@" $args
  } else {
    & "$basedir/node$exe"  "$basedir/@TARGET@" $args
  }
  $ret=$LASTEXITCODE
} else {
  # Support pipeline input
  if ($MyInvocation.ExpectingInput) {
    $input | & "node$exe"  "$basedir/@TARGET@" $args
  } else {
    & "node$exe"  "$basedir/@TARGET@" $args
  }
  $ret=$LASTEXITCODE
}
exit $ret"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn write(modules: &Path, name: &str, body: &str) {
        let file = modules.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, body).unwrap();
    }

    #[test]
    fn installed_scoped_nested_dist_and_types_have_exact_owners() {
        let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = tmp.path();
        let modules = root.join("node_modules");
        let add = |path: &str, body: &str| write(&modules, path, body);
        let check = || inspect(root, "node_modules");
        add(
            ".package-lock.json",
            r#"{"lockfileVersion":3,"requires":true,"packages":{
            "node_modules/@scope/demo":{"version":"1.0.0"},
            "node_modules/@scope/demo/node_modules/child":{"version":"1.1.0"},
            "node_modules/@types/test":{"version":"2.0.0"}}}"#,
        );
        add(
            "@scope/demo/package.json",
            r#"{"name":"@scope/demo","version":"1.0.0",
            "main":"./dist/index.js","types":"dist/index.d.ts","files":["dist","lib/helper.js"],
            "exports":{".":{"import":"./dist/index.mjs","require":"./dist/index.js"}},
            "dependencies":{"child":"1.1.0"}}"#,
        );
        add(
            "@scope/demo/dist/index.js",
            "module.exports = 42;\n//# sourceMappingURL=index.js.map\n",
        );
        add(
            "@scope/demo/dist/index.js.map",
            r#"{"version":3,"file":"index.js","sources":["index.ts"],"mappings":"AAAA"}"#,
        );
        add("@scope/demo/dist/index.mjs", "export default 42;");
        add(
            "@scope/demo/dist/index.d.ts",
            "declare const answer: number;",
        );
        add("@scope/demo/lib/helper.js", "exports.value = 42;");
        add("@scope/demo/README.md", "# Fixture");
        add("@scope/demo/LICENSE", "Fixture");
        add(
            "@scope/demo/node_modules/child/package.json",
            r#"{"name":"child","version":"1.1.0"}"#,
        );
        add(
            "@scope/demo/node_modules/child/index.js",
            "module.exports = 1;",
        );
        add(
            "@types/test/package.json",
            r#"{"name":"@types/test","version":"2.0.0"}"#,
        );
        add("@types/test/index.d.ts", "declare const test: string;");
        check().unwrap();
        add("@scope/demo/dist/local-work.js", "local");
        assert!(check().is_err());
        fs::remove_file(modules.join("@scope/demo/dist/local-work.js")).unwrap();
        check().unwrap();
        add(
            ".package-lock.json",
            r#"{"lockfileVersion":3,"packages":{
            "node_modules/@scope/demo/node_modules/child":{"version":"1.1.0"},
            "node_modules/@types/test":{"version":"2.0.0"}}}"#,
        );
        assert!(check().is_err());
    }

    #[test]
    fn v2_dependency_ranges_reject_unknowns_and_incompatible_upgrades() {
        for (spec, found, expected) in [
            ("^1.0.3", "1.2.0", true),
            ("^1.0.3", "2.0.0", false),
            ("^0.1.0", "0.1.2", true),
            ("^0.1.0", "0.2.0", false),
            ("^0.0.1", "0.0.2", false),
            ("~0.0.1", "0.0.2", true),
            ("~1.1.0", "1.2.0", false),
            ("~1.1.0", "1.0.9", false),
            ("^1.0.0", "1.2.3-beta", false),
            ("file:local", "1.0.0", false),
            ("latest", "1.0.0", false),
        ] {
            assert_eq!(satisfies(spec, found), expected, "{spec} / {found}");
        }
    }

    #[test]
    fn project_v2_requires_both_graphs_and_pins_the_external_evidence() {
        use serde_json::json;
        let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = tmp.path();
        let modules = root.join("node_modules");
        let add = |path: &str, body: &str| write(&modules, path, body);
        let check = || inspect(root, "node_modules");
        let manifest = json!({"name":"studio","version":"1.0.0","dependencies":{"demo":"1.0.0"}});
        let metadata =
            json!({"version":"1.0.0","integrity":format!("sha512-{}==", "A".repeat(86))});
        let deps = json!({"child":"1.0.0","shared":"1.0.0"});
        let mut lock = json!({
            "name":"studio","version":"1.0.0","lockfileVersion":2,"requires":true,
            "packages":{
                "":manifest,
                "node_modules/demo":metadata,
                "node_modules/shared":metadata,
                "node_modules/demo/node_modules/child":metadata
            },
            "dependencies":{"demo":metadata,"shared":metadata}
        });
        lock["packages"]["node_modules/demo"]["dependencies"] = deps.clone();
        lock["dependencies"]["demo"]["requires"] = deps.clone();
        lock["dependencies"]["demo"]["dependencies"] = json!({"child":metadata});
        let save = |v: &Value| write(root, "package-lock.json", &v.to_string());
        save(&lock);
        write(root, "package.json", &manifest.to_string());
        add(
            "demo/package.json",
            &json!({"name":"demo","version":"1.0.0","main":"lib","dependencies":deps}).to_string(),
        );
        add("demo/lib/index.js", "module.exports = 1;");
        add(
            "shared/package.json",
            r#"{"name":"shared","version":"1.0.0","main":"./entry"}"#,
        );
        add("shared/entry.js", "module.exports = 2;");
        add(
            "demo/node_modules/child/package.json",
            r#"{"name":"child","version":"1.0.0"}"#,
        );
        add("demo/node_modules/child/index.js", "module.exports = 3;");
        let expected = check().unwrap();
        assert!(expected.npm_lock.is_some());
        write(root, "package.json", &format!("{manifest}\n"));
        assert_ne!(check().unwrap(), expected);
        write(root, "package.json", &manifest.to_string());
        write(root, "package-lock.json", &format!("{lock}\n"));
        assert_ne!(check().unwrap(), expected);
        save(&lock);
        assert_eq!(check().unwrap(), expected);
        add("demo/lib.js", "ambiguous");
        assert!(check().is_err());
        fs::remove_file(modules.join("demo/lib.js")).unwrap();
        assert!(check().is_ok());
        for (pointer, value) in [
            ("/lockfileVersion", json!(1)),
            (
                "/dependencies/demo/dependencies/child/version",
                json!("1.0.1"),
            ),
            ("/dependencies/shared/integrity", json!("mismatch")),
            ("/packages/node_modules~1demo/dependencies", json!({})),
            ("/packages//dependencies", json!({"demo":"2.0.0"})),
        ] {
            let mut bad = lock.clone();
            *bad.pointer_mut(pointer).unwrap() = value;
            save(&bad);
            assert!(check().is_err(), "{pointer}");
        }
        let mut orphan = lock.clone();
        orphan["dependencies"]["orphan"] = metadata.clone();
        orphan["packages"]["node_modules/orphan"] = metadata;
        add(
            "orphan/package.json",
            r#"{"name":"orphan","version":"1.0.0"}"#,
        );
        add("orphan/index.js", "module.exports = 4;");
        save(&orphan);
        assert!(check().is_err());
        fs::remove_dir_all(modules.join("orphan")).unwrap();
        save(&lock);
        check().unwrap();
        add(".package-lock.json", "malformed");
        assert!(check().is_err());
    }

    #[test]
    fn dual_build_claims_exact_types_imports_and_browser_variants() {
        let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = tmp.path();
        let modules = root.join("node_modules");
        let add = |path: &str, body: &str| write(&modules, path, body);
        let check = || inspect(root, "node_modules");
        add(
            ".package-lock.json",
            r#"{"lockfileVersion":3,"packages":{
            "node_modules/dual":{"version":"2.1.0-rc.3+build.42"}}}"#,
        );
        let manifest = r##"{
            "name":"dual","version":"2.1.0-rc.3+build.42",
            "exports":{".":{
                "import":{"types":"./dist/esm/index.d.mts","default":"./dist/esm/index.js"},
                "require":{"types":"./dist/cjs/index.d.cts","default":"./dist/cjs/index.js"}},
                "./features/*":"./features/*.mts",
                "./package.json":"./package.json"},
            "imports":{"#core":{"node":"./lib/core.cts","default":"./lib/core.mts"}},
            "typesVersions":{"<5.0":{"*":["compat/index.d.ts"]},">=5.0":{"*":["dist/esm/*"]}},
            "browser":{"./dist/esm/index.js":"./dist/browser.js","fs":false},
            "unpkg":"./dist/dual.min.js",
            "files":["dist","features/one.mts","views/Card.tsx","views/Legacy.jsx"]
        }"##;
        add("dual/package.json", manifest);
        add("dual/dist/esm/package.json", r#"{"type":"module"}"#);
        add("dual/dist/cjs/package.json", r#"{"type":"commonjs"}"#);
        for name in [
            "dist/esm/index.d.mts",
            "dist/cjs/index.d.cts",
            "compat/index.d.ts",
        ] {
            add(
                &format!("dual/{name}"),
                "export declare const result: number;",
            );
        }
        for name in [
            "dist/esm/index.js",
            "dist/cjs/index.js",
            "lib/core.cts",
            "lib/core.mts",
            "dist/browser.js",
            "dist/dual.min.js",
            "features/one.mts",
            "views/Card.tsx",
            "views/Legacy.jsx",
        ] {
            add(&format!("dual/{name}"), "const result = 7;");
        }
        check().unwrap();
        // The wildcard matches this file, but no manifest names it.
        add("dual/features/draft.mts", "private work");
        assert!(check().is_err());
        fs::remove_file(modules.join("dual/features/draft.mts")).unwrap();
        check().unwrap();
        add(
            "dual/dist/esm/package.json",
            r#"{"type":"module","name":"local"}"#,
        );
        assert!(check().is_err());
        add(
            "dual/dist/esm/package.json",
            r#"{"type":"commonjs","type":"module"}"#,
        );
        assert!(check().is_err());
        add("dual/dist/esm/package.json", r#"{"type":"module"}"#);
        add("dual/package.json", &manifest.replace("rc.3", "rc.4"));
        assert!(check().is_err());
    }

    #[test]
    fn additional_routes_never_authorize_external_or_unlisted_paths() {
        let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = tmp.path();
        let modules = root.join("node_modules");
        let add = |path: &str, body: &str| write(&modules, path, body);
        let check = || inspect(root, "node_modules");
        add(
            ".package-lock.json",
            r#"{"lockfileVersion":3,"packages":{"node_modules/ui":{"version":"1.2.3"}}}"#,
        );
        add("ui/client.ts", "export const c = 1;");
        let manifest = r#"{"name":"ui","version":"1.2.3","browser":"./client.ts"}"#;
        add("ui/package.json", manifest);
        check().unwrap();
        for route in [
            "../client.ts",
            "./node_modules/other/client.ts",
            "./unknown.ts",
            "C:/client.ts",
            "file:client.ts",
        ] {
            add("ui/package.json", &manifest.replace("./client.ts", route));
            assert!(check().is_err());
        }
        add("ui/package.json", manifest);
        check().unwrap();
        add("ui/client.local.ts", "local edits");
        assert!(check().is_err());
    }

    #[test]
    fn bin_shims_must_be_complete_unmodified_and_target_the_registered_command() {
        let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = tmp.path();
        let modules = root.join("node_modules");
        let add = |path: &str, body: &str| write(&modules, path, body);
        let check = || inspect(root, "node_modules");
        add(
            ".package-lock.json",
            r#"{"lockfileVersion":3,"packages":{"node_modules/demo":{"version":"1.0.0","bin":{"hello":"bin/start.js"}}}}"#,
        );
        add(
            "demo/package.json",
            r#"{"name":"demo","version":"1.0.0","bin":{"hello":"./bin/start.js"}}"#,
        );
        add(
            "demo/bin/start.js",
            "#!/usr/bin/env node\nconsole.log('hello')",
        );
        add(
            ".bin/hello",
            &SH.replace("@TARGET@", "../demo/bin/start.js"),
        );
        add(
            ".bin/hello.cmd",
            &CMD.replace("@TARGET@", r"..\demo\bin\start.js")
                .replace('\n', "\r\n"),
        );
        assert!(check().is_err());
        let valid = PS.replace("@TARGET@", "../demo/bin/start.js");
        add(".bin/hello.ps1", &valid);
        check().unwrap();
        add(".bin/hello.ps1", &valid.replace("start.js", "other.js"));
        assert!(check().is_err());
        add(".bin/hello.ps1", &format!("{valid}\n# personal notes"));
        assert!(check().is_err());
    }
}
