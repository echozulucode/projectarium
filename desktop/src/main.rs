#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use catalog::{ArchivePlan, ArchiveReceipt, Catalog};
use model::*;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
mod jobs;
mod space;

use std::sync::atomic::{AtomicU64, Ordering};
#[derive(Default)]
struct SizeCheck(Arc<AtomicU64>);

#[tauri::command]
fn begin_sizes(state: State<'_, SizeCheck>) -> u64 {
    state.0.fetch_add(1, Ordering::SeqCst) + 1
}

#[tauri::command]
fn cancel_sizes(state: State<'_, SizeCheck>, run: u64) {
    let _ = state
        .0
        .compare_exchange(run, run.wrapping_add(1), Ordering::SeqCst, Ordering::SeqCst);
}

#[tauri::command]
async fn output_bytes(
    cat: State<'_, Catalog>,
    state: State<'_, SizeCheck>,
    run: u64,
    id: CheckoutId,
    force: Option<bool>,
) -> Res<u64> {
    let cat = cat.inner().clone();
    let current = state.0.clone();
    blocking(move || {
        let canceled = || current.load(Ordering::SeqCst) != run;
        cat.yield_to_foreground();
        if canceled() {
            return Err("Size check canceled".into());
        }
        cat.output_bytes_with(&id, force.unwrap_or(false), canceled)
    })
    .await
}

#[tauri::command]
async fn space_sample(cat: State<'_, Catalog>) -> Res<Option<space::SpaceSample>> {
    let cat = cat.inner().clone();
    blocking(move || Ok(space::sample(cat.home_path()))).await
}

#[tauri::command]
async fn keepers(cat: State<'_, Catalog>) -> Res<std::collections::BTreeMap<String, String>> {
    let cat = cat.inner().clone();
    blocking(move || cat.keepers()).await
}

#[tauri::command]
async fn set_keeper(
    cat: State<'_, Catalog>,
    id: CheckoutId,
    peer: CheckoutId,
    expected: Option<CheckoutId>,
) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || cat.set_keeper(&id, &peer, expected)).await
}

#[tauri::command]
async fn clear_keeper(cat: State<'_, Catalog>, id: CheckoutId) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || cat.clear_keeper(&id)).await
}

static WORK_GATE: std::sync::RwLock<()> = std::sync::RwLock::new(());
/// Set once the person chose to install an update: new work is refused
/// while running work finishes or is canceled.
static UPDATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

async fn blocking<T: Send + 'static>(task: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(move || {
        if UPDATING.load(Ordering::SeqCst) {
            return Err("An update is starting.".into());
        }
        let _guard = WORK_GATE.try_read().map_err(|_| "An update is starting.")?;
        // The updater may have closed admission between the first check
        // and taking this guard; don't accept work after that boundary.
        if UPDATING.load(Ordering::SeqCst) {
            return Err("An update is starting.".into());
        }
        task()
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn roots(cat: State<'_, Catalog>) -> Res<Vec<RootState>> {
    let cat = cat.inner().clone();
    blocking(move || cat.roots()).await
}

#[tauri::command]
async fn review_relink(cat: State<'_, Catalog>, id: RootId) -> Res<Option<catalog::RelinkPlan>> {
    let cat = cat.inner().clone();
    blocking(move || {
        rfd::FileDialog::new()
            .set_title("Locate moved project folder")
            .pick_folder()
            .map(|path| cat.review_relink(&id, path))
            .transpose()
    })
    .await
}

#[tauri::command]
async fn apply_relink(cat: State<'_, Catalog>, token: String) -> Res<Root> {
    let cat = cat.inner().clone();
    blocking(move || cat.apply_relink(&token)).await
}

#[tauri::command]
async fn add_project(cat: State<'_, Catalog>, start_root: Option<RootId>) -> Res<Option<Root>> {
    let cat = cat.inner().clone();
    blocking(move || {
        let mut picker = rfd::FileDialog::new();
        if let Some(id) = start_root {
            picker = picker.set_directory(cat.root_folder(&id)?);
        }
        picker
            .set_title("Choose one non-Git project folder")
            .pick_folder()
            .map(|path| cat.add_project(path))
            .transpose()
    })
    .await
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
                    if r.root.single {
                        return Err("Already an individual project. Forget it before adding it as a scan root.".into());
                    }
                    if identity(&normalized)? != r.root.id {
                        return Err("Root changed. Forget it before adding again.".into());
                    }
                    return Ok(r.root);
                }
                // Standalone folder projects and nested repositories are on by default.
                cat.add(path, true, true)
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
        let _first = cat.foreground();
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
/// What an archive would hold and leave out (PA-I72).
#[tauri::command]
async fn archive_preview(
    cat: State<'_, Catalog>,
    app: AppHandle,
    id: CheckoutId,
) -> Res<catalog::ArchivePreview> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.archive_preview(&id, &|msg| {
            let _ = app.emit("archive-progress", msg);
        })
    })
    .await
}
/// Clean or Deep clean, pack and verify, then delete the project folder
/// (PA-I72).
#[tauri::command]
async fn archive_project(
    cat: State<'_, Catalog>,
    app: AppHandle,
    id: CheckoutId,
    clean: Option<PreviewMode>,
    remove: bool,
) -> Res<catalog::ArchiveOutcome> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.archive_project(&id, clean, remove, &|msg| {
            let _ = app.emit("archive-progress", msg);
        })
    })
    .await
}
/// Delete an archived project's folder after it was in use (PA-I72).
#[tauri::command]
async fn archive_delete(
    cat: State<'_, Catalog>,
    app: AppHandle,
    id: CheckoutId,
    archive: String,
) -> Res<catalog::ArchiveOutcome> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.archive_delete(&id, &archive, &|msg| {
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
async fn cleanup_history(cat: State<'_, Catalog>) -> Res<catalog::CleanupHistory> {
    let cat = cat.inner().clone();
    blocking(move || cat.cleanup_history()).await
}

#[tauri::command]
async fn open_cleanup_folder(
    cat: State<'_, Catalog>,
    operation_id: String,
    id: String,
    object_id: String,
) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || reveal(cat.cleanup_folder(&operation_id, &id, &object_id)?)).await
}

#[tauri::command]
async fn open_archive_folder(cat: State<'_, Catalog>, id: String, sha256: String) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || reveal(cat.archive_folder(&id, &sha256)?)).await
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

/// Startup: update only what changed while the app was closed.
#[tauri::command]
async fn catch_up(app: AppHandle, cat: State<'_, Catalog>) -> Res<catalog::CatchUp> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.catch_up(&|e| {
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
async fn observe(
    cat: State<'_, Catalog>,
    id: CheckoutId,
    months: u32,
    force: Option<bool>,
) -> Res<Observation> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.yield_to_foreground();
        cat.observe_with(&id, months, force.unwrap_or(false))
    })
    .await
}

/// Forget saved sizes and hints for one project or every project of a root.
#[tauri::command]
async fn reindex(
    cat: State<'_, Catalog>,
    project: Option<CheckoutId>,
    root: Option<RootId>,
) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || cat.reindex(project.as_deref(), root.as_deref())).await
}

#[tauri::command]
async fn index_metrics(cat: State<'_, Catalog>) -> Res<catalog::AnalysisMetrics> {
    let cat = cat.inner().clone();
    blocking(move || cat.analysis_metrics()).await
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
        let _first = cat.foreground();
        cat.preview_with_progress(ids, mode, |ordinal, total, id| {
            let _ = app.emit("inspecting", (ordinal, total, id));
        })
    })
    .await
}

#[derive(serde::Serialize)]
struct CleanupInspection {
    #[serde(flatten)]
    options: CleanupOptions,
    snapshot: PreviewPlan,
    reused: usize,
}

#[tauri::command]
async fn warm_cleanup(cat: State<'_, Catalog>, id: CheckoutId, mode: PreviewMode) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.yield_to_foreground();
        cat.warm_cleanup(vec![id], mode)
    })
    .await
}

#[tauri::command]
async fn cleanup_options(
    app: AppHandle,
    cat: State<'_, Catalog>,
    ids: Vec<CheckoutId>,
    mode: PreviewMode,
    refresh: Option<bool>,
) -> Res<CleanupInspection> {
    let cat = cat.inner().clone();
    blocking(move || {
        // The user waits for this review: background checks pause.
        let _first = cat.foreground();
        let progress = |ordinal: usize, total: usize, id: &str| {
            let _ = app.emit("inspecting", (ordinal, total, id));
        };
        let (options, snapshot, reused) = if refresh.unwrap_or(false) {
            let (options, snapshot) = cat.cleanup_inspection(ids, mode, progress)?;
            (options, snapshot, 0)
        } else {
            cat.cleanup_inventory(ids, mode, progress)?
        };
        Ok(CleanupInspection {
            options,
            snapshot,
            reused,
        })
    })
    .await
}

#[tauri::command]
async fn review_deletion(
    cat: State<'_, Catalog>,
    operation_id: String,
    selected: Vec<String>,
) -> Res<CleanupReview> {
    let cat = cat.inner().clone();
    blocking(move || cat.review_deletion(operation_id, selected)).await
}

#[tauri::command]
async fn delete_artifacts(
    app: AppHandle,
    cat: State<'_, Catalog>,
    operation_id: String,
    selected: Vec<String>,
    confirmed: bool,
    confirmation: Option<String>,
) -> Res<ActionReceipt> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.delete_artifacts(
            operation_id,
            selected,
            confirmed,
            confirmation,
            |ordinal, total, id| {
                let _ = app.emit("cleanup-progress", (ordinal, total, id));
            },
        )
    })
    .await
}

#[tauri::command]
async fn confirm_artifacts(
    app: AppHandle,
    cat: State<'_, Catalog>,
    operation_id: String,
    selected: Vec<String>,
    confirmed: bool,
) -> Res<ActionReceipt> {
    let cat = cat.inner().clone();
    blocking(move || {
        cat.confirm_artifacts(operation_id, selected, confirmed, |ordinal, total, id| {
            let _ = app.emit("cleanup-progress", (ordinal, total, id));
        })
    })
    .await
}

#[tauri::command]
async fn confirm_cleanup(
    app: AppHandle,
    cat: State<'_, Catalog>,
    operation_id: String,
    selected: Vec<String>,
    risky: Vec<String>,
) -> Res<ActionReceipt> {
    let cat = cat.inner().clone();
    let after = cat.clone();
    let notify = app.clone();
    let receipt = blocking(move || {
        cat.confirm_cleanup(operation_id, selected, risky, |ordinal, total, id| {
            let _ = app.emit("cleanup-progress", (ordinal, total, id));
        })
    })
    .await?;
    let mut ids: Vec<String> = receipt
        .items
        .iter()
        .map(|i| i.entry.checkout_id.clone())
        .collect();
    ids.sort();
    ids.dedup();
    if !ids.is_empty() {
        jobs::remeasure(&notify, &after, ids);
    }
    Ok(receipt)
}

/// Confirm a review and run it in the background (R6.36). Returns once the
/// accepted items are bound to a live check; the review's slot is free for
/// the next one. Progress and results arrive as `cleanup-jobs` events.
#[tauri::command]
async fn queue_cleanup(
    app: AppHandle,
    cat: State<'_, Catalog>,
    queue: State<'_, jobs::Queue>,
    operation_id: String,
    selected: Vec<String>,
    risky: Vec<String>,
) -> Res<jobs::CleanupJob> {
    let cat = cat.inner().clone();
    let queue = queue.inner().clone();
    blocking(move || {
        let _first = cat.foreground();
        let accepted = cat.accept_cleanup(operation_id, selected, risky)?;
        Ok(queue.push(&app, &cat, accepted))
    })
    .await
}

#[tauri::command]
fn cleanup_jobs(queue: State<'_, jobs::Queue>) -> Vec<jobs::CleanupJob> {
    queue.list()
}

/// Forget one finished job, or every finished job when `id` is absent.
#[tauri::command]
fn dismiss_cleanup_job(app: AppHandle, queue: State<'_, jobs::Queue>, id: Option<String>) {
    queue.dismiss(&app, id)
}

#[tauri::command]
async fn review_cleanup(
    cat: State<'_, Catalog>,
    operation_id: String,
    selected: Vec<String>,
) -> Res<CleanupReview> {
    let cat = cat.inner().clone();
    blocking(move || {
        let _first = cat.foreground();
        cat.review_cleanup(operation_id, selected)
    })
    .await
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
async fn open_tracked_folder(
    cat: State<'_, Catalog>,
    operation_id: String,
    id: CheckoutId,
) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || reveal(cat.tracked_folder(&operation_id, &id)?)).await
}

#[tauri::command]
async fn open_folder(cat: State<'_, Catalog>, id: CheckoutId, location: Option<bool>) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || {
        let path = if location == Some(true) {
            cat.root_folder(&id)?
        } else {
            cat.folder(&id)?
        };
        reveal(path)
    })
    .await
}

fn reveal(path: std::path::PathBuf) -> Res<()> {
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
}

#[tauri::command]
fn watch(app: AppHandle, cat: State<'_, Catalog>) -> Res<()> {
    let handle = app.clone();
    let changed = app.clone();
    let pending = app.clone();
    // Changes only mark projects pending (display). Measurement waits for the
    // scheduled pass, which reports the ids through `analysis-changed`.
    let watcher = cat.watch_scheduled(
        Arc::new(move |e| {
            let _ = handle.emit("progress", e);
        }),
        Arc::new(move |ids| {
            let _ = changed.emit("analysis-changed", ids);
        }),
        Arc::new(move |ids| {
            let _ = pending.emit("analysis-pending", ids);
        }),
    )?;
    app.manage(std::sync::Mutex::new(watcher));
    Ok(())
}

/// Projects waiting for the next scheduled or explicit pass.
#[tauri::command]
async fn pending_projects(cat: State<'_, Catalog>) -> Res<Vec<PendingProject>> {
    let cat = cat.inner().clone();
    blocking(move || cat.pending()).await
}

/// Saved cleanup estimates. Starts no review.
#[tauri::command]
async fn cleanup_potential(cat: State<'_, Catalog>) -> Res<Vec<CleanupPotential>> {
    let cat = cat.inner().clone();
    blocking(move || cat.cleanup_potential()).await
}

/// Explicit request: handle pending projects now instead of at the next
/// scheduled pass. The UI measures the returned projects again.
#[tauri::command]
async fn check_pending(app: AppHandle, cat: State<'_, Catalog>) -> Res<Vec<String>> {
    let cat = cat.inner().clone();
    let ids = blocking(move || {
        cat.run_pending(&move |e| {
            let _ = app.emit("progress", e);
        })
    })
    .await?;
    Ok(ids)
}

#[tauri::command]
async fn shelf(cat: State<'_, Catalog>) -> Res<catalog::ShelfListing> {
    let cat = cat.inner().clone();
    blocking(move || cat.shelf()).await
}
#[tauri::command]
async fn shelf_files(cat: State<'_, Catalog>, id: String) -> Res<catalog::ShelfContents> {
    let cat = cat.inner().clone();
    blocking(move || cat.shelf_files(&id)).await
}
#[tauri::command]
async fn shelf_search(cat: State<'_, Catalog>, query: String) -> Res<Vec<catalog::ShelfMatch>> {
    let cat = cat.inner().clone();
    blocking(move || cat.shelf_search(&query)).await
}
#[tauri::command]
async fn shelf_preview(
    cat: State<'_, Catalog>,
    id: String,
    entry: String,
) -> Res<catalog::ShelfPreview> {
    let cat = cat.inner().clone();
    blocking(move || cat.shelf_preview(&id, &entry)).await
}
/// Saves one file from a ZIP where the owner chooses in a save dialog.
/// `None` when the dialog was closed.
#[tauri::command]
async fn shelf_extract(cat: State<'_, Catalog>, id: String, entry: String) -> Res<Option<u64>> {
    let cat = cat.inner().clone();
    blocking(move || {
        let name = entry.rsplit('/').find(|s| !s.is_empty()).unwrap_or("file");
        rfd::FileDialog::new()
            .set_title("Save a copy of this file")
            .set_file_name(name)
            .save_file()
            .map(|dest| cat.shelf_extract(&id, &entry, &dest))
            .transpose()
    })
    .await
}
#[tauri::command]
async fn open_shelf_folder(cat: State<'_, Catalog>, id: Option<String>) -> Res<()> {
    let cat = cat.inner().clone();
    blocking(move || reveal(cat.shelf_folder(id.as_deref())?)).await
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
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
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .manage(SizeCheck::default())
        .manage(jobs::Queue::default())
        .setup(|app| {
            app.manage(Catalog::open().map_err(std::io::Error::other)?);
            // PA-I73: archives made before PA-I72 take the dated ZIP name.
            // One that cannot be renamed now keeps working and is retried.
            let _ = app.state::<Catalog>().migrate_archive_names();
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
            check_update,
            install_update,
            roots,
            keepers,
            set_keeper,
            clear_keeper,
            space_sample,
            begin_sizes,
            cancel_sizes,
            output_bytes,
            reindex,
            index_metrics,
            add,
            root_options,
            add_project,
            review_relink,
            apply_relink,
            removal_review,
            removal_apply,
            removals,
            recover_checkout,
            archive_plan,
            archive_apply,
            archive_project,
            archive_preview,
            archive_delete,
            archives,
            cleanup_history,
            open_cleanup_folder,
            open_archive_folder,
            archive_location,
            app_version,
            shelf,
            shelf_files,
            shelf_search,
            shelf_preview,
            shelf_extract,
            open_shelf_folder,
            restore_archive,
            cancel_archive,
            forget,
            scan,
            catch_up,
            cancel,
            search,
            detail,
            observe,
            assess,
            preview,
            cleanup_options,
            warm_cleanup,
            confirm_artifacts,
            confirm_cleanup,
            queue_cleanup,
            cleanup_jobs,
            dismiss_cleanup_job,
            review_deletion,
            delete_artifacts,
            review_cleanup,
            apply_cleanup,
            open_folder,
            open_tracked_folder,
            pending_projects,
            cleanup_potential,
            check_pending,
            watch
        ])
        .run(tauri::generate_context!())
        .expect("Unable to start Projectarium");
}

#[cfg(windows)]
fn projectarium_updater(app: &tauri::AppHandle) -> Result<tauri_plugin_updater::Updater, String> {
    use tauri_plugin_updater::UpdaterExt;
    let config = app.config().plugins.0.get("updater");
    if config
        .and_then(|value| value.get("pubkey"))
        .and_then(serde_json::Value::as_str)
        .is_none_or(|key| key.starts_with("REPLACE_WITH_"))
    {
        return Err("Automatic updates are not configured for this build.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let location = exe.parent().ok_or("Install location unavailable.")?;
    if !location.join(".projectarium-install").is_file() {
        return Err("Automatic updates require an installed copy of Projectarium.".into());
    }
    let mut install_directory = std::ffi::OsString::from("/D=");
    install_directory.push(location);
    app.updater_builder()
        .installer_arg(install_directory)
        .restart_after_install(true)
        .build()
        .map_err(|_| "Could not initialize the updater.".into())
}

/// A newer release: its version and what is new in it.
#[derive(serde::Serialize)]
struct Available {
    version: String,
    notes: String,
}

#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> Result<Option<Available>, String> {
    #[cfg(windows)]
    {
        projectarium_updater(&app)?
            .check()
            .await
            .map(|update| {
                update.map(|update| Available {
                    version: update.version,
                    notes: update.body.unwrap_or_default(),
                })
            })
            .map_err(|_| "Could not check for updates. Try again later.".into())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Automatic updates are available on Windows only.".into())
    }
}

#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    cat: State<'_, Catalog>,
    sizes: State<'_, SizeCheck>,
    queue: State<'_, jobs::Queue>,
    version: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let update = projectarium_updater(&app)?
            .check()
            .await
            .map_err(|_| "Could not check for updates. Try again later.")?
            .filter(|update| update.version == version)
            .ok_or("The update changed. Check again before installing.")?;
        // Bytes so far and the size, for the window's progress bar.
        let progress = app.clone();
        let mut received = 0u64;
        let bytes = update
            .download(
                move |chunk, total| {
                    received += chunk as u64;
                    let _ = progress.emit("update-progress", (received, total));
                },
                || {},
            )
            .await
            .map_err(|_| "Could not download or verify the update.")?;
        // Close admission before draining, not after observing an empty
        // queue: an already-running confirmation may still enqueue work.
        if UPDATING.swap(true, Ordering::SeqCst) {
            return Err("An update is already starting.".into());
        }
        let cat = cat.inner().clone();
        let sizes = sizes.0.clone();
        let queue = queue.inner().clone();
        let notify = app.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            let mut deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            loop {
                let left = queue.active();
                if left > 0 {
                    let _ = notify.emit("update-status", format!(
                        "Installing after {left} cleanup{} finish",
                        if left == 1 { "" } else { "s" },
                    ));
                    deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
                } else {
                    let _ = notify.emit("update-status", "Stopping background checks");
                    cat.cancel();
                    sizes.fetch_add(1, Ordering::SeqCst);
                    if let Ok(_guard) = WORK_GATE.try_write() {
                        // All in-flight confirmations have now released
                        // their read locks. Recheck with admission exclusive.
                        // Drop the writer if they enqueued a cleanup, allowing
                        // that worker to get its read lock and finish.
                        if queue.active() == 0 {
                            let _ = notify.emit("update-status", "Starting setup");
                            return update.install(bytes).map_err(|_| "Could not start setup.".to_string());
                        }
                    }
                    if std::time::Instant::now() >= deadline {
                        return Err("An archive or review is still running. Install again when it finishes.".to_string());
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
        if result.is_err() {
            UPDATING.store(false, Ordering::SeqCst);
        }
        result
    }
    #[cfg(not(windows))]
    {
        let _ = (app, cat, sizes, queue, version);
        Err("Automatic updates are available on Windows only.".into())
    }
}
