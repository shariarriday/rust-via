//! Settings files: JSON, read whole and replaced in one step.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Reads a settings file; `None` when there is none yet.
pub fn load<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read_to_string(path) {
        Ok(text) => {
            Ok(Some(serde_json::from_str(&text).with_context(|| {
                format!("{} is not valid", path.display())
            })?))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Reads a settings file. One that cannot be used is set aside rather than lost,
/// and the reason is returned with the defaults.
pub fn load_or_default<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<String>) {
    match load(path) {
        Ok(found) => (found.unwrap_or_default(), None),
        Err(error) => {
            let _ = fs::rename(path, path.with_extension("json.broken"));
            (T::default(), Some(format!("{error:#}")))
        }
    }
}

/// Where programs that others run leave word for the running app.
pub fn mailbox() -> Result<PathBuf> {
    let home = std::env::home_dir().context("there is no home folder")?;
    Ok(home.join(".rust-via"))
}

/// Leaves word in one step. Several programs may do so at the same time.
pub fn post(dir: &Path, name: &str, data: &impl Serialize) -> Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, serde_json::to_vec(data)?)?;
    fs::rename(temp, path)?;
    Ok(())
}

/// Writes a settings file in one step, so a crash cannot leave half a file.
pub fn save(path: &Path, settings: &impl Serialize) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.tmp");
    let mut file = fs::File::create(&temp)?;
    file.write_all(serde_json::to_string_pretty(settings)?.as_bytes())?;
    // On disk before it replaces the old file, so a power cut cannot leave it empty.
    file.sync_all()?;
    fs::rename(&temp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_file_it_cannot_use() {
        let dir = std::env::temp_dir().join(format!("rust-via-store-{}", std::process::id()));
        let path = dir.join("list.json");
        assert_eq!(load::<Vec<u8>>(&path).unwrap(), None);
        save(&path, &vec![1, 2]).unwrap();
        assert_eq!(load_or_default::<Vec<u8>>(&path), (vec![1, 2], None));

        fs::write(&path, "{").unwrap();
        let (settings, problem) = load_or_default::<Vec<u8>>(&path);
        assert!(settings.is_empty() && problem.unwrap().contains("is not valid"));
        assert_eq!(
            fs::read_to_string(dir.join("list.json.broken")).unwrap(),
            "{"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
