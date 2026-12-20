//! Send one reviewed file or folder to the Windows Recycle Bin (PA-8.4).
//!
//! The caller revalidates the item immediately before this call. The shell
//! API is path based, so a short window remains between that check and the
//! move; it is the same window Explorer has. Windows is asked to refuse
//! rather than delete permanently when the item cannot be recycled (too large
//! for the bin, the bin turned off, or an unsupported drive). Each call runs
//! on its own COM apartment thread.

use model::Res;
use std::path::Path;

/// What happened to the item.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// It is in the Recycle Bin and can be restored from there.
    Recycled,
    /// Windows removed it without recycling, despite being asked not to.
    Deleted,
}

#[cfg(windows)]
pub(super) fn recycle(path: &Path) -> Res<Outcome> {
    let path = path.to_owned();
    std::thread::spawn(move || shell::recycle(&path))
        .join()
        .map_err(|_| "Recycle Bin operation failed".to_string())?
}

#[cfg(not(windows))]
pub(super) fn recycle(_path: &Path) -> Res<Outcome> {
    Err("The Recycle Bin is available on Windows only".into())
}

#[cfg(windows)]
mod shell {
    use super::Outcome;
    use model::Res;
    use std::cell::Cell;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::rc::Rc;
    use windows::core::{implement, Ref, Result as WinResult, HRESULT, PCWSTR};
    use windows::Win32::Foundation::E_ABORT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
        IShellItem, SHCreateItemFromParsingName, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE,
        FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };

    #[derive(Default)]
    struct State {
        /// Windows reported it could not recycle; the delete was refused.
        refused: Cell<bool>,
        /// Set once the delete finished: whether a Recycle Bin item exists.
        recycled: Cell<Option<bool>>,
        failure: Cell<Option<HRESULT>>,
    }

    #[implement(IFileOperationProgressSink)]
    struct Sink(Rc<State>);

    impl IFileOperationProgressSink_Impl for Sink_Impl {
        fn PreDeleteItem(&self, flags: u32, _: Ref<'_, IShellItem>) -> WinResult<()> {
            // Since Windows 8 the flag says the delete will be a recycle.
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                self.0.refused.set(true);
                return Err(E_ABORT.into());
            }
            Ok(())
        }
        fn PostDeleteItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            result: HRESULT,
            created: Ref<'_, IShellItem>,
        ) -> WinResult<()> {
            if result.is_err() {
                self.0.failure.set(Some(result));
            } else {
                self.0.recycled.set(Some(created.is_some()));
            }
            Ok(())
        }
        fn StartOperations(&self) -> WinResult<()> {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> WinResult<()> {
            Ok(())
        }
        fn PreRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> WinResult<()> {
            Err(E_ABORT.into())
        }
        fn PostRenameItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<'_, IShellItem>,
        ) -> WinResult<()> {
            Ok(())
        }
        fn PreMoveItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
        ) -> WinResult<()> {
            Err(E_ABORT.into())
        }
        fn PostMoveItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<'_, IShellItem>,
        ) -> WinResult<()> {
            Ok(())
        }
        fn PreCopyItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
        ) -> WinResult<()> {
            Err(E_ABORT.into())
        }
        fn PostCopyItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<'_, IShellItem>,
        ) -> WinResult<()> {
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> WinResult<()> {
            Err(E_ABORT.into())
        }
        fn PostNewItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
            _: &PCWSTR,
            _: u32,
            _: HRESULT,
            _: Ref<'_, IShellItem>,
        ) -> WinResult<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> WinResult<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> WinResult<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> WinResult<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> WinResult<()> {
            Ok(())
        }
    }

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    fn shell_item(path: &Path) -> Res<IShellItem> {
        if !path.is_absolute() {
            return Err("Recycle Bin path must be absolute".into());
        }
        // Git relative paths use '/', which the shell parser rejects. Preserve
        // every other UTF-16 unit and never resolve links or simplify the path.
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .map(|unit| {
                if unit == b'/' as u16 {
                    b'\\' as u16
                } else {
                    unit
                }
            })
            .chain([0])
            .collect();
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }
            .map_err(|e| format!("Item unavailable: {e}"))
    }

    #[test]
    fn shell_parses_root_and_nested_reviewed_paths_without_deleting() {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let _apartment = Apartment;
        for relative in ["root.tmp", "sub dir/深い/scratch.tmp"] {
            let path = temp.path().join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "keep").unwrap();
            shell_item(&path).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), b"keep");
        }
    }

    pub(super) fn recycle(path: &Path) -> Res<Outcome> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
                .ok()
                .map_err(|e| format!("Recycle Bin unavailable: {e}"))?;
            let _apartment = Apartment;
            let operation: IFileOperation =
                CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("Recycle Bin unavailable: {e}"))?;
            operation
                .SetOperationFlags(
                    FOFX_RECYCLEONDELETE
                        | FOFX_EARLYFAILURE
                        | FOF_NOCONFIRMATION
                        | FOF_NOERRORUI
                        | FOF_SILENT,
                )
                .map_err(|e| e.to_string())?;
            let item = shell_item(path)?;
            let state = Rc::new(State::default());
            let sink: IFileOperationProgressSink = Sink(state.clone()).into();
            operation
                .DeleteItem(&item, &sink)
                .map_err(|e| e.to_string())?;
            let performed = operation.PerformOperations();
            if state.refused.get() {
                return Err(
                    "The Recycle Bin can't take this item (too large, turned off, or not available on this drive). Nothing was removed."
                        .into(),
                );
            }
            if let Some(failure) = state.failure.get() {
                return Err(format!("Windows could not recycle this item: {failure}"));
            }
            performed.map_err(|e| format!("Windows could not recycle this item: {e}"))?;
            if operation
                .GetAnyOperationsAborted()
                .map_err(|e| e.to_string())?
                .as_bool()
            {
                return Err("The Recycle Bin operation was cancelled".into());
            }
            match std::fs::symlink_metadata(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => return Err("The item is still in place after recycling".into()),
            }
            match state.recycled.get() {
                Some(true) => Ok(Outcome::Recycled),
                Some(false) => Ok(Outcome::Deleted),
                None => Err("Windows did not report what happened to this item".into()),
            }
        }
    }
}
