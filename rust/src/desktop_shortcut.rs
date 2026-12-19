//! Per-user desktop integration for package hooks, outside the UI startup path.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const LAUNCHER: &str = "/usr/share/applications/sidera.desktop";
const MARKER: &str = "X-Sidera-Desktop-Shortcut=true";
const AUTO_EXEC: &str = "/usr/bin/env SIDERA_BACKEND=auto /usr/bin/sidera";

pub fn run() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(2).collect();
    let action = match args.as_slice() {
        [v] if v == "install" => "install",
        [v] if v == "remove" => "remove",
        _ => return ExitCode::FAILURE,
    };
    let result = if unsafe { libc::geteuid() } == 0 {
        as_desktop_user(action)
    } else {
        update_user(action)
    };
    if let Err(err) = result {
        eprintln!("Sidera 桌面快捷方式更新失败：{err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

// A package manager runs as root. Only read the user's XDG settings and
// desktop files after dropping privileges. Never guess from /home/* or HOME.
fn as_desktop_user(action: &str) -> io::Result<()> {
    let uid = ["SUDO_UID", "PKEXEC_UID"]
        .iter()
        .filter_map(|key| std::env::var(key).ok())
        .chain(fs::read_to_string("/proc/self/loginuid").ok())
        .filter_map(|v| v.trim().parse::<u32>().ok())
        .find(|id| *id != 0 && *id != u32::MAX);
    let Some(uid) = uid.or_else(single_session_user) else {
        return Ok(());
    };
    let account = Command::new("/usr/bin/getent")
        .arg("passwd")
        .arg(uid.to_string())
        .output()?;
    let record = String::from_utf8_lossy(&account.stdout);
    let fields: Vec<_> = record.trim_end().split(':').collect();
    let [user, _, id, group, _, home, _] = fields.as_slice() else {
        return Ok(());
    };
    let Ok(gid) = group.parse::<u32>() else {
        return Ok(());
    };
    if id.parse::<u32>() != Ok(uid) || !Path::new(home).is_absolute() || *home == "/" {
        return Ok(());
    }
    let runtime = format!("/run/user/{uid}");
    let status = Command::new(std::env::current_exe()?)
        .args(["--desktop-shortcut", action])
        .gid(gid)
        .uid(uid)
        .current_dir("/")
        .env_clear()
        .env("HOME", home)
        .env("USER", user)
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={runtime}/bus"))
        .status()?;
    if !status.success() {
        return Err(io::Error::other("无法更新用户桌面"));
    }
    Ok(())
}

// Software centres may delegate to a service without a login UID. Never pick
// an arbitrary desktop if several accounts have sessions.
fn single_session_user() -> Option<u32> {
    let mut users = fs::read_dir("/run/user").ok()?.flatten().filter_map(|entry| {
        let uid = entry.file_name().to_str()?.parse::<u32>().ok()?;
        ((1000..65534).contains(&uid) && entry.path().join("bus").exists()).then_some(uid)
    });
    let uid = users.next()?;
    users.next().is_none().then_some(uid)
}

fn desktop_dir() -> Option<PathBuf> {
    let home = dirs::home_dir()?.canonicalize().ok()?;
    let config = dirs::config_dir()?;
    let dir = dirs::desktop_dir()
        .or_else(|| {
            // dirs returns None for an explicitly disabled XDG_DESKTOP_DIR="$HOME/".
            if fs::read_to_string(config.join("user-dirs.dirs"))
                .ok()
                .is_some_and(|s| {
                    s.lines().any(|l| {
                        l.split_once('=')
                            .is_some_and(|(k, _)| k.trim() == "XDG_DESKTOP_DIR")
                    })
                })
            {
                return None;
            }
            ["Desktop", "桌面"]
                .iter()
                .map(|d| home.join(d))
                .find(|p| p.is_dir())
        })?
        .canonicalize()
        .ok()?;
    let meta = dir.metadata().ok()?;
    let excluded = [
        home,
        config.join("autostart"),
        dirs::data_dir()?.join("applications"),
    ];
    (meta.is_dir()
        && meta.uid() == unsafe { libc::geteuid() }
        && meta.mode() & 0o002 == 0
        && dir.parent().is_some()
        && !excluded
            .iter()
            .any(|p| p.canonicalize().ok().as_ref() == Some(&dir)))
    .then_some(dir)
}

// Recognise complete launcher commands, never a substring of another program's
// arguments. No shell evaluation, PATH search or execution of desktop content.
fn is_launcher(command: &str) -> bool {
    let words: Vec<_> = command
        .split_ascii_whitespace()
        .map(|word| {
            word.strip_prefix('"')
                .and_then(|w| w.strip_suffix('"'))
                .unwrap_or(word)
        })
        .collect();
    let mut args = words.as_slice();
    if let ["env" | "/usr/bin/env" | "/bin/env", rest @ ..] = args {
        args = rest.strip_prefix(&["--"]).unwrap_or(rest);
        args = match args {
            ["SIDERA_BACKEND=auto"
            | "SIDERA_BACKEND=gnome"
            | "SIDERA_BACKEND=x11"
            | "SIDERA_BACKEND=wayland", rest @ ..] => rest,
            // Older X11 launchers predate SIDERA_BACKEND.
            ["-u", "WAYLAND_DISPLAY", "XDG_SESSION_TYPE=x11", rest @ ..] => rest,
            _ => args,
        };
    }
    let ["sidera" | "/usr/bin/sidera" | "/bin/sidera", tail @ ..] = args else {
        return false;
    };
    matches!(tail, [] | ["%f" | "%F" | "%u" | "%U"])
}

// Some desktops make a link to the application menu rather than a copy.
// Only unlink known menu links. Never open arbitrary symlinks or special files.
fn launcher_text(path: &Path) -> Option<String> {
    let path = if path.is_symlink() {
        let target = path.canonicalize().ok()?;
        if !matches!(
            target.to_str()?,
            LAUNCHER
                | "/usr/share/applications/sidera-gnome.desktop"
                | "/usr/share/applications/sidera-compat.desktop"
        ) {
            return None;
        }
        target
    } else {
        path.to_owned()
    };
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let meta = f.metadata().ok()?;
    if !meta.is_file() || meta.len() > 65536 {
        return None;
    }
    let mut text = String::new();
    f.take(65537).read_to_string(&mut text).ok()?;
    (text.len() <= 65536).then_some(text)
}

fn matches_entry(text: &str, removing: bool) -> bool {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    if lines.next() != Some("[Desktop Entry]") {
        return false;
    }
    let (mut kind, mut exec, mut managed) = (None, None, false);
    for line in lines.take_while(|l| !l.starts_with('[')) {
        if line == MARKER {
            managed = true;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Type" if kind.is_none() => kind = Some(value.trim()),
            "Exec" if exec.is_none() => exec = Some(value.trim()),
            "Type" | "Exec" => return false,
            _ => {}
        }
    }
    kind == Some("Application")
        && exec.is_some_and(is_launcher)
        && (!removing || (managed && exec == Some(AUTO_EXEC)))
}

fn install(dir: &Path, template: &str) -> io::Result<PathBuf> {
    // Use the current package's versioned icon. Keep the desktop name English
    // even if the menu gains translated names or additional actions.
    let icon = template
        .lines()
        .find_map(|line| line.strip_prefix("Icon="))
        .filter(|icon| !icon.is_empty() && matches_entry(template, false))
        .ok_or_else(|| io::Error::other("无效的应用菜单入口"))?;
    let content = format!("[Desktop Entry]\nType=Application\nName=Sidera\nExec={AUTO_EXEC}\nIcon={icon}\nTerminal=false\n{MARKER}\n");
    // Publish a complete executable copy before deleting any previous launcher.
    // Keep unrelated name collisions, including broken symlinks, intact.
    let tmp = dir.join(format!(".sidera-{}.tmp", std::process::id()));
    let mut file = File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(content.as_bytes())?;
        file.set_permissions(fs::Permissions::from_mode(0o755))?;
        file.sync_all()?;
        for i in 1..=100 {
            let path = if i == 1 {
                dir.join("Sidera.desktop")
            } else {
                dir.join(format!("Sidera-{i}.desktop"))
            };
            match fs::symlink_metadata(&path) {
                Ok(_) if launcher_text(&path).is_some_and(|s| matches_entry(&s, false)) => {}
                Ok(_) => continue,
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
            fs::rename(&tmp, &path)?;
            return Ok(path);
        }
        Err(io::Error::other("没有可用的快捷方式文件名"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

// Run only after dropping package-manager privileges. The Shell imports the
// user's copy, not the scripts replaced under /usr/share by a package upgrade.
fn refresh_gnome_extension() {
    let Some(data) = dirs::data_dir() else { return };
    if !data.join("gnome-shell/extensions/sidera-native@sidera.local/metadata.json").is_file() {
        return;
    }
    match Command::new("/usr/bin/sidera-gnome-install")
        .arg("--update-existing")
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("Sidera 的 GNOME 扩展更新失败（{status}）"),
        Err(err) => eprintln!("无法启动 Sidera 的 GNOME 扩展安装器：{err}"),
    }
}

fn update_user(action: &str) -> io::Result<()> {
    if action == "install" {
        // An account may use GNOME Shell with desktop icons disabled.
        refresh_gnome_extension();
    }
    let Some(dir) = desktop_dir() else { return Ok(()) };
    let template = (action == "install")
        .then(|| fs::read_to_string(LAUNCHER))
        .transpose()?;
    if let Some(path) = update(&dir, template.as_deref())? {
        // GNOME stores trust in the user's metadata service, not in the file.
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
            let _ = Command::new("/usr/bin/timeout")
                .args(["3", "/usr/bin/gio", "set", "-t", "string"])
                .arg(&path)
                .args(["metadata::trusted", "true"])
                .stderr(Stdio::null())
                .status();
        }
    }
    Ok(())
}

fn update(dir: &Path, template: Option<&str>) -> io::Result<Option<PathBuf>> {
    let keep = template.map(|s| install(dir, s)).transpose()?;
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if keep.as_ref() == Some(&path) || path.extension().is_none_or(|ext| ext != "desktop") {
            continue;
        }
        if launcher_text(&path).is_some_and(|s| matches_entry(&s, template.is_none())) {
            fs::remove_file(path)?;
        }
    }
    Ok(keep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    const TEMPLATE: &str =
        "[Desktop Entry]\nType=Application\nName=Sidera\nExec=sidera\nIcon=/icons/v1.png\n";

    fn entry(exec: &str) -> String {
        format!("[Desktop Entry]\nName=随手写\nType=Application\nExec={exec}\n")
    }

    #[test]
    fn recognises_complete_package_commands_only() {
        for exec in [
            "sidera",
            "/usr/bin/sidera",
            "\"/usr/bin/sidera\" %F",
            AUTO_EXEC,
            "env SIDERA_BACKEND=wayland sidera",
            "env SIDERA_BACKEND=gnome sidera",
            "/usr/bin/env SIDERA_BACKEND=x11 /usr/bin/sidera %U",
            "/usr/bin/env -u WAYLAND_DISPLAY XDG_SESSION_TYPE=x11 /usr/bin/sidera",
        ] {
            assert!(matches_entry(&entry(exec), false), "{exec}");
        }
        for exec in [
            "another-app /usr/bin/sidera",
            "sh -c sidera",
            "sidera-helper",
            "/opt/other/sidera",
            "sidera --autostart",
            "sidera --toggle",
            "env SIDERA_BACKEND=gnome sidera --blocker",
            "env PATH=/tmp sidera",
            "env SIDERA_BACKEND=test sidera",
            "sidera %U extra",
            "sidera && other",
            "\"sidera",
            "other\nExec=sidera",
            "sidera\nExec=other",
            "other\n[Desktop Action Annotate]\nExec=sidera",
        ] {
            assert!(!matches_entry(&entry(exec), false), "{exec}");
        }
        assert!(!matches_entry("[Desktop Entry]\nType=Link\nExec=sidera", false));
    }

    #[test]
    fn desktop_has_one_english_auto_entry_after_install_and_upgrade() {
        let dir = std::env::temp_dir().join(format!("sidera-auto-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("sidera.desktop"), TEMPLATE).unwrap();
        fs::write(
            dir.join("教学用.desktop"),
            entry("env SIDERA_BACKEND=gnome sidera"),
        )
        .unwrap();
        fs::write(dir.join("Sidera.desktop"), entry("env SIDERA_BACKEND=x11 sidera")).unwrap();
        let localized = TEMPLATE.replace("Name=Sidera", "Name=星罗\nName[zh_CN]=星罗");
        for _ in 0..2 {
            let path = update(&dir, Some(&localized)).unwrap().unwrap();
            assert_eq!(path, dir.join("Sidera.desktop"));
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.lines().any(|l| l == "Name=Sidera"));
            assert!(!text.contains("Name["));
            assert!(text.contains("Exec=/usr/bin/env SIDERA_BACKEND=auto /usr/bin/sidera\n"));
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn upgrade_preserves_collisions_and_removes_only_known_desktop_launchers() {
        let dir = std::env::temp_dir().join(format!("sidera-desktop-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let other = dir.join("Sidera.desktop");
        let custom = dir.join("自定义.desktop");
        let old = dir.join("改过名字.desktop");
        let linked = dir.join("Sidera-2.desktop");
        let external = dir.join("subdir");
        fs::create_dir(&external).unwrap();
        fs::write(&other, TEMPLATE.replace("Exec=sidera", "Exec=other")).unwrap();
        fs::write(&custom, entry("sidera --toggle")).unwrap();
        fs::write(&old, entry("env SIDERA_BACKEND=x11 sidera")).unwrap();
        fs::write(external.join("keep.desktop"), TEMPLATE).unwrap();
        symlink(external.join("keep.desktop"), &linked).unwrap();

        assert!(update(&dir, Some("invalid")).is_err());
        assert!(old.exists());
        let path = update(&dir, Some(TEMPLATE)).unwrap().unwrap();
        assert_eq!(path, dir.join("Sidera-3.desktop"));
        assert!(!old.exists());
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o755);
        assert!(matches_entry(&fs::read_to_string(&path).unwrap(), true));
        let revised = TEMPLATE.replace("v1.png", "v2.png");
        assert_eq!(update(&dir, Some(&revised)).unwrap().as_ref(), Some(&path));
        assert!(fs::read_to_string(&path).unwrap().contains("Icon=/icons/v2.png"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 5);

        // Uninstall is narrower than migration, even for a manual copy.
        fs::write(&old, TEMPLATE).unwrap();
        update(&dir, None).unwrap();
        assert!(!path.exists());
        assert!(old.exists());
        assert!(linked.is_symlink());
        assert_eq!(fs::read_to_string(&linked).unwrap(), TEMPLATE);
        assert_eq!(fs::read_to_string(&custom).unwrap(), entry("sidera --toggle"));
        assert_eq!(
            fs::read_to_string(&other).unwrap(),
            TEMPLATE.replace("Exec=sidera", "Exec=other")
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
