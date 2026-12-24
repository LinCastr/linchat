//! Módulo de layouts e densidade da interface gráfica do Linchat.
//!
//! Implementa os 5 arranjos de chamada da v1 (Clássico, Chat ao lado, Vídeo cheio,
//! Lista à direita e Só chat) e 2 níveis de densidade visual (Confortável e Compacta).

use crate::ui::fluido::button;
use iced::widget::{Column, Row, column, container, row, space, text};
use iced::{Alignment, Element, Length};
use serde::{Deserialize, Serialize};

use crate::{Msg, fraco, negrito, tema};

/// Densidade de espaçamento visual da interface do aplicativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Densidade {
    #[default]
    Confortavel,
    Compacta,
}

impl Densidade {
    pub const TODAS: [Self; 2] = [Self::Confortavel, Self::Compacta];

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Confortavel => "Confortável",
            Self::Compacta => "Compacta",
        }
    }

    pub fn descricao(self) -> &'static str {
        match self {
            Self::Confortavel => "Mais espaço entre as mensagens",
            Self::Compacta => "Mais mensagens na tela",
        }
    }

    /// Largura da barra lateral de participantes da sala em pixels.
    #[allow(dead_code)]
    pub fn largura_sidebar(self) -> f32 {
        match self {
            Self::Confortavel => 248.0,
            Self::Compacta => 208.0,
        }
    }

    /// Dimensão do diâmetro do avatar ou bolinha de status dos participantes.
    #[allow(dead_code)]
    pub fn tamanho_avatar_pessoa(self) -> f32 {
        match self {
            Self::Confortavel => 32.0,
            Self::Compacta => 26.0,
        }
    }

    /// Espaçamento vertical entre mensagens no histórico do chat.
    pub fn espacamento_mensagens(self) -> u32 {
        match self {
            // Mensagens seguidas quase coladas, como no Discord; o respiro
            // entre pessoas diferentes vem do padding do cabeçalho.
            Self::Confortavel => 2,
            Self::Compacta => 0,
        }
    }

    /// Padding interno de cada balão de mensagem do chat.
    #[allow(dead_code)]
    pub fn padding_mensagem(self) -> [u16; 2] {
        match self {
            Self::Confortavel => [4, 8],
            Self::Compacta => [2, 6],
        }
    }
}

/// Two cards with a few message lines drawn at each spacing.
pub fn seletor_densidade<'a>(atual: Densidade) -> Element<'a, Msg> {
    let c = tema::cores();
    let barra = |larg: f32, alt: f32, raio: f32, cor| {
        container(space().width(larg).height(alt)).style(move |_| container::Style {
            background: Some(iced::Background::Color(cor)),
            border: iced::border::rounded(raio),
            ..Default::default()
        })
    };
    let mut linha = Row::new().spacing(14);
    for d in Densidade::TODAS {
        let ativa = d == atual;
        let (foto, vao, quantas) = match d {
            Densidade::Confortavel => (22.0, 12, 2),
            Densidade::Compacta => (15.0, 6, 3),
        };
        let mut desenho = Column::new().spacing(vao);
        for i in 0..quantas {
            desenho = desenho.push(
                row![
                    barra(foto, foto, foto / 2.0, c.texto_fraco),
                    column![
                        barra(46.0, 5.0, 2.5, c.texto_medio),
                        barra(130.0 - 26.0 * i as f32, 5.0, 2.5, c.texto_fraco),
                    ]
                    .spacing(5),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
            );
        }
        linha = linha.push(
            button(
                column![
                    container(desenho).height(62).align_y(Alignment::Center),
                    text(d.rotulo()).size(15).font(negrito()),
                    text(d.descricao()).size(13).style(fraco),
                ]
                .spacing(4),
            )
            .width(Length::FillPortion(1))
            .padding(14)
            .style(move |_, st| button::Style {
                background: Some(iced::Background::Color(match st {
                    button::Status::Active => c.elevado,
                    _ => c.forte,
                })),
                text_color: c.texto,
                border: iced::Border {
                    color: if ativa {
                        c.destaque
                    } else {
                        iced::Color::TRANSPARENT
                    },
                    width: 2.0,
                    radius: tema::RAIO_GRANDE.into(),
                },
                ..Default::default()
            })
            .on_press(Msg::SelecionaDensidade(d)),
        );
    }
    linha.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testa_larguras_e_dimensoes_densidade() {
        assert_eq!(Densidade::Confortavel.largura_sidebar(), 248.0);
        assert_eq!(Densidade::Compacta.largura_sidebar(), 208.0);
        assert!(
            Densidade::Compacta.tamanho_avatar_pessoa()
                < Densidade::Confortavel.tamanho_avatar_pessoa()
        );
        assert!(
            Densidade::Compacta.espacamento_mensagens()
                < Densidade::Confortavel.espacamento_mensagens()
        );
    }
}
