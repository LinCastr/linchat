//! Theme picker: each theme is a small picture of the app in its own colors.

use iced::widget::{Row, column, container, row, space, stack, text};
use iced::{Alignment, Background, Color, Element, Length};

use crate::tema::{self, InfoTema};
use crate::ui::fluido::button;
use crate::{icones, negrito};

#[derive(Debug, Clone, PartialEq)]
pub enum TemaMsg {
    Selecionar(String),
    RecarregarWallust,
}

const LARG: f32 = 196.0;
const ALT: f32 = 118.0;

fn forma<'a>(larg: Length, alt: f32, raio: f32, cor: Color) -> Element<'a, TemaMsg> {
    container(space())
        .width(larg)
        .height(alt)
        .style(move |_| container::Style {
            background: Some(Background::Color(cor)),
            border: iced::border::rounded(raio),
            ..Default::default()
        })
        .into()
}

/// The app in miniature: conversations, a few messages and the text field.
fn miniatura<'a>(t: &tema::Cores) -> Element<'a, TemaMsg> {
    let fixo = Length::Fixed;
    let conversa = |larg: f32, ativa: bool| {
        container(
            row![
                forma(
                    fixo(9.0),
                    9.0,
                    4.5,
                    if ativa { t.destaque } else { t.texto_fraco }
                ),
                forma(
                    fixo(larg),
                    4.0,
                    2.0,
                    if ativa { t.texto } else { t.texto_fraco }
                ),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([3, 4])
        .width(Length::Fill)
        .style({
            let forte = t.forte;
            move |_| container::Style {
                background: ativa.then_some(Background::Color(forte)),
                border: iced::border::rounded(4),
                ..Default::default()
            }
        })
    };
    let mensagem = |cor: Color, nome: f32, linha: f32| {
        row![
            forma(fixo(13.0), 13.0, 6.5, cor),
            column![
                forma(fixo(nome), 4.0, 2.0, t.texto),
                forma(fixo(linha), 4.0, 2.0, t.texto_fraco),
            ]
            .spacing(4),
        ]
        .spacing(6)
    };
    let (lateral, fundo) = (t.lateral, t.fundo);
    row![
        container(
            column![
                conversa(22.0, false),
                conversa(26.0, true),
                conversa(18.0, false)
            ]
            .spacing(3),
        )
        .padding(6)
        .width(56)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(lateral)),
            border: iced::border::rounded(iced::border::left(tema::RAIO)),
            ..Default::default()
        }),
        container(
            column![
                mensagem(t.destaque, 30.0, 82.0),
                mensagem(t.sucesso, 24.0, 58.0),
                space().height(Length::Fill),
                forma(Length::Fill, 13.0, 4.0, t.elevado),
            ]
            .spacing(9),
        )
        .padding(9)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(fundo)),
            border: iced::border::rounded(iced::border::right(tema::RAIO)),
            ..Default::default()
        }),
    ]
    .into()
}

fn cartao<'a>(info: &InfoTema, ativo: bool) -> Element<'a, TemaMsg> {
    let c = tema::cores();
    let marca: Element<'a, TemaMsg> = if ativo {
        container(
            container(crate::ui::efeitos::ico(
                icones::check(),
                13.0,
                c.sobre_destaque,
            ))
            .center(22)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.destaque)),
                border: iced::border::rounded(11),
                ..Default::default()
            }),
        )
        .width(Length::Fill)
        .align_x(Alignment::End)
        .padding(6)
        .into()
    } else {
        space().into()
    };
    let nome = text(info.nome.clone())
        .size(14)
        .font(if ativo { negrito() } else { tema::FONTE });
    column![
        // The ring is drawn by the button around the picture: it does not move
        // the layout when the theme is chosen.
        button(stack![miniatura(&info.cores), marca])
            .padding(3)
            .width(LARG)
            .height(ALT)
            .style(move |_, st| button::Style {
                background: None,
                border: iced::Border {
                    color: match (ativo, st) {
                        (true, _) => c.destaque,
                        (_, button::Status::Active) => c.forte,
                        _ => c.texto_fraco,
                    },
                    width: 2.0,
                    radius: (tema::RAIO + 3.0).into(),
                },
                ..Default::default()
            })
            .on_press(TemaMsg::Selecionar(info.id.clone())),
        nome,
    ]
    .spacing(6)
    .align_x(Alignment::Center)
    .into()
}

/// All the themes, three per line.
pub fn grade<'a>(temas: &[InfoTema], atual: &str) -> Element<'a, TemaMsg> {
    let mut linha = Row::new().spacing(14);
    for t in temas {
        linha = linha.push(cartao(t, t.id == atual));
    }
    linha.wrap().vertical_spacing(16).into()
}
