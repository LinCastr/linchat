//! Efeitos de hover e entrada de janelas (ver `anim`). Só desenho: o estado
//! do tempo vive em `anim`, as telas leem o progresso ao desenhar.

use crate::ui::fluido::button;
use iced::widget::{container, mouse_area, svg, text, tooltip};
use iced::{Alignment, Background, Color, Element, Length, Padding};

use crate::{Msg, anim, tema};

/// Qual movimento o ícone faz quando o mouse entra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Efeito {
    Nenhum,
    /// Balança de um lado para o outro (mic, fone, GIF, atividades).
    Balanco,
    /// Dá uma volta (engrenagem).
    Giro,
    /// Troca por um emoji colorido sorteado a cada hover.
    EmojiAleatorio,
}

/// Avisa o relógio de animação quando o mouse entra/sai de `conteudo`.
pub fn com_hover<'a>(id: &str, conteudo: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    crate::ui::paira::paira(id, conteudo)
}

/// Linha do chat que não é mensagem de texto (aviso de chamada, cartão de app)
/// com o mesmo destaque de hover das mensagens, sem a barra de ações.
pub fn linha_com_hover<'a>(id: &str, conteudo: Element<'a, Msg>) -> Element<'a, Msg> {
    let c = tema::cores();
    let t = anim::t(id);
    com_hover(
        id,
        container(conteudo)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: (t > 0.01).then_some(Background::Color(tema::veu(c.texto, 0.03 * t))),
                ..Default::default()
            }),
    )
}

/// Botão de ícone da barra de controles, com efeito de hover.
pub fn botao_icone_anim<'a>(
    id: &'static str,
    icone: svg::Handle,
    ligado: bool,
    perigoso: bool,
    msg: Option<Msg>,
    efeito: Efeito,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let cor = if perigoso {
        c.perigo
    } else if ligado {
        tema::texto_forte()
    } else {
        // Clareia com o mouse em cima (o fundo e o contorno vêm do estilo).
        tema::mistura(c.texto_medio, c.texto, anim::t(id))
    };
    let miolo: Element<'a, Msg> = if efeito == Efeito::EmojiAleatorio && anim::dentro(id) {
        // Colorido enquanto o mouse está em cima; volta ao ícone ao sair.
        container(
            text(anim::emoji(id))
                .size(16)
                .font(crate::tema::FONTE_EMOJI),
        )
        .width(20)
        .height(20)
        .center_x(20)
        .center_y(20)
        .into()
    } else {
        let angulo = match efeito {
            Efeito::Balanco => anim::balanco(id),
            Efeito::Giro => anim::giro(id),
            _ => 0.0,
        };
        // 20 px com 6 de folga: os ícones preenchidos têm margem interna,
        // e assim o botão continua com o mesmo tamanho de antes (32 px).
        svg(icone)
            .width(20)
            .height(20)
            .rotation(iced::Radians(angulo))
            .style(tema::icone_cor(cor))
            .into()
    };
    let b = button(miolo)
        .padding(6)
        .style(tema::botao_icone(ligado, perigoso))
        .on_press_maybe(msg);
    com_hover(id, b)
}

/// Janela por cima do app: fundo escurece e o cartão sobe suavemente ao abrir.
/// `id` identifica a janela para a animação reiniciar a cada abertura.
pub fn janela<'a>(id: &str, conteudo: Element<'a, Msg>, escuridao: f32) -> Element<'a, Msg> {
    // Opaque: what is behind a window neither hovers nor shows its tooltip.
    iced::widget::opaque(veu_e_cartao(id, conteudo, escuridao))
}

fn veu_e_cartao<'a>(id: &str, conteudo: Element<'a, Msg>, escuridao: f32) -> Element<'a, Msg> {
    let p = anim::abertura(id);
    container(super::fluido::cresce(
        conteudo,
        anim::escala(id),
        (0.5, 0.5),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            0.0,
            0.0,
            0.0,
            escuridao * p,
        ))),
        ..Default::default()
    })
    .into()
}

/// Item de lista com fundo que faz transição suave ao passar o mouse.
pub fn item_suave(
    id: String,
    selecionado: bool,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let c = tema::cores();
        let mut t = anim::t(&id);
        if matches!(status, button::Status::Pressed) {
            t = 1.0;
        }
        let a = if selecionado { 0.12 } else { 0.0 }
            + 0.07 * t
            + if matches!(status, button::Status::Pressed) {
                0.05
            } else {
                0.0
            };
        button::Style {
            background: (a > 0.001).then_some(Background::Color(tema::veu(c.texto, a))),
            text_color: c.texto,
            border: iced::Border {
                radius: tema::RAIO.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

/// Ícone Lucide solto (cor sólida), para quem não é botão.
pub fn ico<'a, M: 'a>(icone: svg::Handle, tam: f32, cor: Color) -> Element<'a, M> {
    svg(icone)
        .width(tam)
        .height(tam)
        .style(tema::icone_cor(cor))
        .into()
}

/// Aviso curto no topo da janela ("Mensagem encaminhada!").
pub fn toast<'a>(texto: &'a str) -> Element<'a, Msg> {
    let c = tema::cores();
    let cartao = container(
        iced::widget::row![
            ico(crate::icones::encaminhar(), 16.0, c.texto_medio),
            text(texto).size(14),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([10, 16])
    .style(tema::flutuante);
    container(entrada_de("toast", cartao, (0.5, 0.0)))
        .width(Length::Fill)
        .padding(Padding {
            top: 56.0,
            ..Default::default()
        })
        .align_x(Alignment::Center)
        .into()
}

/// Envolve `conteudo` numa dica arredondada que aparece ao passar o mouse.
pub fn com_dica<'a>(
    conteudo: impl Into<Element<'a, Msg>>,
    texto: impl iced::widget::text::IntoFragment<'a>,
    posicao: tooltip::Position,
) -> Element<'a, Msg> {
    tooltip(
        conteudo,
        container(text(texto).size(12))
            .padding([5, 9])
            .style(tema::dica),
        posicao,
    )
    .gap(6)
    .into()
}

/// Escurece `conteudo` e mostra um lápis no centro quando o mouse está em cima
/// (foto e banner do editor de perfil). `raio` arredonda o escurecimento.
pub fn com_lapis<'a>(
    id: &str,
    conteudo: impl Into<Element<'a, Msg>>,
    raio: impl Into<iced::border::Radius>,
) -> Element<'a, Msg> {
    let raio = raio.into();
    let t = anim::t(id);
    let sobre: Element<'a, Msg> = if t > 0.01 {
        container(ico(
            crate::icones::lapis(),
            22.0,
            Color::from_rgba(1.0, 1.0, 1.0, t),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.55 * t))),
            border: iced::Border {
                radius: raio,
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    } else {
        iced::widget::space().into()
    };
    com_hover(id, iced::widget::stack![conteudo.into(), sobre])
}

/// Entrada de popup: cresce a partir do canto de onde ele saiu. `id` identifica
/// o popup (a animação recomeça a cada abertura). Respeita "reduzir animações".
pub fn entrada_de<'a>(
    id: &str,
    conteudo: impl Into<Element<'a, Msg>>,
    ancora: (f32, f32),
) -> Element<'a, Msg> {
    super::fluido::cresce(conteudo, anim::escala(id), ancora)
}

/// `entrada_de` a partir do canto de cima (menus abertos no mouse).
pub fn entrada<'a>(id: &str, conteudo: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    entrada_de(id, conteudo, (0.0, 0.0))
}

/// Popup by the mouse over an open window; a click outside sends `fecha`.
pub fn popup_no_mouse<'a>(
    id: &str,
    conteudo: Element<'a, Msg>,
    ponto: iced::Point,
    fecha: Msg,
) -> Element<'a, Msg> {
    let fundo = mouse_area(
        iced::widget::space()
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(fecha);
    let cartao = iced::widget::opaque(entrada(id, conteudo));
    iced::widget::opaque(iced::widget::stack![
        fundo,
        super::fluido::ao_lado(cartao, iced::Rectangle::new(ponto, iced::Size::ZERO))
    ])
}

/// Como `janela`, e clicar no fundo escurecido (fora do cartão) fecha com `fecha`.
pub fn janela_fechavel<'a>(
    id: &str,
    conteudo: Element<'a, Msg>,
    escuridao: f32,
    fecha: Msg,
) -> Element<'a, Msg> {
    // O cartão captura o clique (Nenhum) para o clique nele não subir até o fundo.
    let cartao = mouse_area(conteudo).on_press(Msg::Nenhum);
    iced::widget::opaque(mouse_area(veu_e_cartao(id, cartao.into(), escuridao)).on_press(fecha))
}

/// The screen `id` now shows something else: it slides into place.
pub fn trocou(id: &str) {
    anim::dispara(
        &format!("troca-{id}"),
        std::time::Duration::from_millis(260),
    );
}

/// Content that slides in from the right after `trocou(id)`.
pub fn troca<'a>(id: &str, conteudo: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    let p = anim::progresso(&format!("troca-{id}")).unwrap_or(1.0);
    super::fluido::desloca(conteudo, iced::Vector::new(32.0 * (1.0 - p).powi(3), 0.0))
}

/// Search field of a window or screen: darker than what is around it, magnifier
/// on the left, blue outline while typing and an X that clears it.
pub fn campo_de_busca<'a>(
    id: &'static str,
    dica: &str,
    valor: &str,
    ao_digitar: impl Fn(String) -> Msg + 'a,
    enviar: Option<Msg>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let limpa = (!valor.is_empty()).then(|| {
        super::fluido::button(ico(crate::icones::fechar(), 18.0, c.texto_medio))
            .padding(0)
            .style(tema::botao_transparente)
            .on_press(ao_digitar(String::new()))
            .into()
    });
    iced::widget::stack![
        iced::widget::text_input(dica, valor)
            .id(id)
            .on_input(ao_digitar)
            .on_submit_maybe(enviar)
            .padding(iced::Padding::from([9, 38]))
            .size(16)
            .style(tema::campo_escuro),
        container(
            iced::widget::row![
                ico(crate::icones::busca(), 18.0, c.texto_medio),
                iced::widget::space().width(Length::Fill),
            ]
            .extend(limpa)
        )
        .padding([0, 11])
        .center_y(Length::Fill),
    ]
    .into()
}

/// The small search field of a bar: the magnifier on the right becomes an X
/// that clears what was typed.
pub fn busca_da_barra<'a>(
    id: &'static str,
    dica: &str,
    valor: &str,
    ao_digitar: impl Fn(String) -> Msg + 'a,
    enviar: Option<Msg>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let fim: Element<'a, Msg> = if valor.is_empty() {
        ico(crate::icones::busca(), 16.0, c.texto_fraco)
    } else {
        super::fluido::button(ico(crate::icones::fechar(), 16.0, c.texto_medio))
            .padding(0)
            .style(tema::botao_transparente)
            .on_press(ao_digitar(String::new()))
            .into()
    };
    iced::widget::stack![
        iced::widget::text_input(dica, valor)
            .id(id)
            .on_input(ao_digitar)
            .on_submit_maybe(enviar)
            .padding(iced::Padding::from([7, 10]).right(32))
            .size(14)
            .style(tema::campo_da_barra),
        container(fim)
            .align_right(Length::Fill)
            .center_y(Length::Fill)
            .padding(iced::Padding::ZERO.right(10)),
    ]
    .into()
}

/// Title of a window and the X that closes it.
pub fn cabeca_de_janela<'a, M: Clone + 'a>(titulo: &'a str, fecha: M) -> Element<'a, M> {
    iced::widget::row![
        text(titulo).size(20).font(crate::negrito()),
        iced::widget::space().width(Length::Fill),
        super::fluido::button(ico(
            crate::icones::fechar(),
            18.0,
            tema::cores().texto_medio
        ))
        .padding(6)
        .style(tema::botao_icone(false, false))
        .on_press(fecha),
    ]
    .align_y(Alignment::Center)
    .into()
}

/// Nothing to list: icon, what is missing and, if any, what to do about it.
pub fn vazio<'a>(
    icone: svg::Handle,
    frase: &'a str,
    acao: Option<(&'a str, Msg)>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    container(
        iced::widget::column![
            container(ico(icone, 40.0, c.texto_fraco))
                .center(88)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.elevado)),
                    border: iced::border::rounded(44),
                    ..Default::default()
                }),
            text(frase).size(15).style(crate::fraco),
        ]
        .extend(acao.map(|(rotulo, msg)| {
            super::fluido::button(text(rotulo).size(14))
                .padding([9, 16])
                .style(tema::botao_primario)
                .on_press(msg)
                .into()
        }))
        .spacing(16)
        .align_x(Alignment::Center),
    )
    .center_x(Length::Fill)
    .padding([72, 16])
    .into()
}

/// Red counter: unread messages, requests waiting for an answer.
pub fn selo<'a>(n: usize) -> Element<'a, Msg> {
    let c = tema::cores();
    let n = if n > 99 { "99+".into() } else { n.to_string() };
    container(text(n).size(11).font(crate::negrito()))
        .padding([1, 7])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.perigo)),
            text_color: Some(Color::WHITE),
            border: iced::border::rounded(10),
            ..Default::default()
        })
        .into()
}

/// Tab or list item whose highlight glides from the previously selected one.
/// All the items of the same group share `grupo`.
pub fn com_marca<'a, M: 'a>(
    grupo: &str,
    ativa: bool,
    conteudo: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let c = tema::cores();
    let marca: Element<'a, M> = if ativa {
        super::fluido::viaja_e_cresce(
            format!("marca-{grupo}"),
            container(iced::widget::space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tema::veu(c.texto, 0.12))),
                    border: iced::border::rounded(tema::RAIO),
                    ..Default::default()
                }),
        )
    } else {
        iced::widget::space().into()
    };
    iced::widget::stack![conteudo.into()]
        .push_under(marca)
        .into()
}

const TROCA_ABA: std::time::Duration = std::time::Duration::from_millis(200);

/// The selected tab of the bar `id` changed: its underline grows again.
pub fn trocou_aba(id: &str) {
    anim::dispara(&format!("aba-{id}"), TROCA_ABA);
}

/// Text tabs with an underline that grows from the middle of the selected one.
pub fn abas<'a, T: Copy + PartialEq>(
    id: &str,
    opcoes: &[(&'static str, T)],
    ativa: T,
    ao_escolher: impl Fn(T) -> Msg,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let p = anim::progresso(&format!("aba-{id}")).unwrap_or(1.0);
    let p = 1.0 - (1.0 - p).powi(3);
    let mut linha = iced::widget::row![].spacing(24);
    for (rotulo, valor) in opcoes {
        let e_ativa = *valor == ativa;
        let largura = if e_ativa { (p * 1000.0) as u16 } else { 0 };
        let risco = container(iced::widget::space().height(2))
            .width(Length::FillPortion(largura.max(1)))
            .style(move |_| container::Style {
                background: (largura > 0).then_some(Background::Color(c.texto)),
                ..Default::default()
            });
        let lado = || iced::widget::space().width(Length::FillPortion((1000 - largura) / 2 + 1));
        // Layer over the button: it takes the button's width without asking for more.
        linha = linha.push(iced::widget::stack![
            super::fluido::button(text(*rotulo).size(14).font(crate::negrito()))
                .padding(iced::Padding {
                    bottom: 12.0,
                    ..Default::default()
                })
                .style(move |_, st| iced::widget::button::Style {
                    background: None,
                    text_color: match (e_ativa, st) {
                        (true, _) => c.texto,
                        (_, iced::widget::button::Status::Active) => c.texto_fraco,
                        _ => c.texto_medio,
                    },
                    ..Default::default()
                })
                .on_press(ao_escolher(*valor)),
            container(iced::widget::row![lado(), risco, lado()])
                .height(Length::Fill)
                .align_y(Alignment::End),
        ]);
    }
    iced::widget::column![
        linha,
        container(iced::widget::space().height(1))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.borda)),
                ..Default::default()
            }),
    ]
    .into()
}
