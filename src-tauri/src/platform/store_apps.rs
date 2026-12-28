//! Store apps on Windows. Each shows in a frame: a window of one and the same program
//! for all of them, with the app's own window inside.

use super::apps::file_name;
use crate::profiles::app_id;

const FRAME: &str = "applicationframehost";

/// A window, as far as it tells whose it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Owned {
    /// Its file name or whole path.
    pub program: String,
    pub title: String,
}

pub fn is_frame(program: &str) -> bool {
    app_id(file_name(program)) == FRAME
}

/// The program shown in a frame with this title: the one whose window is `inside`. A
/// minimised app has its window taken out, so it is among the `loose` ones and has the
/// title of the frame. `None` while the app starts and has no window yet.
pub fn content(title: &str, inside: &[Owned], loose: &[Owned]) -> Option<String> {
    let is_app = |window: &&Owned| !is_frame(&window.program);
    let same = |window: &&Owned| !title.is_empty() && window.title == title;
    let found = inside.iter().find(is_app);
    let found = found.or_else(|| loose.iter().filter(is_app).find(same));
    found.map(|window| window.program.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(program: &str, title: &str) -> Owned {
        Owned {
            program: program.into(),
            title: title.into(),
        }
    }

    #[test]
    fn tells_store_apps_apart() {
        assert!(is_frame("ApplicationFrameHost.exe") && !is_frame("CalculatorApp.exe"));
        assert!(is_frame(r"C:\Windows\System32\ApplicationFrameHost.exe"));
        let frame = window("ApplicationFrameHost.exe", "Calculator");
        let calculator = window("CalculatorApp.exe", "Calculator");
        let settings = window("SystemSettings.exe", "Settings");
        let loose = [window("SearchHost.exe", "Search"), settings.clone()];

        let inside = [frame.clone(), calculator.clone()];
        let shown = content("Calculator", &inside, &loose);
        assert_eq!(shown.as_deref(), Some("CalculatorApp.exe"));
        // Minimised, only the title tells.
        let empty = [frame];
        let shown = content("Settings", &empty, &loose);
        assert_eq!(shown.as_deref(), Some("SystemSettings.exe"));
        // Still starting: its window is nowhere, or has no title yet.
        assert_eq!(content("Calculator", &[], &loose), None);
        assert_eq!(content("", &[], &[window("a.exe", "")]), None);
        assert_eq!(content("Calculator", &empty, &empty), None);
    }
}
