//! Preferências locais por conversa: silenciadas (sem notificação) e fechadas
//! (somem da lista até chegar mensagem nova). Em `conversas.json`, ao lado das
//! outras configurações. É só do app deste computador; o servidor não sabe.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrefsConversas {
    #[serde(default)]
    pub silenciadas: HashSet<String>,
    #[serde(default)]
    pub fechadas: HashSet<String>,
    /// Aviso do sistema para mensagem de conversa com a janela fora de foco.
    #[serde(default = "verdadeiro")]
    pub notificar_mensagens: bool,
    /// Aviso quando alguém cita você com @, mesmo em conversa silenciada.
    #[serde(default = "verdadeiro")]
    pub notificar_mencoes: bool,
    /// Tocar o som de chamada recebida.
    #[serde(default = "verdadeiro")]
    pub som_do_toque: bool,
    /// Volume do toque de chamada (0–100).
    #[serde(default = "volume_toque_padrao")]
    pub volume_toque: u8,
    /// Melody of a received call.
    #[serde(default)]
    pub melodia: crate::som::Melodia,
    /// Sons de retorno da chamada (mudo, fone, tela, quem assiste), só para você.
    #[serde(default = "verdadeiro")]
    pub sons_de_retorno: bool,
    /// Volume dos efeitos sonoros e soundboard (0–100).
    #[serde(default = "volume_efeitos_padrao")]
    pub volume_efeitos: u8,
    /// Hear nobody's soundboard, or not that of these people (uid).
    #[serde(default)]
    pub soundboard_mudo: bool,
    #[serde(default)]
    pub sem_soundboard: HashSet<String>,
    /// Volume of voices and streams in calls (0–200%). Effects and notifications keep their own.
    #[serde(default = "cem")]
    pub volume_chamada: u16,
    /// Call stage height set by dragging the divider above the chat.
    #[serde(default)]
    pub altura_palco: Option<u32>,
}

fn verdadeiro() -> bool {
    true
}

fn cem() -> u16 {
    100
}

fn volume_toque_padrao() -> u8 {
    80
}

fn volume_efeitos_padrao() -> u8 {
    crate::som::VOLUME_PADRAO
}

fn arquivo() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "linchat")?;
    Some(dirs.config_dir().join("conversas.json"))
}

impl Default for PrefsConversas {
    fn default() -> Self {
        Self {
            silenciadas: HashSet::new(),
            fechadas: HashSet::new(),
            notificar_mensagens: true,
            notificar_mencoes: true,
            som_do_toque: true,
            sons_de_retorno: true,
            volume_toque: 80,
            melodia: Default::default(),
            volume_efeitos: crate::som::VOLUME_PADRAO,
            soundboard_mudo: false,
            sem_soundboard: HashSet::new(),
            volume_chamada: 100,
            altura_palco: None,
        }
    }
}

impl PrefsConversas {
    /// `volume_chamada` as a gain (1.0 = 100%).
    pub fn volume_saida(&self) -> f32 {
        self.volume_chamada.min(200) as f32 / 100.0
    }

    /// Volume (0 to 100) at which I hear a sound somebody played: theirs, on my
    /// scale of effects, whose default changes nothing. `None`: silenced.
    pub fn volume_do_som(&self, uid: Option<&str>, vol: u8) -> Option<u8> {
        if self.soundboard_mudo || uid.is_some_and(|u| self.sem_soundboard.contains(u)) {
            return None;
        }
        let v =
            u32::from(vol) * u32::from(self.volume_efeitos) / u32::from(crate::som::VOLUME_PADRAO);
        Some(v.min(100) as u8)
    }

    pub fn carrega() -> Self {
        arquivo()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn salva(&self) {
        let Some(p) = arquivo() else {
            return;
        };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, t);
        }
    }

    /// Liga/desliga o silêncio e devolve o novo estado.
    pub fn alterna_silencio(&mut self, id: &str) -> bool {
        if !self.silenciadas.remove(id) {
            self.silenciadas.insert(id.to_string());
            return true;
        }
        false
    }

    pub fn fecha(&mut self, id: &str) {
        self.fechadas.insert(id.to_string());
    }

    /// Chegou coisa nova: a conversa volta para a lista.
    pub fn reabre(&mut self, id: &str) -> bool {
        self.fechadas.remove(id)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn silenciar_alterna_e_fechar_reabre() {
        let mut p = PrefsConversas::default();
        assert!(p.alterna_silencio("c1"));
        assert!(p.silenciadas.contains("c1"));
        assert!(!p.alterna_silencio("c1"));
        assert!(p.silenciadas.is_empty());
        p.fecha("c2");
        assert!(p.fechadas.contains("c2"));
        assert!(p.reabre("c2"));
        assert!(!p.reabre("c2"));
    }

    #[test]
    fn soundboard_dos_outros() {
        let mut p = PrefsConversas::default();
        assert_eq!(p.volume_do_som(Some("a"), 70), Some(70));
        p.volume_efeitos = 20;
        assert_eq!(p.volume_do_som(None, 70), Some(35));
        p.volume_efeitos = 100;
        assert_eq!(p.volume_do_som(None, 70), Some(100));
        p.sem_soundboard.insert("a".into());
        assert_eq!(p.volume_do_som(Some("a"), 70), None);
        assert!(p.volume_do_som(Some("b"), 70).is_some());
        p.soundboard_mudo = true;
        assert_eq!(p.volume_do_som(Some("b"), 70), None);
    }

    #[test]
    fn json_antigo_sem_campos_carrega() {
        let p: PrefsConversas = serde_json::from_str("{}").unwrap();
        assert!(p.silenciadas.is_empty() && p.fechadas.is_empty());
        assert!(p.notificar_mensagens && p.notificar_mencoes && p.som_do_toque);
    }
}
