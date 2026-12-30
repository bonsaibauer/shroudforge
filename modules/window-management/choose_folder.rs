use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FOS_FILEMUSTEXIST, FOS_OVERWRITEPROMPT,
    FileOpenDialog, FileSaveDialog, IFileDialog, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::core::PCWSTR;

pub fn choose_folder(title: &str) -> Result<Option<PathBuf>, String> {
    choose_folder_from(title, None)
}

pub fn choose_folder_from(
    title: &str,
    initial_folder: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    choose_path(title, initial_folder, true, None, false)
}

pub fn choose_file(title: &str, file_name: Option<&str>, save: bool) -> Result<Option<PathBuf>, String> {
    choose_path(title, None, false, file_name, save)
}

fn choose_path(title: &str, initial_folder: Option<&Path>, folders: bool, file_name: Option<&str>, save: bool) -> Result<Option<PathBuf>, String> {
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    initialized
        .ok()
        .map_err(|error| format!("could not initialize the Windows folder picker: {error}"))?;
    struct ComUninitialize;
    impl Drop for ComUninitialize {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    let _com = ComUninitialize;

    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let dialog = unsafe {
        CoCreateInstance::<_, IFileDialog>(if save { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_INPROC_SERVER)
    }
    .map_err(|error| format!("could not open the Windows folder picker: {error}"))?;
    unsafe {
        dialog
            .SetTitle(PCWSTR(title.as_ptr()))
            .and_then(|()| dialog.SetOptions(FOS_FORCEFILESYSTEM | if folders { FOS_PICKFOLDERS } else if save { FOS_OVERWRITEPROMPT } else { FOS_FILEMUSTEXIST }))
            .map_err(|error| format!("could not configure the Windows folder picker: {error}"))?;
    }
    if let Some(name) = file_name {
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe { dialog.SetFileName(PCWSTR(name.as_ptr())) }.map_err(|error| error.to_string())?;
    }
    if let Some(path) = initial_folder.filter(|path| path.is_dir()) {
        use std::os::windows::ffi::OsStrExt;

        let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        if let Ok(folder) = unsafe {
            SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(path.as_ptr()), None)
        } {
            let _ = unsafe { dialog.SetDefaultFolder(&folder) };
        }
    }
    if unsafe { dialog.Show(None) }.is_err() {
        return Ok(None);
    }
    let selected = unsafe { dialog.GetResult() }
        .map_err(|error| format!("could not read the selected folder: {error}"))?;
    let display_name = unsafe { selected.GetDisplayName(SIGDN_FILESYSPATH) }
        .map_err(|error| format!("could not read the selected folder: {error}"))?;
    let path_string: Result<String, std::string::FromUtf16Error> =
        unsafe { display_name.to_string() };
    unsafe { CoTaskMemFree(Some(display_name.0.cast())) };
    let path = PathBuf::from(path_string.map_err(|error| error.to_string())?);
    if folders && !path.is_dir() || !folders && !save && !path.is_file() {
        return Err("select an existing file or folder".into());
    }
    Ok(Some(path))
}
