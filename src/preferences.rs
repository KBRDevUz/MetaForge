//! Persistent local preferences. Operation history is off by default.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: String,
    pub remember_history: bool,
    pub history: Vec<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: "light".into(),
            remember_history: false,
            history: Vec::new(),
        }
    }
}

pub fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("MetaForge").join("preferences.json"))
}

fn normalized(mut prefs: Preferences) -> Preferences {
    if !matches!(prefs.theme.as_str(), "light" | "dark" | "black" | "system") {
        prefs.theme = "light".into();
    }
    if !prefs.remember_history {
        prefs.history.clear();
    } else {
        if prefs.history.len() > 200 {
            let from = prefs.history.len() - 200;
            prefs.history.drain(..from);
        }
        for line in &mut prefs.history {
            *line = line.chars().take(1024).collect();
        }
    }
    prefs
}

pub fn load(path: &Path) -> Result<Preferences, String> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Preferences::default()),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1024 * 1024 {
        return Err("Preferences file exceeds limit".into());
    }
    serde_json::from_slice(&bytes)
        .map(normalized)
        .map_err(|e| e.to_string())
}

pub fn save(path: &Path, prefs: &Preferences) -> Result<(), String> {
    let dir = path.parent().ok_or("Missing settings directory")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec_pretty(&normalized(prefs.clone())).map_err(|e| e.to_string())?;
    if bytes.len() > 1024 * 1024 {
        return Err("Preferences exceed size limit".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    temp.write_all(&bytes).map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_explicit_and_can_be_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        assert!(!load(&file).unwrap().remember_history);
        let mut prefs = Preferences {
            theme: "dark".into(),
            remember_history: false,
            history: vec!["private local filename".into()],
        };
        save(&file, &prefs).unwrap();
        assert!(load(&file).unwrap().history.is_empty());
        assert_eq!(load(&file).unwrap().theme, "dark");
        prefs.remember_history = true;
        save(&file, &prefs).unwrap();
        assert_eq!(load(&file).unwrap().history, prefs.history);
        prefs.remember_history = false;
        save(&file, &prefs).unwrap();
        assert!(load(&file).unwrap().history.is_empty());
        assert!(
            !fs::read_to_string(file)
                .unwrap()
                .contains("private local filename")
        );
    }
}
