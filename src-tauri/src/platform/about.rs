//! What this computer runs, for a problem report.

#[cfg(not(windows))]
use std::fs;

#[cfg(windows)]
use super::background_command;

/// Such as `Fedora Linux 43 (x86_64)` or `Windows 10.0.26100.1 (x86_64)`.
pub fn system() -> String {
    format!("{} ({})", name(), std::env::consts::ARCH)
}

/// Windows tells its version functions' callers an old one, unless they list the new ones.
#[cfg(windows)]
fn name() -> String {
    let answer = background_command("cmd").args(["/C", "ver"]).output();
    let answer = answer.map(|output| output.stdout).unwrap_or_default();
    format!("Windows {}", version(&String::from_utf8_lossy(&answer)))
}

#[cfg(not(windows))]
fn name() -> String {
    let about = fs::read_to_string("/etc/os-release").unwrap_or_default();
    pretty_name(&about).unwrap_or("Linux").to_owned()
}

/// The numbers in `Microsoft Windows [Version 10.0.26100.1]`, whose words are translated.
#[cfg(any(windows, test))]
fn version(answer: &str) -> &str {
    let mut parts = answer.split(|c: char| c != '.' && !c.is_ascii_digit());
    parts.find(|part| part.contains('.')).unwrap_or_default()
}

#[cfg(any(not(windows), test))]
fn pretty_name(about: &str) -> Option<&str> {
    let mut lines = about.lines();
    let name = lines.find_map(|line| line.strip_prefix("PRETTY_NAME="))?;
    Some(name.trim_matches('"'))
}

/// The desktop environment, where there are several: `GNOME, Wayland`.
pub fn desktop() -> Option<String> {
    if cfg!(windows) {
        return None;
    }
    let name = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "unknown".into());
    let session = if super::on_wayland() {
        "Wayland"
    } else {
        "X11"
    };
    Some(format!("{name}, {session}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_system_calls_itself() {
        let german = "\r\nMicrosoft Windows [Version 10.0.26100.4061]\r\n";
        assert_eq!(version(german), "10.0.26100.4061");
        assert_eq!(version("nothing"), "");
        let about = "NAME=\"Fedora Linux\"\nPRETTY_NAME=\"Fedora Linux 43\"\nID=fedora\n";
        assert_eq!(pretty_name(about), Some("Fedora Linux 43"));
        assert_eq!(pretty_name(""), None);
    }
}
