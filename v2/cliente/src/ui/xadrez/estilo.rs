//! How the board and the pieces look, chosen by each person and kept in
//! `~/.config/linchat/xadrez.json`.

use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};

use iced::Color;
use serde::{Deserialize, Serialize};

use crate::tema::rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acabamento {
    Liso,
    /// Light on the edges of each square.
    Vidro,
    /// Grain along the square.
    Madeira,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Casas {
    pub id: &'static str,
    pub nome: &'static str,
    pub clara: Color,
    pub escura: Color,
    pub acabamento: Acabamento,
}

const fn casas(
    id: &'static str,
    nome: &'static str,
    clara: u32,
    escura: u32,
    acabamento: Acabamento,
) -> Casas {
    Casas {
        id,
        nome,
        clara: rgb(clara),
        escura: rgb(escura),
        acabamento,
    }
}

pub const TABULEIROS: [Casas; 12] = [
    casas("linchat", "Linchat", 0xe0e3f5, 0x6c77c4, Acabamento::Liso),
    casas("gramado", "Gramado", 0xe9edcf, 0x6f9a5b, Acabamento::Liso),
    casas("noite", "Noite", 0x7b86a0, 0x2c3344, Acabamento::Vidro),
    casas(
        "madeira",
        "Madeira",
        0xddb985,
        0x94633d,
        Acabamento::Madeira,
    ),
    casas(
        "nogueira",
        "Nogueira",
        0xb98f66,
        0x5c3b28,
        Acabamento::Madeira,
    ),
    casas("areia", "Areia", 0xefddbe, 0xb98a62, Acabamento::Liso),
    casas("gelo", "Gelo", 0xdce7ee, 0x7fa3bc, Acabamento::Vidro),
    casas("mar", "Mar", 0xd6eae6, 0x3f8c8b, Acabamento::Liso),
    casas("uva", "Uva", 0xece8f5, 0x8a74b5, Acabamento::Liso),
    casas("coral", "Coral", 0xf6e1da, 0xd98278, Acabamento::Liso),
    casas("ouro", "Ouro", 0xe9ddb8, 0xb0892f, Acabamento::Vidro),
    casas("grafite", "Grafite", 0xa9acb4, 0x565a64, Acabamento::Liso),
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pecas {
    #[default]
    Classicas,
    Planas,
    Torneio,
}

impl Pecas {
    pub const TODAS: [Self; 3] = [Self::Classicas, Self::Planas, Self::Torneio];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Classicas => "Clássicas",
            Self::Planas => "Papel",
            Self::Torneio => "Torneio",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Estilo {
    pub tabuleiro: String,
    pub pecas: Pecas,
    pub coordenadas: bool,
    pub ultimo: bool,
    pub destinos: bool,
    pub cenario: bool,
}

impl Default for Estilo {
    fn default() -> Self {
        Self {
            tabuleiro: TABULEIROS[0].id.into(),
            pecas: Pecas::default(),
            coordenadas: true,
            ultimo: true,
            destinos: true,
            cenario: true,
        }
    }
}

impl Estilo {
    pub fn casas(&self) -> Casas {
        *TABULEIROS
            .iter()
            .find(|t| t.id == self.tabuleiro)
            .unwrap_or(&TABULEIROS[0])
    }
}

static ATUAL: LazyLock<RwLock<Estilo>> = LazyLock::new(|| {
    let lido = arquivo()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok());
    RwLock::new(lido.unwrap_or_default())
});

fn arquivo() -> Option<PathBuf> {
    let dir = directories::ProjectDirs::from("", "", "linchat")?;
    Some(dir.config_dir().join("xadrez.json"))
}

pub fn atual() -> Estilo {
    ATUAL.read().map(|e| e.clone()).unwrap_or_default()
}

/// Shows it at once and keeps it.
pub fn salva(e: Estilo) {
    if let Some(p) = arquivo()
        && let Ok(j) = serde_json::to_string_pretty(&e)
    {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, j);
    }
    if let Ok(mut a) = ATUAL.write() {
        *a = e;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn an_unknown_or_partial_file_falls_back() {
        let e: Estilo = serde_json::from_str(r#"{"tabuleiro":"sumiu","pecas":"planas"}"#).unwrap();
        assert_eq!(e.casas().id, "linchat");
        assert_eq!(e.pecas, Pecas::Planas);
        assert!(e.coordenadas && e.cenario);
    }
}
