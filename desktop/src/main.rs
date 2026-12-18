#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use catalog::{ArchivePlan, ArchiveReceipt, Catalog};
use model::*;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

async fn blocking<T: Send + 'static>(task: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn roots(cat: State<'_, Catalog>) -> Res<Vec<RootState>> {
    let cat = cat.inner().clone();
    blocking(move || cat.roots()).await
}

#[tauri::command]
async fn add(cat: State<'_, Catalog>) -> Res<Option<Root>> {
    let cat = cat.inner().clone();
    blocking(move || {
        rfd::FileDialog::new()
            .set_title("Choose a project root")
            .pick_folder()
            .map(|path| {
                locations::refresh();
                if locations::blocked(&path) {
                    return Err("Choose a local project folder outside protected locations".into());
                }
                let normalized = plain_path(&path)?;
                if let Some(r) = cat.roots()?.into_iter().find(|r| r.root.path == normalized) {
                    if identity(&normalized)? != r.root.id {
                        return Err("Root changed. Forget it before adding again.".into());
                    }
                    return Ok(r.root);
                }
                cat.add(path, false, false)
            })
            .transpose()
    })
    .await
}

#[tauri::command]
async fn root_options(
    cat: State<'_, Catalog>,
    id: RootId,
    folders: bool,
    nested: bool,
) -> Res<Root> {
    let cat = cat.inner().clone();
    blocking(move || {
        let root = cat
            .roots()?
            .into_iter()
            .find(|r| r.root.id == id)
            .ok_or("Unknown root")?
            .root;
        if identity(&root.path)? != id {
            return Err("Root changed".into());
        }
        cat.add(root.path, folders, nested)
    })
    .await
}
#[tauri::command]
async fn archive_plan(cat: State<'_, Catalog>, app: AppHandle, id: CheckoutId) -> Res<ArchivePlan> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.archive_plan(&id, &|msg| {
            let _ = app.emit("archive-progress", msg);
        })
    })
    .await
}
#[tauri::command]
async fn archive_apply(
    cat: State<'_, Catalog>,
    app: AppHandle,
    id: String,
    excluded: Vec<String>,
) -> Res<ArchiveReceipt> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.archive_apply(&id, excluded, &|msg| {
            let _ = app.emit("archive-progress", msg);
        })
    })
    .await
}
#[tauri::command]
async fn restore_archive(
    cat: State<'_, Catalog>,
    app: AppHandle,
    id: String,
) -> Res<ArchiveReceipt> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.restore_archive(&id, &|msg| {
            let _ = app.emit("archive-progress", msg);
        })
    })
    .await
}
#[tauri::command]
async fn archives(cat: State<'_, Catalog>) -> Res<catalog::ArchiveHistory> {
    let cat = cat.inner().clone();
    blocking(move || cat.archive_history()).await
}
#[tauri::command]
fn cancel_archive(cat: State<'_, Catalog>) {
    cat.cancel_archive()
}

#[tauri::command]
async fn forget(cat: State<'_, Catalog>, id: RootId) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || cat.forget(&id)).await
}

#[tauri::command]
async fn scan(
    app: AppHandle,
    cat: State<'_, Catalog>,
    id: Option<RootId>,
    force: bool,
) -> Res<Vec<ScanEvent>> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.scan(id, force, &|e| {
            let _ = app.emit("progress", e);
        })
    })
    .await
}

#[tauri::command]
fn cancel(cat: State<'_, Catalog>) {
    cat.cancel()
}

#[tauri::command]
async fn search(cat: State<'_, Catalog>, q: Query) -> Res<Vec<ProjectSummary>> {
    let cat = cat.inner().clone();
    blocking(move || cat.search(q)).await
}

#[tauri::command]
async fn detail(cat: State<'_, Catalog>, id: CheckoutId) -> Res<Detail> {
    let cat = cat.inner().clone();
    blocking(move || cat.detail(&id)).await
}

#[tauri::command]
async fn observe(cat: State<'_, Catalog>, id: CheckoutId, months: u32) -> Res<Observation> {
    let cat = cat.inner().clone();
    blocking(move || cat.observe(&id, months)).await
}

#[tauri::command]
async fn assess(cat: State<'_, Catalog>, id: CheckoutId, months: u32) -> Res<Activity> {
    let cat = cat.inner().clone();
    blocking(move || cat.assess(&id, months)).await
}

#[tauri::command]
async fn preview(
    app: AppHandle,
    cat: State<'_, Catalog>,
    ids: Vec<CheckoutId>,
    mode: PreviewMode,
) -> Res<PreviewPlan> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.preview_with_progress(ids, mode, |ordinal, total, id| {
            let _ = app.emit("inspecting", (ordinal, total, id));
        })
    })
    .await
}

#[tauri::command]
async fn cleanup_options(
    cat: State<'_, Catalog>,
    ids: Vec<CheckoutId>,
    mode: PreviewMode,
) -> Res<CleanupOptions> {
    let cat = cat.inner().clone();
    blocking(move || cat.cleanup_options(ids, mode)).await
}

#[tauri::command]
async fn review_cleanup(
    cat: State<'_, Catalog>,
    operation_id: String,
    selected: Vec<String>,
) -> Res<CleanupReview> {
    let cat = cat.inner().clone();
    blocking(move || cat.review_cleanup(operation_id, selected)).await
}

#[tauri::command]
async fn apply_cleanup(
    app: AppHandle,
    cat: State<'_, Catalog>,
    operation_id: String,
    confirmation: String,
) -> Res<ActionReceipt> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.apply_cleanup(operation_id, confirmation, |ordinal, total, id| {
            let _ = app.emit("cleanup-progress", (ordinal, total, id));
        })
    })
    .await
}

#[tauri::command]
async fn open_folder(cat: State<'_, Catalog>, id: CheckoutId) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || {
        let path = cat.folder(&id)?;
        #[cfg(windows)]
        let executable =
            std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing SystemRoot")?)
                .join("explorer.exe");
        #[cfg(target_os = "macos")]
        let executable = "/usr/bin/open";
        #[cfg(all(unix, not(target_os = "macos")))]
        let executable = "/usr/bin/xdg-open";
        let mut child = std::process::Command::new(executable)
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    })
    .await
}

#[tauri::command]
fn watch(app: AppHandle, cat: State<'_, Catalog>) -> Res<()> {
    let handle = app.clone();
    let watcher = cat.watch(Arc::new(move |e| {
        let _ = handle.emit("progress", e);
    }))?;
    app.manage(std::sync::Mutex::new(watcher));
    Ok(())
}

#[tauri::command]
fn archive_location(cat: State<'_, Catalog>) -> std::path::PathBuf {
    cat.archive_location()
}

#[tauri::command]
async fn removal_review(
    cat: State<'_, Catalog>,
    id: CheckoutId,
    keeper: CheckoutId,
) -> Res<catalog::RemovalPlan> {
    let cat = cat.inner().clone();
    blocking(move || cat.removal_review(&id, &keeper)).await
}
#[tauri::command]
async fn removal_apply(
    cat: State<'_, Catalog>,
    id: String,
    confirmation: String,
) -> Res<catalog::RemovalReceipt> {
    let cat = cat.inner().clone();
    blocking(move || cat.removal_apply(&id, &confirmation)).await
}
#[tauri::command]
async fn removals(cat: State<'_, Catalog>) -> Res<Vec<catalog::RemovalReceipt>> {
    let cat = cat.inner().clone();
    blocking(move || cat.removals()).await
}
#[tauri::command]
async fn recover_checkout(cat: State<'_, Catalog>, id: String) -> Res<catalog::RemovalReceipt> {
    let cat = cat.inner().clone();
    blocking(move || cat.recover_checkout(&id)).await
}
fn main() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(Catalog::open().map_err(std::io::Error::other)?);
            let mut window =
                tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?;
            // Keep Tauri's own directory creation inside the isolated profile
            // too, before WebView2 reads its user-data override.
            if std::env::var_os("PROJECTARIUM_HOME").is_some() {
                if let Some(profile) = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER") {
                    let path = std::path::PathBuf::from(profile);
                    if path.is_absolute() {
                        window = window.data_directory(path);
                    }
                }
            }
            window.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            roots,
            add,
            root_options,
            removal_review,
            removal_apply,
            removals,
            recover_checkout,
            archive_plan,
            archive_apply,
            archives,
            archive_location,
            restore_archive,
            cancel_archive,
            forget,
            scan,
            cancel,
            search,
            detail,
            observe,
            assess,
            preview,
            cleanup_options,
            review_cleanup,
            apply_cleanup,
            open_folder,
            watch
        ])
        .run(tauri::generate_context!())
        .expect("Unable to start Projectarium");
}
