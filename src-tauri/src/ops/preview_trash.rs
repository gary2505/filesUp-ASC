use std::{
    io,
    path::{Path, PathBuf},
};

const REDO_FILE_CHANGED: &str = "preview_redo_file_changed";

pub(crate) fn preview_volume_available(path: &Path) -> bool {
    path.ancestors().last().is_some_and(Path::exists)
}

fn verify_redo_file(path: &Path, expected: &str) -> Result<(), String> {
    match preview_file_identity(path) {
        Ok(identity) if identity == expected => Ok(()),
        Ok(_) => Err(REDO_FILE_CHANGED.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound && preview_volume_available(path) => {
            Err(REDO_FILE_CHANGED.into())
        }
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(windows)]
pub(crate) fn preview_file_identity(path: &Path) -> io::Result<String> {
    use std::{
        fs::OpenOptions,
        mem::size_of,
        os::windows::{
            fs::{MetadataExt, OpenOptionsExt},
            io::AsRawHandle,
        },
    };
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            FileIdInfo, GetFileInformationByHandleEx, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO,
            FILE_READ_ATTRIBUTES,
        },
    };

    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let mut info = FILE_ID_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileIdInfo,
            (&mut info as *mut FILE_ID_INFO).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    }
    .map_err(|error| io::Error::other(error.to_string()))?;
    if info.FileId.Identifier == [0; 16] {
        return Err(io::Error::other(
            "The volume did not provide a file identifier.",
        ));
    }
    let metadata = file.metadata()?;
    Ok(format!(
        "windows:{}:{}:{}:{}:{}",
        info.VolumeSerialNumber,
        hex::encode(info.FileId.Identifier),
        metadata.creation_time(),
        metadata.last_write_time(),
        metadata.file_size()
    ))
}

#[cfg(unix)]
pub(crate) fn preview_file_identity(path: &Path) -> io::Result<String> {
    use std::os::unix::fs::MetadataExt;

    let metadata = path.symlink_metadata()?;
    Ok(format!(
        "unix:{}:{}:{}:{}:{}",
        metadata.dev(),
        metadata.ino(),
        metadata.ctime(),
        metadata.ctime_nsec(),
        metadata.size()
    ))
}

#[tauri::command]
pub async fn recycle_preview_file(
    path: String,
    expected_identity: Option<String>,
) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err("Expected an absolute file path.".into());
        }
        if let Some(expected) = expected_identity.as_deref() {
            verify_redo_file(&path, expected)?;
        }
        let file_type = path
            .symlink_metadata()
            .map_err(|error| error.to_string())?
            .file_type();
        if !file_type.is_file() && !file_type.is_symlink() {
            return Err("Expected a file.".into());
        }
        recycle_file(&path, expected_identity)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(not(windows))]
fn recycle_file(path: &Path, _expected_identity: Option<String>) -> Result<Option<String>, String> {
    trash::delete(path).map_err(|error| error.to_string())?;
    Ok(None)
}

#[cfg(windows)]
use windows_recycle::recycle_file;

#[cfg(windows)]
mod windows_recycle {
    use super::verify_redo_file;
    use std::{
        path::Path,
        sync::{Arc, Mutex},
    };
    use windows::{
        core::{implement, Ref, Result, HRESULT, HSTRING, PCWSTR},
        Win32::{
            Foundation::{E_ABORT, RPC_E_CHANGED_MODE},
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
                COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            },
            UI::Shell::{
                FileOperation, IFileOperation, IFileOperationProgressSink,
                IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
                FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NO_UI, SIGDN,
                SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
            },
        },
    };

    struct ComApartment(bool);

    impl Drop for ComApartment {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    #[implement(IFileOperationProgressSink)]
    struct RecycleSink {
        outcome: Arc<Mutex<RecycleOutcome>>,
        expected_identity: Option<String>,
    }

    #[derive(Default)]
    struct RecycleOutcome {
        trash_id: Option<String>,
        identity_error: Option<String>,
    }

    fn display_name(item: &IShellItem, format: SIGDN) -> Result<String> {
        let name = unsafe { item.GetDisplayName(format)? };
        let text = unsafe { name.to_string() };
        unsafe { CoTaskMemFree(Some(name.0.cast())) };
        text.map_err(|_| E_ABORT.into())
    }

    impl IFileOperationProgressSink_Impl for RecycleSink_Impl {
        fn PreDeleteItem(&self, flags: u32, item: Ref<'_, IShellItem>) -> Result<()> {
            // Cancel if the Shell would permanently delete the item.
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                return Err(E_ABORT.into());
            }
            if let Some(expected) = self.expected_identity.as_deref() {
                let path = display_name(item.as_ref().ok_or(E_ABORT)?, SIGDN_FILESYSPATH)?;
                if let Err(error) = verify_redo_file(Path::new(&path), expected) {
                    self.outcome.lock().map_err(|_| E_ABORT)?.identity_error = Some(error);
                    return Err(E_ABORT.into());
                }
            }
            Ok(())
        }

        fn PostDeleteItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            result: HRESULT,
            recycled: Ref<'_, IShellItem>,
        ) -> Result<()> {
            result.ok()?;
            let item = recycled.as_ref().ok_or(E_ABORT)?;
            let id = display_name(item, SIGDN_DESKTOPABSOLUTEPARSING)?;
            self.outcome.lock().map_err(|_| E_ABORT)?.trash_id = Some(id);
            Ok(())
        }

        fn StartOperations(&self) -> Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> Result<()> {
            Ok(())
        }
        fn PreRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn PostRenameItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<'_, IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreMoveItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Ok(())
        }
        fn PostMoveItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<'_, IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreCopyItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Ok(())
        }
        fn PostCopyItem(
            &self,
            _: u32,
            _: Ref<'_, IShellItem>,
            _: Ref<'_, IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<'_, IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> Result<()> {
            Ok(())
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
        ) -> Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> Result<()> {
            Ok(())
        }
    }

    pub(super) fn recycle_file(
        path: &Path,
        expected_identity: Option<String>,
    ) -> std::result::Result<Option<String>, String> {
        let outcome = Arc::new(Mutex::new(RecycleOutcome::default()));
        let result = (|| -> Result<()> {
            let initialized =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            if initialized != RPC_E_CHANGED_MODE {
                initialized.ok()?;
            }
            let _apartment = ComApartment(initialized.is_ok());

            let sink: IFileOperationProgressSink = RecycleSink {
                outcome: outcome.clone(),
                expected_identity,
            }
            .into();
            let shell_path = HSTRING::from(path.as_os_str());
            unsafe {
                let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                operation.SetOperationFlags(
                    FOF_NO_UI | FOF_ALLOWUNDO | FOFX_EARLYFAILURE | FOFX_RECYCLEONDELETE,
                )?;
                let item: IShellItem =
                    SHCreateItemFromParsingName(PCWSTR(shell_path.as_ptr()), None)?;
                operation.DeleteItem(&item, &sink)?;
                operation.PerformOperations()?;
                if operation.GetAnyOperationsAborted()?.as_bool() {
                    return Err(E_ABORT.into());
                }
            }
            Ok(())
        })();
        let mut outcome = outcome.lock().map_err(|error| error.to_string())?;
        if let Some(error) = outcome.identity_error.take() {
            return Err(error);
        }
        match result {
            Ok(()) => outcome
                .trash_id
                .take()
                .map(Some)
                .ok_or_else(|| "Windows did not report a Recycle Bin item.".into()),
            Err(error) if error.code() == E_ABORT => {
                Err("The image could not be moved to the Recycle Bin.".into())
            }
            Err(error) => Err(error.to_string()),
        }
    }
}
