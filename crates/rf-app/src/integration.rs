//! Settings › Advanced › "Let other programs drive rustyfiles" (`integration_api`): a tool-agnostic way for launchers (Listary and the
//! like) to follow and steer rustyfiles. Off by default. See docs/integration.md.
//!
//! * the active tab's folder of the window last in front is written to `%LOCALAPPDATA%\rustyfiles\active-folder.txt` and the window
//!   title carries the full path, for tools that read either;
//! * `rustyfiles --print-active-folder`, `--navigate <path>`, `--find <text>` and `--run-as-admin <file>` are the command line side.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

/// The messages the command line sends to the running instance over its pipe.
pub const NAVIGATE_PREFIX: &str = "\u{1}navigate:";
pub const FIND_PREFIX: &str = "\u{1}find:";

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Cmd {
    PrintActiveFolder,
    Navigate(String),
    Find(String),
    RunAsAdmin(String),
    /// A known option without its value.
    Usage(&'static str),
}

/// The integration command in an argument list (the first argument decides), or `None` for any other launch. Pure.
pub fn parse(args: &[String]) -> Option<Cmd> {
    let first = args.first()?;
    if first == "--print-active-folder" {
        return Some(Cmd::PrintActiveFolder);
    }
    for (flag, make, usage) in [
        ("--navigate", Cmd::Navigate as fn(String) -> Cmd, "--navigate needs a path"),
        ("--find", Cmd::Find as fn(String) -> Cmd, "--find needs the text to look for"),
        ("--run-as-admin", Cmd::RunAsAdmin as fn(String) -> Cmd, "--run-as-admin needs a file"),
    ] {
        let value = if first == flag {
            args.get(1).cloned()
        } else if let Some(v) = first.strip_prefix(flag).and_then(|r| r.strip_prefix('=')) {
            Some(v.to_string())
        } else {
            continue;
        };
        let value = value.map(|v| v.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty());
        return Some(match value {
            Some(v) => make(v),
            None => Cmd::Usage(usage),
        });
    }
    None
}

/// Where the active folder is written.
pub fn active_folder_file() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(Path::new(&base).join("rustyfiles").join("active-folder.txt"))
}

/// Writes `folder` as one line, atomically: a reader sees the old or the new line, never half of one. UTF-8, no BOM.
pub fn write_atomic(file: &Path, folder: &str) -> std::io::Result<()> {
    let line: String = folder.chars().map(|c| if c == '\r' || c == '\n' { ' ' } else { c }).collect();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("txt.tmp");
    std::fs::write(&tmp, format!("{line}\n"))?;
    std::fs::rename(&tmp, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// The first line of what [`write_atomic`] wrote.
pub fn read_line(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let line = text.lines().next()?.trim().to_string();
    (!line.is_empty()).then_some(line)
}

/// The window title: the full path of the active folder when there is one and the integration is on, else the usual name.
pub fn window_title(full_path: Option<&str>, usual: &str) -> String {
    format!("{} - rustyfiles", full_path.unwrap_or(usual))
}

static LAST_WRITTEN: Mutex<String> = Mutex::new(String::new());
/// The window (hwnd) that last published its folder: the "last-active window" of `--navigate` and `--find`.
static LAST_ACTIVE_HWND: AtomicIsize = AtomicIsize::new(0);

pub fn last_active_hwnd() -> isize {
    LAST_ACTIVE_HWND.load(Ordering::Relaxed)
}

/// A window in front tells its active folder: remembered as the last active window and written to the file when it changed.
pub fn publish(hwnd: isize, folder: &str) {
    LAST_ACTIVE_HWND.store(hwnd, Ordering::Relaxed);
    {
        let mut last = LAST_WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
        if *last == folder {
            return;
        }
        *last = folder.to_string();
    }
    let Some(file) = active_folder_file() else { return };
    let folder = folder.to_string();
    // (off the interface's thread: a slow disk must not hold a frame)
    std::thread::spawn(move || {
        if let Err(e) = write_atomic(&file, &folder) {
            log::warn!("integration: the active folder could not be written: {e}");
        }
    });
}

/// The command line side: returns the exit code, or `None` when the arguments are not an integration command.
pub fn cli_main(args: &[String]) -> Option<i32> {
    let cmd = parse(args)?;
    Some(match cmd {
        Cmd::Usage(why) => {
            crate::state_api::write_out(why);
            2
        }
        Cmd::PrintActiveFolder => match active_folder_file().and_then(|f| read_line(&f)) {
            Some(p) => {
                crate::state_api::write_out(&p);
                0
            }
            None => 1,
        },
        Cmd::Navigate(path) => {
            if !rf_win::single_instance::send_to(&rf_win::single_instance::instance_name(), &format!("{NAVIGATE_PREFIX}{path}")) {
                // nobody runs: a normal start opens it
                if let Ok(me) = std::env::current_exe() {
                    let _ = std::process::Command::new(me).arg(&path).spawn();
                }
            }
            0
        }
        Cmd::Find(text) => {
            let ok = rf_win::single_instance::send_to(&rf_win::single_instance::instance_name(), &format!("{FIND_PREFIX}{text}"));
            if ok { 0 } else { 1 }
        }
        Cmd::RunAsAdmin(file) => {
            let p = PathBuf::from(&file);
            let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
            match rf_win::shell::run_elevated(&p, &[], &dir) {
                Ok(()) => 0,
                Err(e) => {
                    log::warn!("integration: run as administrator failed: {e:#}");
                    1
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_each_command() {
        assert_eq!(parse(&a(&["--print-active-folder"])), Some(Cmd::PrintActiveFolder));
        assert_eq!(parse(&a(&["--navigate", r"D:\My Photos"])), Some(Cmd::Navigate(r"D:\My Photos".into())));
        assert_eq!(parse(&a(&["--navigate=\"D:\\a b\""])), Some(Cmd::Navigate(r"D:\a b".into())));
        assert_eq!(parse(&a(&["--find", "inv"])), Some(Cmd::Find("inv".into())));
        assert_eq!(parse(&a(&["--run-as-admin", r"C:\x\setup.exe"])), Some(Cmd::RunAsAdmin(r"C:\x\setup.exe".into())));
    }

    #[test]
    fn missing_values_and_other_launches() {
        assert!(matches!(parse(&a(&["--navigate"])), Some(Cmd::Usage(_))));
        assert!(matches!(parse(&a(&["--find", " "])), Some(Cmd::Usage(_))));
        assert_eq!(parse(&a(&[r"D:\Photos"])), None);
        assert_eq!(parse(&a(&["--new-window"])), None);
        assert_eq!(parse(&[]), None);
    }

    #[test]
    fn the_file_is_one_line_replaced_whole() {
        let dir = std::env::temp_dir().join(format!("rf-integration-{}", std::process::id()));
        let file = dir.join("active-folder.txt");
        write_atomic(&file, r"D:\Fotoğraflar").unwrap();
        assert_eq!(read_line(&file).as_deref(), Some(r"D:\Fotoğraflar"));
        write_atomic(&file, "E:\\a\nb").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "E:\\a b\n");
        assert!(!file.with_extension("txt.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn title_carries_the_full_path() {
        assert_eq!(window_title(Some(r"D:\a\b"), "b"), r"D:\a\b - rustyfiles");
        assert_eq!(window_title(None, "Home"), "Home - rustyfiles");
    }
}
