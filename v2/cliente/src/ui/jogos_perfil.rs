//! Listas de jogos do perfil: favorito, "jogos que eu gosto" e "quero jogar".
//! Escolhidas à mão (busca no SteamGridDB feita pelo servidor), com capa.

use crate::ui::fluido::button;
use iced::widget::{Column, Row, column, container, row, stack, text, text_input};
use iced::{Alignment, Background, Border, ContentFit, Element, Length};

use crate::api::{JogoLista, ListasJogos, MAX_JOGOS_POR_LISTA, capa_url};
use crate::ui::efeitos::ico;
use crate::{Msg, fraco, icones, negrito, tema};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListaJogo {
    Favorito,
    Gosto,
    Quero,
}

impl ListaJogo {
    pub fn titulo(self) -> &'static str {
        match self {
            Self::Favorito => "Jogo favorito",
            Self::Gosto => "Jogos que eu gosto",
            Self::Quero => "Quero jogar",
        }
    }
}

/// Estado do editor (busca e resultados) dentro da janela de editar perfil.
#[derive(Debug, Clone, Default)]
pub struct EdicaoJogos {
    pub listas: ListasJogos,
    pub busca: String,
    pub resultados: Vec<JogoLista>,
    pub buscando: bool,
    pub erro: Option<String>,
}

impl EdicaoJogos {
    /// Põe `jogo` em `lista`, respeitando o limite e sem repetir.
    pub fn adiciona(&mut self, jogo: JogoLista, lista: ListaJogo) -> Result<(), &'static str> {
        match lista {
            ListaJogo::Favorito => self.listas.favorito = Some(jogo),
            ListaJogo::Gosto | ListaJogo::Quero => {
                let alvo = if lista == ListaJogo::Gosto {
                    &mut self.listas.gosto
                } else {
                    &mut self.listas.quero
                };
                if alvo.iter().any(|j| j.id == jogo.id) {
                    return Err("Esse jogo já está na lista.");
                }
                if alvo.len() >= MAX_JOGOS_POR_LISTA {
                    return Err("A lista já tem 20 jogos.");
                }
                alvo.push(jogo);
            }
        }
        Ok(())
    }

    pub fn remove(&mut self, lista: ListaJogo, id: u64) {
        match lista {
            ListaJogo::Favorito => self.listas.favorito = None,
            ListaJogo::Gosto => self.listas.gosto.retain(|j| j.id != id),
            ListaJogo::Quero => self.listas.quero.retain(|j| j.id != id),
        }
    }
}

const LARG: f32 = 87.0;
const ALT: f32 = 116.0;

fn capa<'a>(j: &'a JogoLista) -> Element<'a, Msg> {
    let c = tema::cores();
    match crate::avatar::handle_exibicao(&capa_url(j.id)) {
        Some(h) => iced::widget::image(h)
            .width(LARG)
            .height(ALT)
            .content_fit(ContentFit::Cover)
            .border_radius(tema::RAIO_GRANDE)
            .into(),
        None => container(text(j.nome.as_str()).size(11).font(negrito()).center())
            .width(LARG)
            .height(ALT)
            .padding(6)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.forte)),
                border: Border {
                    radius: tema::RAIO_GRANDE.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into(),
    }
}

fn tile<'a>(j: &'a JogoLista, lista: ListaJogo, editavel: bool) -> Element<'a, Msg> {
    let c = tema::cores();
    let capa_el = capa(j);
    let capa_com_dica: Element<'a, Msg> = iced::widget::tooltip(
        capa_el,
        container(text(j.nome.as_str()).size(12).font(negrito()))
            .padding([5, 9])
            .style(tema::dica),
        iced::widget::tooltip::Position::Top,
    )
    .gap(6)
    .into();

    if editavel {
        let x = button(ico(icones::fechar(), 12.0, iced::Color::WHITE))
            .padding(3)
            .style(move |_, st| button::Style {
                background: Some(Background::Color(
                    if matches!(st, button::Status::Hovered) {
                        c.perigo
                    } else {
                        iced::Color::from_rgba(0.0, 0.0, 0.0, 0.75)
                    },
                )),
                border: Border {
                    radius: 10.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Msg::JogoRemove(lista, j.id));
        stack![
            capa_com_dica,
            container(x).width(LARG).align_x(Alignment::End).padding(3)
        ]
        .into()
    } else {
        capa_com_dica
    }
}

fn secao<'a>(lista: ListaJogo, jogos: &'a [JogoLista], editavel: bool) -> Option<Element<'a, Msg>> {
    if jogos.is_empty() && !editavel {
        return None;
    }
    let corpo: Element<'a, Msg> = if jogos.is_empty() {
        text("Adicione jogos pela busca acima.")
            .size(12)
            .style(fraco)
            .into()
    } else {
        let mut linha = Row::new().spacing(14);
        for j in jogos {
            linha = linha.push(tile(j, lista, editavel));
        }
        linha.wrap().vertical_spacing(14).into()
    };
    let dica = if editavel {
        format!("{} de {}", jogos.len(), MAX_JOGOS_POR_LISTA)
    } else if jogos.len() == 1 {
        "1 jogo".into()
    } else {
        format!("{} jogos", jogos.len())
    };
    Some(crate::ui::perfil::bloco_perfil(
        lista.titulo().into(),
        Some(dica),
        corpo,
    ))
}

/// As três listas, para ver (perfil de alguém) ou editar (o meu).
pub fn blocos<'a>(listas: &'a ListasJogos, editavel: bool) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut col = Column::new().spacing(12);
    if let Some(j) = &listas.favorito {
        let mut info = column![text(j.nome.as_str()).size(16).font(negrito())]
            .spacing(8)
            .width(Length::Fill);
        if editavel {
            info = info.push(
                button(text("Remover dos favoritos").size(12))
                    .padding([5, 10])
                    .style(tema::botao_secundario)
                    .on_press(Msg::JogoRemove(ListaJogo::Favorito, j.id)),
            );
        }
        col = col.push(crate::ui::perfil::bloco_perfil(
            ListaJogo::Favorito.titulo().into(),
            None,
            row![capa(j), info]
                .spacing(16)
                .align_y(Alignment::Center)
                .into(),
        ));
    } else if editavel {
        col = col.push(crate::ui::perfil::bloco_perfil(
            ListaJogo::Favorito.titulo().into(),
            None,
            text("Escolha 1 jogo na busca acima.")
                .size(12)
                .style(fraco)
                .into(),
        ));
    }
    col = col.extend(secao(ListaJogo::Gosto, &listas.gosto, editavel));
    col = col.extend(secao(ListaJogo::Quero, &listas.quero, editavel));
    if !editavel && listas.favorito.is_none() && listas.gosto.is_empty() && listas.quero.is_empty()
    {
        return container(
            column![
                ico(icones::controle(), 40.0, c.forte),
                text("Nenhum jogo no perfil ainda.").size(14).style(fraco),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([56, 24])
        .align_x(Alignment::Center)
        .into();
    }
    col.into()
}

/// Editor: as listas com "×" e a busca por nome com botões para escolher a lista.
pub fn editor<'a>(ed: &'a EdicaoJogos) -> Element<'a, Msg> {
    let busca = row![
        text_input("Buscar um jogo pelo nome…", &ed.busca)
            .on_input(Msg::JogosBuscaInput)
            .on_submit(Msg::JogosBusca)
            .padding([7, 10])
            .size(13)
            .style(tema::campo),
        button(text(if ed.buscando { "Buscando…" } else { "Buscar" }).size(13))
            .padding([7, 14])
            .style(tema::botao_primario)
            .on_press_maybe(
                (!ed.buscando && ed.busca.trim().len() >= 2).then_some(Msg::JogosBusca)
            ),
    ]
    .spacing(8);
    let mut col = column![text("Jogos no perfil").size(14).font(negrito()), busca,].spacing(12);
    if let Some(e) = &ed.erro {
        col = col.push(text(e.as_str()).size(12).style(crate::texto_perigo));
    }
    for j in &ed.resultados {
        let botao = |rotulo: &'static str, l: ListaJogo| {
            button(text(rotulo).size(11))
                .padding([4, 8])
                .style(tema::botao_secundario)
                .on_press(Msg::JogoAdiciona(j.clone(), l))
        };
        col = col.push(
            container(
                row![
                    text(j.nome.as_str()).size(13).width(Length::Fill),
                    botao("Favorito", ListaJogo::Favorito),
                    botao("Gosto", ListaJogo::Gosto),
                    botao("Quero jogar", ListaJogo::Quero),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(tema::painel_elevado),
        );
    }
    col.push(blocos(&ed.listas, true)).into()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn j(id: u64) -> JogoLista {
        JogoLista {
            id,
            nome: format!("Jogo {id}"),
        }
    }

    #[test]
    fn adiciona_sem_repetir_e_respeita_o_limite() {
        let mut e = EdicaoJogos::default();
        assert!(e.adiciona(j(1), ListaJogo::Gosto).is_ok());
        assert!(e.adiciona(j(1), ListaJogo::Gosto).is_err());
        for i in 2..=20 {
            e.adiciona(j(i), ListaJogo::Gosto).unwrap();
        }
        assert!(e.adiciona(j(99), ListaJogo::Gosto).is_err());
        assert_eq!(e.listas.gosto.len(), 20);
    }

    #[test]
    fn favorito_troca_e_remove() {
        let mut e = EdicaoJogos::default();
        e.adiciona(j(1), ListaJogo::Favorito).unwrap();
        e.adiciona(j(2), ListaJogo::Favorito).unwrap();
        assert_eq!(e.listas.favorito.as_ref().map(|x| x.id), Some(2));
        e.remove(ListaJogo::Favorito, 2);
        assert!(e.listas.favorito.is_none());
    }
}
