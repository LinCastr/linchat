//! Files dragged onto the window: what is shown while they are over it, and
//! where they come from (winit tells nothing of this on Wayland).

use futures_util::sink::SinkExt;
use iced::widget::{column, container, row, svg, text};
use iced::{Alignment, Color, Element, Length};

use crate::{Msg, anim, icones, negrito, tema};
use smithay_clipboard::dnd::Event;

/// The window's identity for the entrance and exit animation.
pub const JANELA: &str = "solta";

pub fn eventos(_: &()) -> impl iced::futures::Stream<Item = Msg> + use<> {
    iced::stream::channel(
        8,
        |mut saida: iced::futures::channel::mpsc::Sender<Msg>| async move {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            smithay_clipboard::dnd::listen(move |e| {
                let _ = tx.send(e);
            });
            while let Some(e) = rx.recv().await {
                let m = match e {
                    Event::Enter => Msg::ArquivoPorCima(true),
                    Event::Leave => Msg::ArquivoPorCima(false),
                    Event::Drop(lista) => {
                        Msg::ArquivosSoltos(super::anexos::arquivos_da_lista(&lista))
                    }
                };
                let _ = saida.send(m).await;
            }
        },
    )
}

/// `conversa`: where the files go, `None` when none is open.
pub fn aviso<'a>(conversa: Option<&'a str>) -> Element<'a, Msg> {
    let c = tema::cores();
    let abre = anim::abertura(JANELA);
    let icone = |i: svg::Handle, lado: f32, giro: f32| {
        svg(i)
            .width(lado)
            .height(lado)
            .rotation(iced::Radians(giro * abre))
            .style(tema::icone_cor(c.sobre_destaque))
    };
    let icones = row![
        icone(icones::imagem(), 44.0, -0.26),
        icone(icones::arquivo(), 60.0, 0.0),
        icone(icones::musica(), 44.0, 0.26),
    ]
    .spacing(10)
    .align_y(Alignment::End);
    let (titulo, detalhe) = match conversa {
        Some(t) => (
            format!("Enviar para {t}"),
            "Dá para escrever junto antes de mandar.",
        ),
        None => (
            "Abra uma conversa".to_string(),
            "É para lá que os arquivos vão.",
        ),
    };
    let dentro = container(
        column![
            icones,
            column![
                text(titulo)
                    .size(20)
                    .font(negrito())
                    .align_x(Alignment::Center),
                text(detalhe).size(14).align_x(Alignment::Center),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        ]
        .spacing(18)
        .align_x(Alignment::Center),
    )
    .padding([26, 20])
    .width(Length::Fill)
    .style(move |_| container::Style {
        text_color: Some(c.sobre_destaque),
        border: iced::Border {
            color: Color {
                a: 0.45,
                ..c.sobre_destaque
            },
            width: 2.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    });
    container(dentro)
        .padding(10)
        .width(340)
        .style(move |_| container::Style {
            background: Some(c.destaque.into()),
            border: iced::border::rounded(12),
            ..tema::flutuante(&iced::Theme::Dark)
        })
        .into()
}
