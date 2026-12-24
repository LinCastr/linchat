//! Wordle options (`~/.config/linchat/wordle.json`), read while drawing.

use std::path::PathBuf;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Opcoes {
    /// Revealed letters must be used in the next tries.
    pub dificil: bool,
    /// Orange and blue instead of green and yellow.
    pub contraste: bool,
}

static ATUAIS: RwLock<Option<Opcoes>> = RwLock::new(None);

fn arquivo() -> Option<PathBuf> {
    let dir = directories::ProjectDirs::from("", "", "linchat")?;
    Some(dir.config_dir().join("wordle.json"))
}

pub fn atuais() -> Opcoes {
    if let Some(o) = *ATUAIS.read().unwrap() {
        return o;
    }
    let o = arquivo()
        .and_then(|a| std::fs::read_to_string(a).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    *ATUAIS.write().unwrap() = Some(o);
    o
}

pub fn muda(o: Opcoes) {
    *ATUAIS.write().unwrap() = Some(o);
    if let (Some(a), Ok(t)) = (arquivo(), serde_json::to_string_pretty(&o))
        && let Err(e) = std::fs::write(a, t)
    {
        log::warn!("[wordle] options not saved: {e}");
    }
}
