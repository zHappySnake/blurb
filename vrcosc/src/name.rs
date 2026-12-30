//! The app's name, and showing it in installs from when the app was called vrcosc.
//!
//! An update only replaces the program, so those keep its file name and their settings folder.
//! That way shortcuts, pins and people's own scripts still work.

use std::path::{Path, PathBuf};

pub const NAME: &str = "Blurb";
const ID: &str = "blurb";
const OLD_ID: &str = "vrcosc";

/// Whether this program is from an install by the old name.
fn old_install() -> bool {
    std::env::current_exe().is_ok_and(|exe| has_old_name(&exe))
}

fn has_old_name(exe: &Path) -> bool {
    exe.file_stem().is_some_and(|n| n == OLD_ID)
}

/// Has to match the name of the `.desktop` file, or Linux desktops show the window without its icon and pin.
pub fn app_id() -> &'static str {
    if old_install() { OLD_ID } else { ID }
}

/// Where messages, settings and custom extensions are.
pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| config_dir_in(&d))
}

fn config_dir_in(base: &Path) -> PathBuf {
    let (new, old) = (base.join(ID), base.join(OLD_ID));
    if !new.exists() && old.exists() { old } else { new }
}

/// Show the new name in the app menu and the list of installed apps. If that fails, the next start tries again.
pub fn update_install() {
    #[cfg(any(windows, all(unix, not(target_os = "macos"))))]
    if old_install()
        && let Err(e) = std::env::current_exe().and_then(|exe| platform::update_install(&exe))
    {
        eprintln!("can't show the new name everywhere: {e}");
    }
}

#[cfg(windows)]
pub use platform::uninstall;

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use super::*;
    use std::io;

    pub fn update_install(exe: &Path) -> io::Result<()> {
        let Some(data) = dirs::data_dir() else { return Ok(()) };
        update_entry(&data.join("applications/vrcosc.desktop"), &data.join("icons/hicolor/256x256/apps"), exe)
    }

    pub(super) fn update_entry(entry: &Path, icons: &Path, exe: &Path) -> io::Result<()> {
        let text = match std::fs::read_to_string(entry) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            text => text?,
        };
        let ours = format!("Exec=\"{}\"", exe.display());
        let has_icon = text.lines().any(|l| l.starts_with("Icon="));
        if !text.lines().any(|l| l == ours) || has_icon && !text.lines().any(|l| l == "Name=vrcosc") {
            return Ok(());
        }
        let mut lines: Vec<_> = text.lines().map(|l| if l == "Name=vrcosc" { "Name=Blurb" } else { l }).collect();
        if !has_icon {
            std::fs::create_dir_all(icons)?;
            std::fs::write(icons.join("vrcosc.png"), include_bytes!("../../packaging/icons/png/linux/icon-256.png"))?;
            // Desktops with a cache of the icons only look for new ones if this folder is newer than it.
            if let Some(theme) = icons.ancestors().find(|d| d.ends_with("hicolor")) {
                std::fs::File::open(theme)?.set_modified(std::time::SystemTime::now())?;
            }
            let after = lines.iter().position(|&l| l == ours).map_or(lines.len(), |i| i + 1);
            lines.insert(after, "Icon=vrcosc");
        }
        let new = entry.with_extension("desktop.new");
        std::fs::write(&new, lines.iter().map(|l| format!("{l}\n")).collect::<String>())?;
        std::fs::rename(&new, entry)
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::io;
    use std::process::Command;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

    /// As in `packaging/windows/install.nsi`.
    const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\vrcosc";

    /// The entry in the list of installed apps, if it's for this program.
    fn entry(exe: &Path) -> io::Result<Option<RegKey>> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(UNINSTALL_KEY, KEY_READ | KEY_WRITE);
        let key = match key {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            key => key?,
        };
        let folder: String = key.get_value("InstallLocation")?;
        Ok((exe.parent() == Some(Path::new(&folder))).then_some(key))
    }

    fn rename_shortcuts(from: &str, to: &str) -> io::Result<()> {
        let menu = dirs::config_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs"));
        for folder in [menu, dirs::desktop_dir()].into_iter().flatten() {
            let (from, to) = (folder.join(from), folder.join(to));
            if from.exists() && !to.exists() {
                std::fs::rename(from, to)?;
            }
        }
        Ok(())
    }

    pub fn update_install(exe: &Path) -> io::Result<()> {
        let Some(key) = entry(exe)? else { return Ok(()) };
        if key.get_value::<String, _>("DisplayName")? == NAME {
            return Ok(());
        }
        rename_shortcuts("vrcosc.lnk", "Blurb.lnk")?;
        // The old uninstaller is still there and only knows the old shortcuts.
        let command = format!("\"{}\" --uninstall", exe.display());
        key.set_value("UninstallString", &command)?;
        key.set_value("QuietUninstallString", &format!("{command} /S"))?;
        // Last, as this is what says it's done.
        key.set_value("DisplayName", &NAME)
    }

    /// Put the old names back for the old uninstaller and start it. If it's cancelled, the next start of the
    /// app shows the new name again.
    pub fn uninstall(silent: bool) -> io::Result<()> {
        let exe = std::env::current_exe()?;
        if let Some(key) = entry(&exe)? {
            key.set_value("DisplayName", &OLD_ID)?;
            rename_shortcuts("Blurb.lnk", "vrcosc.lnk")?;
        }
        Command::new(exe.with_file_name("uninstall.exe")).args(silent.then_some("/S")).spawn().map(drop)
    }
}

/// Give the macOS app its new name. Only on the way out, as macOS looks things up by a running app's path.
#[cfg(target_os = "macos")]
pub fn rename_app(app: &Path) -> std::io::Result<()> {
    let new = app.with_file_name("Blurb.app");
    if app.file_name().is_some_and(|n| n == "VRCOSC.app") && !new.exists() {
        std::fs::rename(app, new)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("blurb-name-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keeps_using_the_old_settings_folder() {
        let dir = temp("config");
        assert_eq!(config_dir_in(&dir), dir.join("blurb"));
        std::fs::create_dir(dir.join("vrcosc")).unwrap();
        assert_eq!(config_dir_in(&dir), dir.join("vrcosc"));
        std::fs::create_dir(dir.join("blurb")).unwrap();
        assert_eq!(config_dir_in(&dir), dir.join("blurb"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn knows_old_installs() {
        assert!(has_old_name(Path::new("/x/vrcosc")) && has_old_name(Path::new("/x/vrcosc.exe")));
        assert!(!has_old_name(Path::new("/x/blurb")) && !has_old_name(Path::new("/vrcosc/my chatbox.exe")));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn renames_the_menu_entry() {
        let dir = temp("entry");
        let (icons, entry, exe) = (dir.join("icons/hicolor/256x256/apps"), dir.join("vrcosc.desktop"), Path::new("/home/me/.local/bin/vrcosc"));
        platform::update_entry(&entry, &icons, exe).unwrap();
        assert!(!entry.exists());

        let old = "[Desktop Entry]\nName=vrcosc\nExec=\"/home/me/.local/bin/vrcosc\"\nStartupWMClass=vrcosc\n";
        std::fs::write(&entry, old).unwrap();
        // Not for a copy somewhere else.
        platform::update_entry(&entry, &icons, Path::new("/tmp/vrcosc")).unwrap();
        assert_eq!(std::fs::read_to_string(&entry).unwrap(), old);
        let new = old.replace("Name=vrcosc", "Name=Blurb").replace("StartupWM", "Icon=vrcosc\nStartupWM");
        for _ in 0..2 {
            platform::update_entry(&entry, &icons, exe).unwrap();
            assert_eq!(std::fs::read_to_string(&entry).unwrap(), new);
            assert!(icons.join("vrcosc.png").exists());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn renames_the_app() {
        let dir = temp("app");
        for (from, to) in [("VRCOSC.app", "Blurb.app"), ("My chatbox.app", "My chatbox.app")] {
            std::fs::create_dir(dir.join(from)).unwrap();
            rename_app(&dir.join(from)).unwrap();
            assert!(dir.join(to).exists());
        }
        assert!(!dir.join("VRCOSC.app").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
