//! The apps of the Start menu: its shortcuts, the user's and everybody's, and what the shell
//! lists from the Store. A Store app is started by its id there, and has a manifest that
//! tells its program.

use std::path::{Path, PathBuf};
use std::{fs, ptr, thread};

use anyhow::{Result, anyhow};
use windows::Win32::Storage::Packaging::Appx::{
    GetPackagePathByFullName, GetPackagesByPackageFamily,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, FOLDERID_CommonPrograms, FOLDERID_Programs,
    IEnumShellItems, IShellItem, IShellLinkW, KF_FLAG_DEFAULT, KF_FLAG_DONT_VERIFY,
    SHCreateItemFromParsingName, SHGetKnownFolderItem, SHGetKnownFolderPath, SIGDN,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface, PWSTR};

use super::start;
use crate::platform::apps::{App, Place, file_name, files};
use crate::platform::start_menu;

/// What `start` takes: a shortcut, or an app's place among those of the shell.
pub type Start = String;

pub fn listed_apps() -> Result<Vec<App>> {
    in_shell(|| -> Result<Vec<App>> {
        let folders = [&FOLDERID_Programs, &FOLDERID_CommonPrograms];
        let folders = folders.into_iter().filter_map(|id| folder(id).ok());
        let mut apps: Vec<App> = folders
            .flat_map(|folder| files(&folder))
            .filter_map(|file| shortcut(&file))
            .collect();
        let store = from_store();
        if apps.is_empty() {
            return Ok(store?);
        }
        apps.extend(store.unwrap_or_default());
        Ok(apps)
    })?
}

pub fn launch(app: &App, by_key: bool) -> Result<()> {
    start(&app.start, by_key)
}

/// Does something in a thread of its own, set up as the shell's objects ask for.
pub(super) fn in_shell<T: Send>(work: impl FnOnce() -> T + Send) -> Result<T> {
    let work = || {
        // SAFETY: the thread is new and ends right after, and `work` keeps no object.
        let begun = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let done = work();
        if begun.is_ok() {
            // SAFETY: it belongs to the call above.
            unsafe { CoUninitialize() };
        }
        done
    };
    let done = thread::scope(|scope| scope.spawn(work).join());
    done.map_err(|_| anyhow!("Windows failed to do that"))
}

fn folder(id: &GUID) -> windows::core::Result<PathBuf> {
    // SAFETY: a plain query, which hands over a string.
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map(|path| taken(path).into()) }
}

fn shortcut(file: &Path) -> Option<App> {
    let is_link = file.extension()?.eq_ignore_ascii_case("lnk");
    let (target, arguments) = is_link.then(|| leads_to(file).ok())??;
    if !start_menu::starts_something(&target, &arguments) {
        return None;
    }
    let written = file.file_stem()?.to_string_lossy().into_owned();
    // This one tells no program, as it leads to a folder of the shell.
    let is_explorer = target.is_empty() && written == "File Explorer";
    let known = match is_explorer {
        true => Some(("explorer.exe".into(), Place::default())),
        false => start_menu::program(&target, &arguments),
    };
    let (program, place) = known.unzip();
    let path = HSTRING::from(file);
    // SAFETY: a plain COM call with a path that ends with a zero.
    let item = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&path, None) };
    // The name in the user's language, which is not that of the file.
    let shown = item.and_then(|item| name(&item, SIGDN_NORMALDISPLAY));
    Some(App {
        name: shown.unwrap_or(written),
        program,
        place: place.unwrap_or_default(),
        has_arguments: !arguments.trim().is_empty(),
        start: file.to_string_lossy().into_owned(),
        ..App::default()
    })
}

/// The file that a shortcut starts, and with what arguments.
fn leads_to(file: &Path) -> windows::core::Result<(String, String)> {
    /// As many characters as a command line can have.
    const LONGEST: usize = 32_768;
    let (mut target, mut arguments) = ([0; 1024], vec![0; LONGEST]);
    // SAFETY: plain COM calls. The buffers come with their lengths, and nobody asks
    // for more about the file.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let path = HSTRING::from(file);
        link.cast::<IPersistFile>()?.Load(&path, STGM_READ)?;
        link.GetPath(&mut target, ptr::null_mut(), 0)?;
        link.GetArguments(&mut arguments)?;
    }
    Ok((text(&target), text(&arguments)))
}

fn from_store() -> windows::core::Result<Vec<App>> {
    let mut apps = Vec::new();
    // SAFETY: plain COM calls. The last item is followed by none.
    unsafe {
        let folder: IShellItem =
            SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DONT_VERIFY, None)?;
        let all: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            all.Next(&mut next, None)?;
            let [Some(item)] = next else {
                return Ok(apps);
            };
            apps.extend(store_app(&item));
        }
    }
}

/// `None` for those with a shortcut, whose id has no package.
fn store_app(item: &IShellItem) -> Option<App> {
    let id = name(item, SIGDN_PARENTRELATIVEPARSING).ok()?;
    let (family, app) = id.split_once('!')?;
    let program = package(family).and_then(|folder| {
        let manifest = fs::read_to_string(folder.join("AppxManifest.xml")).ok()?;
        Some(folder.join(start_menu::executable(&manifest, app)?))
    });
    Some(App {
        name: name(item, SIGDN_NORMALDISPLAY).ok()?,
        program: program
            .as_ref()
            .map(|file| file_name(&file.to_string_lossy()).to_owned()),
        place: program.map(Place::File).unwrap_or_default(),
        start: format!(r"shell:AppsFolder\{id}"),
        ..App::default()
    })
}

/// The folder of a package.
fn package(family: &str) -> Option<PathBuf> {
    let family = HSTRING::from(family);
    let (mut count, mut length) = (0, 0);
    // SAFETY: the first call only tells how much room the second one needs, which gets
    // just that. The names it gives lie in `all`, which outlives them.
    unsafe {
        let _ = GetPackagesByPackageFamily(&family, &mut count, None, &mut length, None);
        let mut names = vec![PWSTR::null(); count as usize];
        let mut all = vec![0; length as usize];
        let (into, room) = (names.as_mut_ptr(), PWSTR(all.as_mut_ptr()));
        let found =
            GetPackagesByPackageFamily(&family, &mut count, Some(into), &mut length, Some(room));
        let name = *names.first().filter(|_| found.is_ok() && count > 0)?;
        let mut path = [0; 1024];
        let mut length = path.len() as u32;
        let found = GetPackagePathByFullName(name, &mut length, Some(PWSTR(path.as_mut_ptr())));
        found.is_ok().then(|| text(&path).into())
    }
}

fn name(item: &IShellItem, kind: SIGDN) -> windows::core::Result<String> {
    // SAFETY: a plain COM call, which hands over a string.
    unsafe { item.GetDisplayName(kind).map(|name| taken(name)) }
}

/// Reads a string that Windows handed over, and frees it.
///
/// # Safety
/// It ends with a zero, comes from COM's memory, and nobody else uses it.
unsafe fn taken(text: PWSTR) -> String {
    // SAFETY: as above.
    unsafe {
        let read = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.as_ptr().cast()));
        read
    }
}

/// What a buffer holds, up to the zero at its end.
fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&buffer[..end.unwrap_or(buffer.len())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::installed_apps;

    /// Reads the Start menu of this computer, and prints only how much there is.
    #[test]
    fn lists_the_apps_of_the_start_menu() {
        let listed = listed_apps().unwrap();
        let known = listed.iter().filter(|app| app.program.is_some()).count();
        let store = |app: &&App| app.start.starts_with("shell:");
        let store = listed.iter().filter(store).count();
        println!(
            "{} apps, {store} of them from the Store, and the programs of {known}",
            listed.len()
        );
        assert!(known > 0);
        for app in &listed {
            assert!(!app.name.is_empty() && !app.start.is_empty());
            let program = app.program.as_deref().unwrap_or_default();
            assert!(
                !program.contains(['\\', '/', '\0']),
                "a path and not a name"
            );
        }
        let shown = installed_apps().unwrap();
        println!("{} in the list", shown.len());
        assert!(!shown.is_empty() && shown.len() <= listed.len());
    }
}
