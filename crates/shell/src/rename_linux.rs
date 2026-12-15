//! Remove after the first Paravent release. Move private files before the shell or greeter reads them.

use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub fn run() {
    let Some(home) = crate::settings::home() else {
        return;
    };
    for (variable, fallback, old, new) in [
        (
            "XDG_STATE_HOME",
            ".local/state",
            "shojiwm-desktop",
            "paravent",
        ),
        ("XDG_CACHE_HOME", ".cache", "shojiwm-desktop", "paravent"),
        ("XDG_CONFIG_HOME", ".config", "shojiwm-desktop", "paravent"),
        (
            "XDG_DATA_HOME",
            ".local/share",
            "shojiwm/certificates",
            "paravent/certificates",
        ),
        (
            "XDG_DATA_HOME",
            ".local/share",
            "fonts/shojiwm",
            "fonts/paravent",
        ),
    ] {
        let root = std::env::var_os(variable)
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(fallback));
        if let Err(error) = move_once(&root.join(old), &root.join(new)) {
            eprintln!("Paravent: cannot move {old} in {}: {error}", root.display());
        }
    }
}

fn move_once(old: &Path, new: &Path) -> io::Result<()> {
    match old.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => {
            result?;
        }
    }
    fs::create_dir_all(new.parent().expect("destination has a parent"))?;
    let old = CString::new(old.as_os_str().as_bytes())?;
    let new = CString::new(new.as_os_str().as_bytes())?;
    // A concurrent start must never replace a destination, even an empty directory.
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            old.as_ptr(),
            libc::AT_FDCWD,
            new.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    match error.kind() {
        io::ErrorKind::AlreadyExists | io::ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    }
}

#[test]
fn moves_user_and_greeter_data_without_replacing_existing_folders() {
    const CHILD: &str = "PARAVENT_TEST_RENAME_CHILD";
    if std::env::var_os(CHILD).is_some() {
        run();
        return;
    }
    let temp = std::env::temp_dir().join(format!("paravent-rename-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let user = temp.join("user");
    let greeter = temp.join("greeter");
    for (home, old, file) in [
        (&user, ".local/state/shojiwm-desktop", "notifications.json"),
        (&user, ".cache/shojiwm-desktop", "cache"),
        (&user, ".config/shojiwm-desktop", "old-settings"),
        (
            &user,
            ".local/share/shojiwm/certificates",
            "certificate.pem",
        ),
        (&user, ".local/share/fonts/shojiwm", "font.otf"),
        (&greeter, ".local/state/shojiwm-desktop", "last-session"),
    ] {
        fs::create_dir_all(home.join(old)).unwrap();
        fs::write(home.join(old).join(file), file).unwrap();
    }
    let user_config = user.join(".config/paravent");
    fs::create_dir(&user_config).unwrap();
    let start = |home: &Path| {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "rename_linux::moves_user_and_greeter_data_without_replacing_existing_folders"
                ])
                .env_remove("XDG_STATE_HOME")
                .env_remove("XDG_CACHE_HOME")
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("XDG_DATA_HOME")
                .env("HOME", home)
                .env(CHILD, "1")
                .status()
                .unwrap()
                .success()
        );
    };
    start(&user);
    start(&greeter);
    start(&user);
    for (home, new, file) in [
        (&user, ".local/state/paravent", "notifications.json"),
        (&user, ".cache/paravent", "cache"),
        (
            &user,
            ".local/share/paravent/certificates",
            "certificate.pem",
        ),
        (&user, ".local/share/fonts/paravent", "font.otf"),
        (&greeter, ".local/state/paravent", "last-session"),
    ] {
        assert_eq!(fs::read_to_string(home.join(new).join(file)).unwrap(), file);
    }
    assert!(!user.join(".local/state/shojiwm-desktop").exists());
    assert!(!greeter.join(".local/state/shojiwm-desktop").exists());
    assert!(user.join(".config/shojiwm-desktop/old-settings").exists());
    assert_eq!(fs::read_dir(user_config).unwrap().count(), 0);
    fs::remove_dir_all(temp).unwrap();
}
