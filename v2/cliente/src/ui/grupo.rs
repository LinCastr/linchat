//! Janela "Adicionar às DMs": criar grupo ou adicionar pessoas a um.

use iced::Element;
use iced::widget::{Column, text};

use crate::api::CartaoPerfil;
use crate::ui::escolha;
use crate::{Msg, tema, texto_perigo, ui};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModoGrupo {
    Criar,
    /// Adicionar a este grupo (id da conversa).
    Adicionar(String),
}

#[derive(Debug, Clone)]
pub struct EstadoModalGrupo {
    pub modo: ModoGrupo,
    pub busca: String,
    /// Marcados, na ordem em que foram marcados.
    pub marcados: Vec<String>,
    pub enviando: bool,
    pub erro: Option<String>,
}

impl EstadoModalGrupo {
    pub fn novo(modo: ModoGrupo, marcado: Option<String>) -> Self {
        Self {
            modo,
            busca: String::new(),
            marcados: marcado.into_iter().collect(),
            enviando: false,
            erro: None,
        }
    }

    pub fn alterna(&mut self, uid: &str) {
        if let Some(i) = self.marcados.iter().position(|u| u == uid) {
            self.marcados.remove(i);
        } else {
            self.marcados.push(uid.to_string());
        }
    }
}

/// Amigos que aparecem na lista: os que casam com a busca e (ao adicionar)
/// ainda não estão no grupo.
pub fn candidatos<'a>(
    amigos: &'a [CartaoPerfil],
    busca: &str,
    ja_no_grupo: &[String],
) -> Vec<&'a CartaoPerfil> {
    let b = busca.trim().to_lowercase();
    amigos
        .iter()
        .filter(|a| !ja_no_grupo.contains(&a.uid))
        .filter(|a| {
            b.is_empty()
                || a.name.to_lowercase().contains(&b)
                || a.usuario.to_lowercase().contains(&b)
        })
        .collect()
}

pub fn modal<'a>(
    est: &'a EstadoModalGrupo,
    candidatos: &[&'a CartaoPerfil],
    carregando: bool,
    app: iced::Size,
) -> Element<'a, Msg> {
    let n = est.marcados.len();
    let rotulo = match &est.modo {
        ModoGrupo::Criar => "Criar mensagem de grupo".to_string(),
        ModoGrupo::Adicionar(_) if n > 1 => format!("Adicionar {n} pessoas"),
        ModoGrupo::Adicionar(_) => "Adicionar ao grupo".to_string(),
    };
    let ok = escolha::confirma(
        rotulo,
        (n > 0 && !est.enviando).then_some(Msg::GrupoConfirma),
    );
    let erro = est
        .erro
        .as_ref()
        .map(|e| text(e.clone()).size(14).style(texto_perigo).into());
    let linhas = candidatos.iter().map(|a| {
        escolha::linha(
            ui::avatar::avatar(
                a.avatar.as_deref(),
                &a.uid,
                &a.name,
                32.0,
                a.status.as_deref(),
                tema::cores().elevado,
            ),
            a.name.clone(),
            a.usuario.clone(),
            est.marcados.contains(&a.uid),
            Msg::GrupoAlterna(a.uid.clone()),
        )
    });
    let cartao = escolha::Janela {
        titulo: match est.modo {
            ModoGrupo::Criar => "Adicionar às DMs",
            ModoGrupo::Adicionar(_) => "Adicionar ao grupo",
        },
        subtitulo: "Escolha seus amigos. Não há limite de membros.",
        busca: ui::efeitos::campo_de_busca(
            "busca-grupo",
            "Buscar",
            &est.busca,
            Msg::GrupoBusca,
            None,
        ),
        linhas: linhas.collect(),
        vazio: if carregando {
            "Carregando amigos…"
        } else if est.busca.trim().is_empty() {
            "Nenhum amigo para escolher."
        } else {
            "Nenhum amigo com esse nome."
        },
        altura_do_rodape: 88.0,
        rodape: Column::new().extend(erro).push(ok).spacing(12).into(),
        fecha: Msg::GrupoCancela,
        app,
    };
    ui::efeitos::janela_fechavel("grupo", cartao.cartao(), 0.65, Msg::GrupoCancela)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn amigo(uid: &str, nome: &str, usuario: &str) -> CartaoPerfil {
        serde_json::from_value(serde_json::json!({
            "uid": uid, "usuario": usuario, "name": nome
        }))
        .unwrap()
    }

    #[test]
    fn candidatos_filtram_por_nome_usuario_e_grupo() {
        let todos = vec![
            amigo("u1", "Ana", "ana"),
            amigo("u2", "Bruno", "br_9"),
            amigo("u3", "Carla", "carla"),
        ];
        assert_eq!(candidatos(&todos, "", &[]).len(), 3);
        assert_eq!(candidatos(&todos, "BRU", &[]).len(), 1);
        assert_eq!(candidatos(&todos, "br_", &[]).len(), 1);
        let fora = candidatos(&todos, "", &["u2".to_string()]);
        assert!(fora.iter().all(|a| a.uid != "u2"));
    }

    #[test]
    fn alterna_marca_e_desmarca_em_ordem() {
        let mut e = EstadoModalGrupo::novo(ModoGrupo::Criar, Some("u1".into()));
        e.alterna("u2");
        e.alterna("u3");
        assert_eq!(e.marcados, vec!["u1", "u2", "u3"]);
        e.alterna("u2");
        assert_eq!(e.marcados, vec!["u1", "u3"]);
    }
}
