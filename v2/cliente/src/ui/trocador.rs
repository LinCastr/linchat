//! Quick switcher (Ctrl+K): type a few letters of a conversation or friend and
//! press Enter. With nothing typed, unread conversations come first.

use iced::widget::{Column, container, mouse_area, row, space, text, text_input};
use iced::{Alignment, Element, Length};

use super::conversa::{InfoConversa, icone_da_conversa};
use super::fluido::button;
use super::loja::normaliza;
use crate::api::CartaoPerfil;
use crate::avisos::{Conversa, EstadoAvisos};
use crate::{Msg, fraco, negrito, nome_da_conversa, tema};

pub const CAMPO: &str = "busca-trocador";
const MAXIMO: usize = 9;

#[derive(Debug, Clone, Default)]
pub struct EstadoTrocador {
    pub busca: String,
    pub escolhida: usize,
}

#[derive(Debug, Clone, Copy)]
pub enum Destino<'a> {
    Conversa(&'a Conversa),
    /// A friend without a conversation yet.
    Amigo(&'a CartaoPerfil),
}

impl Destino<'_> {
    pub fn abre(&self) -> Msg {
        match self {
            Self::Conversa(c) => Msg::AbreSala(c.id.clone()),
            Self::Amigo(a) => Msg::AbreDm {
                uid: a.uid.clone(),
                nome: a.name.clone(),
                ligar: false,
            },
        }
    }
}

/// How well `nome` answers what was typed; smaller is better.
fn nota(nome: &str, termo: &str) -> Option<u8> {
    let nome = normaliza(nome);
    if nome.starts_with(termo) {
        Some(0)
    } else if nome.split_whitespace().any(|p| p.starts_with(termo)) {
        Some(1)
    } else {
        nome.contains(termo).then_some(2)
    }
}

pub fn destinos<'a>(
    busca: &str,
    avisos: &'a EstadoAvisos,
    amigos: &'a [CartaoPerfil],
    meu_usuario: Option<&str>,
    aberta: Option<&str>,
) -> Vec<Destino<'a>> {
    let termo = normaliza(busca.trim().trim_start_matches('@'));
    let lida = |c: &Conversa| avisos.nao_lidas.get(&c.id).is_none_or(|n| *n == 0);
    let mut v: Vec<((u8, bool), Destino<'a>)> = Vec::new();
    for c in &avisos.conversas {
        let nota = if termo.is_empty() {
            (Some(c.id.as_str()) != aberta).then_some(0)
        } else {
            nota(&nome_da_conversa(c, meu_usuario), &termo).or_else(|| {
                (c.membros.iter())
                    .filter(|m| m.usuario.as_deref() != meu_usuario)
                    .any(|m| {
                        nota(&m.name, &termo).is_some()
                            || m.usuario.as_deref().and_then(|u| nota(u, &termo)).is_some()
                    })
                    .then_some(3)
            })
        };
        if let Some(n) = nota {
            v.push(((n, lida(c)), Destino::Conversa(c)));
        }
    }
    for a in amigos {
        let tem_conversa = (avisos.conversas.iter())
            .any(|c| c.tipo != "grupo" && c.membros.iter().any(|m| m.uid == a.uid));
        if termo.is_empty() || tem_conversa {
            continue;
        }
        if let Some(n) = nota(&a.name, &termo).or_else(|| nota(&a.usuario, &termo)) {
            v.push(((n, true), Destino::Amigo(a)));
        }
    }
    v.sort_by_key(|(n, _)| *n);
    v.truncate(MAXIMO);
    v.into_iter().map(|(_, d)| d).collect()
}

pub fn modal<'a>(
    est: &'a EstadoTrocador,
    itens: &[Destino<'a>],
    avisos: &'a EstadoAvisos,
    meu_usuario: Option<&'a str>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let campo = text_input("Para onde você quer ir?", &est.busca)
        .id(CAMPO)
        .on_input(Msg::TrocadorBusca)
        .size(20)
        .padding([14, 16])
        .style(tema::campo_escuro);
    let linhas = itens.iter().enumerate().map(|(i, d)| {
        let ativa = i == est.escolhida;
        let (foto, nome, sub, n) = match d {
            Destino::Conversa(conv) => {
                let nome = nome_da_conversa(conv, meu_usuario);
                let info = InfoConversa {
                    conversa: conv,
                    meu_usuario,
                    perfil: None,
                };
                let sub = if conv.tipo == "grupo" {
                    format!("{} membros", conv.membros.len())
                } else {
                    let outro = (conv.membros.iter()).find(|m| m.usuario.as_deref() != meu_usuario);
                    outro.and_then(|m| m.usuario.clone()).unwrap_or_default()
                };
                let n = avisos.nao_lidas.get(&conv.id).copied().unwrap_or(0);
                (
                    icone_da_conversa(Some(&info), &nome, 24.0, c.elevado),
                    nome,
                    sub,
                    n,
                )
            }
            Destino::Amigo(a) => (
                super::avatar::avatar(a.avatar.as_deref(), &a.uid, &a.name, 24.0, None, c.elevado),
                a.name.clone(),
                a.usuario.clone(),
                0,
            ),
        };
        let fonte = if n > 0 { negrito() } else { tema::media() };
        mouse_area(super::efeitos::com_marca(
            "trocador",
            ativa,
            button(
                row![
                    foto,
                    super::uma_linha::uma_linha(nome).size(16).font(fonte),
                    space().width(Length::Fill),
                    text(sub).size(13).style(fraco),
                ]
                .extend((n > 0).then(|| super::efeitos::selo(n as usize)))
                .spacing(12)
                .height(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(40)
            .padding([0, 12])
            .style(tema::aba_solta(ativa))
            .on_press(d.abre()),
        ))
        .on_enter(Msg::TrocadorAponta(i))
        .into()
    });
    let titulo = if itens.is_empty() {
        "Nenhuma conversa ou amigo com esse nome"
    } else if est.busca.trim().is_empty() {
        "Conversas recentes"
    } else {
        "Resultados"
    };
    container(
        Column::new()
            .push(campo)
            .push(container(text(titulo).size(13).font(tema::media()).style(fraco)).padding([0, 4]))
            .push(Column::new().extend(linhas).spacing(2))
            .spacing(12),
    )
    .width(560)
    .padding(16)
    .style(tema::flutuante)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn avisos() -> EstadoAvisos {
        let conversa = |id: &str, tipo: &str, nome: &str, outro: &str| Conversa {
            id: id.into(),
            tipo: tipo.into(),
            nome: nome.into(),
            membros: vec![crate::avisos::Membro {
                uid: outro.into(),
                name: outro.into(),
                usuario: Some(outro.into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut e = EstadoAvisos::default();
        e.conversas = vec![
            conversa("g", "grupo", "Noite da Pizza", "ana"),
            conversa("d1", "dm", "", "Ana"),
            conversa("d2", "dm", "", "Pietro"),
        ];
        e.nao_lidas.insert("d2".into(), 3);
        e
    }

    fn ids<'a>(v: &[Destino<'a>]) -> Vec<&'a str> {
        v.iter()
            .map(|d| match d {
                Destino::Conversa(c) => c.id.as_str(),
                Destino::Amigo(a) => a.uid.as_str(),
            })
            .collect()
    }

    #[test]
    fn unread_first_then_the_best_name() {
        let e = avisos();
        assert_eq!(
            ids(&destinos("", &e, &[], Some("eu"), Some("g"))),
            ["d2", "d1"]
        );
        assert_eq!(ids(&destinos("pi", &e, &[], Some("eu"), None)), ["d2", "g"]);
        // Who is in the group finds it too, after the direct conversation.
        assert_eq!(
            ids(&destinos("aná", &e, &[], Some("eu"), None)),
            ["d1", "g"]
        );
        assert!(destinos("zzz", &e, &[], Some("eu"), None).is_empty());
    }
}
