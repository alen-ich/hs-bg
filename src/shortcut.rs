//! The old launcher updates the client but never replaces itself or its shortcut.
use std::{
    ffi::{OsStr, OsString},
    fs, io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use winapi::{
    Class, Interface,
    shared::wtypesbase::CLSCTX_INPROC_SERVER,
    um::{
        combaseapi::{CoCreateInstance, CoInitializeEx, CoUninitialize},
        coml2api::STGM_READ,
        objbase::COINIT_APARTMENTTHREADED,
        objidl::IPersistFile,
        shobjidl_core::{IShellLinkW, ShellLink},
    },
};
use windows_sys::Win32::{Storage::FileSystem::MoveFileW, UI::Shell::*};

const OLD: &str = "HS BG Overlay.lnk";
const NEW: &str = "Rollbert.lnk";
const ICON: &[u8] = include_bytes!("../branding/rollbert/rollbert.ico");

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn read_wide(buf: &[u16]) -> OsString {
    OsString::from_wide(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

fn same_path(a: &Path, b: &Path) -> bool {
    use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
    // Shell links expand 8.3 components even when the install root uses a short name.
    fn expanded(path: &Path) -> Vec<u16> {
        use windows_sys::Win32::Storage::FileSystem::GetLongPathNameW;
        let raw = wide(path);
        if !raw.contains(&u16::from(b'~')) {
            return raw;
        }
        let mut buf = vec![0; 1024];
        let len =
            unsafe { GetLongPathNameW(raw.as_ptr(), buf.as_mut_ptr(), buf.len() as _) } as usize;
        if len == 0 || len >= buf.len() {
            return raw;
        }
        buf.truncate(len + 1);
        buf
    }
    unsafe {
        CompareStringOrdinal(expanded(a).as_ptr(), -1, expanded(b).as_ptr(), -1, 1) == CSTR_EQUAL
    }
}

fn folder(id: u32) -> Option<PathBuf> {
    let mut buf = [0; 260];
    // Ask Windows for the redirected desktop as well as the local install root.
    let hr = unsafe { SHGetFolderPathW(null_mut(), id as i32, null_mut(), 0, buf.as_mut_ptr()) };
    (hr == 0 && buf[0] != 0).then(|| PathBuf::from(read_wide(&buf)))
}

pub(crate) fn on_startup() {
    let _ = std::thread::Builder::new()
        .name("shortcut".into())
        .spawn(|| {
            let (Some(local), Ok(exe)) = (folder(CSIDL_LOCAL_APPDATA), std::env::current_exe())
            else {
                return;
            };
            let home = local.join(r"Programs\HS BG Overlay");
            if !same_path(&exe, &home.join("hs-bg-overlay.exe"))
                && !same_path(&exe, &home.join(r"GitHub\hs-bg-overlay.exe"))
            {
                return;
            }
            if let Some(desktop) = folder(CSIDL_DESKTOPDIRECTORY)
                && let Err(error) = migrate(&home, &desktop)
            {
                log_error!("Rollbert shortcut: {error}");
            }
        });
}

fn check(hr: i32) -> io::Result<()> {
    if hr < 0 {
        Err(io::Error::from_raw_os_error(hr))
    } else {
        Ok(())
    }
}

// Keep both interfaces on the initializing thread, including on early returns.
fn with_link<T>(f: impl FnOnce(&IShellLinkW, &IPersistFile) -> io::Result<T>) -> io::Result<T> {
    unsafe {
        check(CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED))?;
        let result = (|| {
            let mut ptr = null_mut();
            check(CoCreateInstance(
                &ShellLink::uuidof(),
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &IShellLinkW::uuidof(),
                &mut ptr,
            ))?;
            let link = &*ptr.cast::<IShellLinkW>();
            let mut file = null_mut();
            let result =
                check(link.QueryInterface(&IPersistFile::uuidof(), &mut file)).and_then(|_| {
                    let file = &*file.cast::<IPersistFile>();
                    let result = f(link, file);
                    file.Release();
                    result
                });
            link.Release();
            result
        })();
        CoUninitialize();
        result
    }
}

fn migrate(home: &Path, desktop: &Path) -> io::Result<bool> {
    let old = desktop.join(OLD);
    let new = desktop.join(NEW);
    if new.try_exists()? || !old.is_file() || old.is_symlink() {
        return Ok(false);
    }
    let old = wide(old);
    let new = wide(new);
    let updated = with_link(|link, file| unsafe {
        check(file.Load(old.as_ptr(), STGM_READ))?;
        let mut buf = [0; 1024];
        if link.GetPath(buf.as_mut_ptr(), buf.len() as _, null_mut(), 0) != 0 {
            return Ok(false);
        }
        let target = PathBuf::from(read_wide(&buf));
        buf.fill(0);
        check(link.GetArguments(buf.as_mut_ptr(), buf.len() as _))?;
        let args = read_wide(&buf);
        let launcher = same_path(&target, &home.join("Launcher.exe")) && args == "--run";
        let standalone =
            same_path(&target, &home.join(r"GitHub\hs-bg-overlay.exe")) && args.is_empty();
        if !launcher && !standalone {
            return Ok(false);
        }
        // Explorer may still cache the old icon at the unchanged EXE path.
        let icon = home.join("Rollbert-B2.ico");
        if !icon.try_exists()? {
            use io::Write;
            fs::File::create_new(&icon)?.write_all(ICON)?;
        }
        if fs::read(&icon)? != ICON {
            return Err(io::Error::other("Unexpected icon file"));
        }
        check(link.SetIconLocation(wide(icon).as_ptr(), 0))?;
        check(link.SetDescription(wide("Rollbert · Battlegrounds Companion").as_ptr()))?;
        check(file.Save(old.as_ptr(), 1))?;
        Ok(true)
    })?;
    if updated {
        // MoveFileW never replaces a destination created while we were saving.
        unsafe {
            if MoveFileW(old.as_ptr(), new.as_ptr()) == 0 {
                return Err(io::Error::last_os_error());
            }
            SHChangeNotify(
                SHCNE_RENAMEITEM as _,
                SHCNF_PATHW,
                old.as_ptr().cast(),
                new.as_ptr().cast(),
            );
            SHChangeNotify(
                SHCNE_UPDATEITEM as _,
                SHCNF_PATHW,
                new.as_ptr().cast(),
                null(),
            );
        }
    }
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_real_links_without_changing_update_mode_or_replacing_other_links() -> io::Result<()>
    {
        let root = std::env::temp_dir().join(format!(
            "rollbert-link-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root)?;
        let home = root.join("Установлено");
        let desktop = root.join("Desktop");
        fs::create_dir(&desktop)?;
        fs::create_dir_all(home.join("GitHub"))?;
        // Some volumes disable short names. Exercise a real alias when available.
        let mut short = [0; 1024];
        let len = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(
                wide(&home).as_ptr(),
                short.as_mut_ptr(),
                short.len() as _,
            )
        } as usize;
        if len > 0 && len < short.len() {
            let alias = PathBuf::from(read_wide(&short));
            assert!(same_path(&home, &alias));
            assert!(!same_path(&desktop, &alias));
        }
        let old = desktop.join(OLD);
        let new = desktop.join(NEW);
        assert!(!migrate(&home, &desktop)?);
        for (target, args, ours) in [
            ("unrelated.exe", "--run", false),
            ("Launcher.exe", "--other", false),
            ("Launcher.exe", "--run", true),
            (r"GitHub\hs-bg-overlay.exe", "", true),
        ] {
            let target = home.join(target);
            fs::write(&target, b"sample")?;
            with_link(|link, file| unsafe {
                check(link.SetPath(wide(&target).as_ptr()))?;
                check(link.SetArguments(wide(args).as_ptr()))?;
                check(link.SetWorkingDirectory(wide(&home).as_ptr()))?;
                check(file.Save(wide(&old).as_ptr(), 1))
            })?;
            let before = fs::read(&old)?;
            fs::write(&new, b"not ours")?;
            assert!(!migrate(&home, &desktop)?);
            assert_eq!(fs::read(&new)?, b"not ours");
            assert_eq!(fs::read(&old)?, before);
            fs::remove_file(&new)?;
            assert_eq!(
                migrate(&home, &desktop)?,
                ours,
                "target {target:?}, arguments {args:?}"
            );
            if !ours {
                assert_eq!(fs::read(&old)?, before);
                fs::remove_file(&old)?;
                continue;
            }
            assert!(!old.exists());
            assert!(!migrate(&home, &desktop)?);
            with_link(|link, file| unsafe {
                check(file.Load(wide(&new).as_ptr(), STGM_READ))?;
                let mut buf = [0; 1024];
                check(link.GetPath(buf.as_mut_ptr(), 1024, null_mut(), 0))?;
                assert!(same_path(Path::new(&read_wide(&buf)), &target));
                check(link.GetArguments(buf.as_mut_ptr(), 1024))?;
                assert_eq!(read_wide(&buf), args);
                check(link.GetWorkingDirectory(buf.as_mut_ptr(), 1024))?;
                assert!(same_path(Path::new(&read_wide(&buf)), &home));
                let mut index = -1;
                check(link.GetIconLocation(buf.as_mut_ptr(), 1024, &mut index))?;
                assert_eq!(index, 0);
                assert_eq!(fs::read(read_wide(&buf))?, ICON);
                Ok(())
            })?;
            fs::remove_file(&new)?;
        }
        fs::remove_dir_all(root)
    }
}
