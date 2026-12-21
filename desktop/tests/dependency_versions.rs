//! Check the full lock, including GTK packages that Windows builds skip.
use semver::Version;
use serde::Deserialize;

#[derive(Deserialize)]
struct Lock {
    package: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
}

fn packages() -> Vec<Package> {
    toml::from_str::<Lock>(include_str!("../../Cargo.lock"))
        .unwrap()
        .package
}

#[test]
fn resolved_versions_meet_reviewed_advisory_floors() {
    for package in packages() {
        let minimum = match package.name.as_str() {
            "glib" => Version::new(0, 20, 0), // GHSA-wrw7-89jp-8q8g
            "zip" => Version::new(9, 0, 5),   // strictest of Dependabot #2–4
            _ => continue,
        };
        let version = Version::parse(&package.version).unwrap();
        assert!(
            version >= minimum,
            "{} {version} is below the reviewed minimum {minimum}",
            package.name
        );
    }
}

#[test]
fn desktop_and_ui_use_the_same_tauri_minor() {
    let ui: serde_json::Value =
        serde_json::from_str(include_str!("../../ui/package-lock.json")).unwrap();
    let api = Version::parse(
        ui["packages"]["node_modules/@tauri-apps/api"]["version"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let mut found = false;
    for package in packages().into_iter().filter(|p| p.name == "tauri") {
        let rust = Version::parse(&package.version).unwrap();
        assert_eq!((rust.major, rust.minor), (api.major, api.minor));
        found = true;
    }
    assert!(found, "missing Tauri runtime in Cargo.lock");
}
