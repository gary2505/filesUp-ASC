use std::{fs, io, path::Path};
use windows::{
    core::HSTRING,
    Win32::{
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{
            FileOperation, IFileOperation, IFileOperationProgressSink, IShellItem,
            SHCreateItemFromParsingName, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_NOERRORUI,
            FOF_NO_CONNECTED_ELEMENTS, FOF_SILENT,
        },
    },
};

pub(super) struct RecycleApartment;

impl RecycleApartment {
    pub fn open() -> windows::core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}

impl Drop for RecycleApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

impl RecycleApartment {
    pub fn recycle(&self, path: &Path) -> Result<(), String> {
        // Use an absolute shell path and explicitly require recycling. No follow-up
        // permanent delete, undo fallback or connected-file deletion is attempted.
        let text = path.to_str().ok_or("Windows cannot display this path.")?;
        let shell_path = HSTRING::from(text.strip_prefix(r"\\?\").unwrap_or(text));
        unsafe {
            let operation: IFileOperation =
                CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)
                    .map_err(|error| error.to_string())?;
            let item: IShellItem = SHCreateItemFromParsingName(&shell_path, None)
                .map_err(|error| error.to_string())?;
            operation
                .SetOperationFlags(
                    FOFX_RECYCLEONDELETE
                        | FOF_NO_CONNECTED_ELEMENTS
                        | FOF_NOERRORUI
                        | FOFX_EARLYFAILURE
                        | FOF_SILENT,
                )
                .map_err(|error| error.to_string())?;
            operation
                .DeleteItem(&item, None::<&IFileOperationProgressSink>)
                .map_err(|error| error.to_string())?;
            let attempted = operation.PerformOperations();
            let aborted = operation.GetAnyOperationsAborted();
            attempted.map_err(|error| error.to_string())?;
            if aborted.map_err(|error| error.to_string())?.as_bool() {
                return Err("Windows could not move the file to the Recycle Bin.".into());
            }
        }
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err("Windows did not confirm that the file was moved.".into()),
        }
    }
}
