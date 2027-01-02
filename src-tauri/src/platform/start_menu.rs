//! What the Start menu of Windows tells about apps: where its shortcuts lead, and what the
//! manifest of an app from the Store says. Also what Windows answers when one is started.

use anyhow::{Result, bail};

use super::apps::{Place, file_name};
use super::opening::missing;
use crate::profiles::app_id;

/// Whether a shortcut starts something, and leads neither to a manual or a folder nor to what
/// removes a program. One to a part of Windows tells no file.
pub fn starts_something(target: &str, arguments: &str) -> bool {
    const KINDS: [&str; 6] = [".exe", ".com", ".bat", ".cmd", ".msc", ".cpl"];
    let file = file_name(target).to_lowercase();
    let kind = KINDS.iter().any(|kind| file.ends_with(kind));
    let arguments = arguments.to_lowercase();
    let mut words = arguments.split_whitespace();
    let asks = words.any(|word| word.trim_start_matches(['-', '/']).starts_with("uninst"));
    // The installer of Windows only sets up, repairs and removes.
    let removes = asks || file.starts_with("unins") || file == "msiexec.exe";
    file.is_empty() || (kind && !removes)
}

/// The program whose windows a shortcut leads to, and where it is.
pub fn program(target: &str, arguments: &str) -> Option<(String, Place)> {
    /// These run what the arguments say, and their name tells nothing about it.
    const RUNNERS: &str = "cmd cscript explorer java javaw mmc mshta powershell pwsh py python pythonw pyw \
         rundll32 wscript";
    // Discord and others are started by what updates them.
    if let Some((_, rest)) = arguments.split_once("--processStart") {
        let rest = rest.trim_start_matches([' ', '=']);
        let quoted = rest
            .strip_prefix('"')
            .and_then(|rest| rest.split('"').next());
        let started = quoted.or(rest.split(' ').next()).unwrap_or_default();
        return Some((known(started)?, Place::Behind(target.into())));
    }
    // Of a program that an administrator set up this way, only the icon is there.
    let is_icon = target.to_lowercase().contains(r"\installer\{");
    let name = known(target).filter(|_| !is_icon)?;
    let is_runner = RUNNERS.split(' ').any(|runner| runner == app_id(&name));
    let runs_other = is_runner && !arguments.trim().is_empty();
    (!runs_other).then(|| (name, Place::File(target.into())))
}

/// The program of an app in a package, by the app's id in the manifest: where it is in there.
pub fn executable(manifest: &str, id: &str) -> Option<String> {
    let manifest = manifest.replace(char::is_whitespace, " ");
    let tags = manifest.split("<Application").skip(1);
    let mut tags = tags.filter_map(|rest| rest.split('>').next());
    let own = |tag: &&str| attribute(tag, "Id").is_some_and(|own| own.eq_ignore_ascii_case(id));
    let path = attribute(tags.find(own)?, "Executable")?;
    known(path).map(|_| path.to_owned())
}

/// What `ShellExecuteExW` leaves behind. Up to 32 is an error.
pub fn started(answer: usize) -> Result<()> {
    match answer {
        33.. => Ok(()),
        2 | 3 => Err(missing("Windows cannot find it")),
        // Also when the user says no to its question about an administrator.
        5 => bail!("Windows was not allowed to start it"),
        27 | 31 => bail!("no app is set up to open it"),
        _ => bail!("Windows could not start it (error {answer})"),
    }
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    rest.split('"').next()
}

/// Pages that a browser installed as apps start by a helper, and show in its own windows.
fn known(path: &str) -> Option<String> {
    let file = file_name(path);
    let lower = file.to_lowercase();
    let is_program = lower.ends_with(".exe") && !lower.ends_with("_proxy.exe");
    is_program.then(|| file.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_what_is_no_app() {
        for (app, arguments) in [
            ("", ""),
            (r"C:\Office\WINWORD.EXE", ""),
            (r"C:\Windows\devmgmt.msc", ""),
            (r"C:\Steam\steam.exe", "-applaunch 70"),
        ] {
            assert!(starts_something(app, arguments), "{app}");
        }
        for (other, arguments) in [
            (r"C:\7-Zip\7-zip.chm", ""),
            (r"C:\Games\Readme.txt", ""),
            (r"C:\Games", ""),
            (r"C:\App\unins000.exe", ""),
            (r"C:\App\Uninstall.exe", ""),
            (r"C:\App\Update.exe", "--uninstall -s"),
            (r"C:\Windows\System32\msiexec.exe", "/x {5E5A-1}"),
        ] {
            assert!(!starts_something(other, arguments), "{other}");
        }
    }

    #[test]
    fn knows_the_program_behind_a_shortcut() {
        let is = |target: &str, arguments, expected: Option<&str>| {
            let found = program(target, arguments).map(|(name, _)| name);
            assert_eq!(found.as_deref(), expected, "{target} {arguments}");
        };
        let word = r"C:\Office\WINWORD.EXE";
        is(word, "/n", Some("WINWORD.EXE"));
        assert_eq!(program(word, "").unwrap().1, Place::File(word.into()));
        let update = r"C:\Users\Jane\AppData\Local\Discord\Update.exe";
        is(update, "--processStart Discord.exe", Some("Discord.exe"));
        let quoted = r#"--processStart="GitHub Desktop.exe" -a"#;
        is(update, quoted, Some("GitHub Desktop.exe"));
        let place = program(update, quoted).unwrap().1;
        assert_eq!(place, Place::Behind(update.into()));
        is(r"C:\Chrome\chrome_proxy.exe", "--app-id=abc", None);
        is(r"C:\Windows\Installer\{9014-A}\wordicon.exe", "", None);
        is(r"C:\Windows\system32\devmgmt.msc", "", None);
        is("", "", None);
    }

    #[test]
    fn does_not_take_what_runs_an_app_for_the_app() {
        let is_known = |target, arguments| program(target, arguments).is_some();
        assert!(!is_known(r"C:\Java\bin\javaw.exe", "-jar game.jar"));
        assert!(!is_known(r"C:\Python\PythonW.exe", "idle.pyw"));
        assert!(!is_known(r"C:\Windows\explorer.exe", "shell:Games"));
        // By itself it is the app, here the Command Prompt.
        assert!(is_known(r"C:\Windows\System32\cmd.exe", " "));
    }

    #[test]
    fn tells_what_is_missing_from_what_was_refused() {
        let error = |answer| started(answer).unwrap_err();
        let is_missing = |answer| error(answer).is::<std::io::Error>();
        assert!(started(42).is_ok());
        assert!(is_missing(2) && is_missing(3));
        assert!(!is_missing(5) && !is_missing(31));
        let other = error(8).to_string();
        assert_eq!(other, "Windows could not start it (error 8)");
    }

    #[test]
    fn finds_the_program_of_a_store_app() {
        let manifest = "<Package><Applications>\r\n\
            <Application Id=\"App\"\r\n\tExecutable=\"Notepad\\Notepad.exe\" EntryPoint=\"a.b\">\
            <uap:VisualElements DisplayName=\"x\"/></Application>\
            <Application Id=\"Page\" StartPage=\"https://example.com\"></Application>\
            </Applications></Package>";
        let notepad = executable(manifest, "app");
        assert_eq!(notepad.as_deref(), Some(r"Notepad\Notepad.exe"));
        assert_eq!(executable(manifest, "Page"), None);
        assert_eq!(executable(manifest, "Other"), None);
        assert_eq!(executable("", "App"), None);
    }
}
