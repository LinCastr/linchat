//! The window that picks people or conversations from a list: title, search,
//! rows with a check box and a footer apart ("Adicionar às DMs", "Encaminhar para").

use crate::ui::fluido::{button, scrollable};
use iced::widget::{Column, checkbox, column, container, row, text};
use iced::{Alignment, Element, Length, Padding, Size};

use crate::{Msg, fraco, icones, negrito, tema, ui};

const MARGEM: f32 = 24.0;

pub struct Janela<'a> {
    pub titulo: &'a str,
    pub subtitulo: &'a str,
    pub busca: Element<'a, Msg>,
    pub linhas: Vec<Element<'a, Msg>>,
    /// Shown when there are no rows.
    pub vazio: &'a str,
    pub rodape: Element<'a, Msg>,
    /// How much of the window the footer takes.
    pub altura_do_rodape: f32,
    pub fecha: Msg,
    /// The app window, which the list has to fit in.
    pub app: Size,
}

impl<'a> Janela<'a> {
    pub fn cartao(self) -> Element<'a, Msg> {
        let c = tema::cores();
        let fecha = button(ui::efeitos::ico(icones::fechar(), 22.0, c.texto_medio))
            .padding(6)
            .style(tema::botao_icone(false, false))
            .on_press(self.fecha);
        let topo = column![
            row![
                column![
                    text(self.titulo).size(20).font(negrito()),
                    text(self.subtitulo).size(16).style(fraco),
                ]
                .spacing(4)
                .padding(Padding::ZERO.top(8))
                .width(Length::Fill),
                fecha,
            ],
            self.busca,
        ]
        .spacing(20)
        .padding(Padding::from([MARGEM - 8.0, MARGEM]).bottom(8));
        let lista: Element<'a, Msg> = if self.linhas.is_empty() {
            container(text(self.vazio).size(14).style(fraco))
                .center_x(Length::Fill)
                .padding([32, 0])
                .into()
        } else {
            Column::with_children(self.linhas)
                .padding([8.0, MARGEM - 8.0])
                .into()
        };
        // As tall as Discord's (800 px), less when the app is not.
        let sobra = (self.app.height - 48.0).min(800.0) - 142.0 - self.altura_do_rodape;
        container(column![
            topo,
            container(scrollable(lista).style(tema::rolagem)).max_height(sobra.max(120.0)),
            crate::linha_horizontal(),
            container(self.rodape).padding(MARGEM),
        ])
        .width(480)
        .style(tema::flutuante)
        .into()
    }
}

/// A row: picture, name, a line below it and the check box.
pub fn linha<'a>(
    foto: Element<'a, Msg>,
    nome: String,
    sub: String,
    marcada: bool,
    msg: Msg,
) -> Element<'a, Msg> {
    let sem_quebra = |t: String, tam: f32| crate::ui::uma_linha::uma_linha(t).size(tam);
    button(
        row![
            foto,
            container(column![
                sem_quebra(nome, 16.0).font(tema::media()),
                (!sub.is_empty()).then(|| sem_quebra(sub, 12.0).style(fraco)),
            ])
            .width(Length::Fill)
            .clip(true),
            checkbox(marcada).style(tema::caixa_de_marcar).size(20),
        ]
        .spacing(12)
        .height(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(48)
    .padding([0, 8])
    .style(tema::item_de_lista)
    .on_press(msg)
    .into()
}

/// The button of the footer, as wide as the window.
pub fn confirma<'a>(rotulo: String, msg: Option<Msg>) -> Element<'a, Msg> {
    button(
        container(text(rotulo).size(16).font(tema::media()))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(40)
    .padding(0)
    .style(tema::botao_primario)
    .on_press_maybe(msg)
    .into()
}
