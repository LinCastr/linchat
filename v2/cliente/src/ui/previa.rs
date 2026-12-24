//! Prévia de perfil: o popup que abre ao clicar na foto ou no nome de quem
//! mandou uma mensagem (banner, foto, nome, status, bio e atalhos).

use crate::ui::fluido::button;
use iced::widget::{column, container, image, row, space, stack, text};
use iced::{Alignment, Background, Border, ContentFit, Element, Length, Padding};

use crate::api::{PerfilCompleto, StatusCustom};
use crate::ui::efeitos::ico;
use crate::ui::status::rotulo_status;
use crate::{Msg, avatar, fraco, icones, negrito, tema};

pub const LARGURA: f32 = 300.0;

pub struct DadosPrevia<'a> {
    pub uid: &'a str,
    pub nome: &'a str,
    pub usuario: Option<&'a str>,
    pub avatar: Option<&'a str>,
    pub banner: Option<&'a str>,
    pub cor: Option<iced::Color>,
    pub status: Option<&'a str>,
    pub bio: Option<&'a str>,
    pub custom: Option<&'a StatusCustom>,
    pub perfil: Option<&'a PerfilCompleto>,
    /// Conversation (id, name) where the person is in a call.
    pub chamada: Option<(String, String)>,
    /// É a minha própria conta? (some o botão de mensagem)
    pub sou_eu: bool,
    pub atividade: Option<crate::api::Atividade>,
    /// Column beside a direct conversation: no card, no message button, and
    /// what the small card leaves out (mutual friends, member since).
    pub coluna: bool,
    /// What is typed in the message field.
    pub texto: &'a str,
}

/// Up to three overlapping photos and how many friends we share.
fn em_comum<'a>(mutuos: &'a [crate::api::AmigoEmComum]) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut fotos = row![].spacing(-6.0);
    for m in mutuos.iter().take(3) {
        fotos = fotos.push(crate::ui::avatar::avatar_com(
            m.avatar.as_deref(),
            &m.uid,
            &m.name,
            18.0,
            None,
            c.lateral,
            None,
            false,
        ));
    }
    let rotulo = match mutuos.len() {
        1 => "1 amigo mútuo".to_string(),
        n => format!("{n} amigos mútuos"),
    };
    row![fotos, text(rotulo).size(12).style(fraco)]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
}

pub fn cartao<'a>(
    corpo: Element<'a, Msg>,
    escolha: &crate::cosmeticos::Escolha,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let fundo = crate::ui::loja::fundo_do_cartao(escolha);
    let cartao = container(crate::ui::loja::com_efeito(corpo, escolha))
        .width(LARGURA)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(fundo),
            text_color: Some(c.texto),
            border: Border {
                radius: tema::RAIO_GRANDE.into(),
                ..Default::default()
            },
            shadow: iced::Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 16.0,
            },
            ..Default::default()
        })
        .into();
    crate::ui::loja::com_moldura(cartao, escolha)
}

fn topo_redondo() -> iced::border::Radius {
    iced::border::Radius {
        top_left: tema::RAIO_GRANDE,
        top_right: tema::RAIO_GRANDE,
        ..Default::default()
    }
}

pub fn faixa<'a>(
    banner: Option<&str>,
    cor: iced::Color,
    altura: f32,
    interno: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let fundo: Element<'a, Msg> = match banner.and_then(avatar::handle_exibicao) {
        Some(h) => image(h)
            .width(Length::Fill)
            .height(altura)
            .content_fit(ContentFit::Cover)
            .border_radius(topo_redondo())
            .into(),
        None => container(space())
            .width(Length::Fill)
            .height(altura)
            .style(move |_| container::Style {
                background: Some(Background::Color(cor)),
                border: Border {
                    radius: topo_redondo(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into(),
    };
    stack![fundo, interno].into()
}

/// Speech balloon beside the picture with the custom status.
pub fn balao_status<'a>(sc: &StatusCustom) -> Element<'a, Msg> {
    let mut linha = row![].spacing(6).align_y(Alignment::Center);
    if !sc.emoji.is_empty() {
        linha = linha.push(text(sc.emoji.clone()).size(14).font(tema::FONTE_EMOJI));
    }
    if !sc.texto.is_empty() {
        linha = linha.push(text(sc.texto.clone()).size(13));
    }
    balao(linha.into())
}

fn balao<'a>(linha: Element<'a, Msg>) -> Element<'a, Msg> {
    let c = tema::cores();
    container(linha)
        .max_width(170)
        .padding([7, 12])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.forte)),
            text_color: Some(c.texto),
            border: iced::border::rounded(14),
            shadow: iced::Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.25),
                offset: iced::Vector::new(0.0, 2.0),
                blur_radius: 8.0,
            },
            ..Default::default()
        })
        .into()
}

/// Block inside the small card, one step above its background.
fn bloco<'a>(corpo: impl Into<Element<'a, Msg>>) -> container::Container<'a, Msg> {
    let c = tema::cores();
    container(corpo)
        .padding([10, 12])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(tema::veu(c.texto, 0.06))),
            border: iced::border::rounded(tema::RAIO),
            ..Default::default()
        })
}

/// "Coleção de jogos" with the first covers and how many are left.
pub fn colecao<'a>(listas: &crate::api::ListasJogos) -> Option<Element<'a, Msg>> {
    const MOSTRA: usize = 3;
    let c = tema::cores();
    let jogos: Vec<_> = listas
        .favorito
        .iter()
        .chain(&listas.gosto)
        .chain(&listas.quero)
        .collect();
    if jogos.is_empty() {
        return None;
    }
    let mut linha = row![text("Coleção de jogos").size(13).width(Length::Fill),]
        .spacing(5)
        .align_y(Alignment::Center);
    for j in jogos.iter().take(MOSTRA) {
        linha = linha.push(match avatar::handle_exibicao(&crate::api::capa_url(j.id)) {
            Some(h) => image(h)
                .width(26)
                .height(26)
                .content_fit(ContentFit::Cover)
                .border_radius(6)
                .into(),
            None => Element::from(
                container(ico(icones::controle(), 14.0, c.texto_medio))
                    .center(26)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.forte)),
                        border: iced::border::rounded(6),
                        ..Default::default()
                    }),
            ),
        });
    }
    if jogos.len() > MOSTRA {
        linha = linha.push(
            container(text(format!("+{}", jogos.len() - MOSTRA)).size(12))
                .center(26)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.forte)),
                    border: iced::border::rounded(6),
                    ..Default::default()
                }),
        );
    }
    Some(bloco(linha).into())
}

/// Round button over the banner.
fn botao_no_banner<'a>(
    icone: iced::widget::svg::Handle,
    dica: &'static str,
    msg: Msg,
) -> Element<'a, Msg> {
    crate::ui::efeitos::com_dica(
        button(ico(icone, 16.0, iced::Color::WHITE))
            .padding(8)
            .style(|_, st| button::Style {
                background: Some(Background::Color(iced::Color::from_rgba(
                    0.0,
                    0.0,
                    0.0,
                    if st == button::Status::Active {
                        0.5
                    } else {
                        0.75
                    },
                ))),
                border: iced::border::rounded(16),
                ..Default::default()
            })
            .on_press(msg),
        dica,
        iced::widget::tooltip::Position::Bottom,
    )
}

/// Small card of a person. `perfil` arrives a moment later from the server and
/// fills in badges, games and what they are doing.
pub fn previa<'a>(d: DadosPrevia<'a>) -> Element<'a, Msg> {
    const FOTO: f32 = 80.0;
    const FAIXA: f32 = 104.0;
    let c = tema::cores();
    let faz = |m: Msg| Msg::MenuFaz(Box::new(m));
    let cor = d
        .cor
        .unwrap_or_else(|| avatar::cor_da_pessoa(d.uid, d.avatar));
    let escolha = crate::cosmeticos::de(d.uid);
    let alvo = d.usuario.unwrap_or(d.nome).to_string();
    let ver_perfil = || faz(Msg::AbrePerfilUsuario(alvo.clone()));

    let mut no_banner = row![].spacing(8);
    if !d.sou_eu {
        let menu = Msg::AbreMenuPessoa {
            uid: d.uid.to_string(),
            usuario: d.usuario.map(str::to_string),
            nome: d.nome.to_string(),
        };
        no_banner = no_banner.extend(d.perfil.map(|p| {
            if p.amigo_de_mim {
                botao_no_banner(icones::usuario_ok(), "Amigos", menu.clone())
            } else {
                botao_no_banner(
                    icones::usuario_mais(),
                    "Adicionar aos amigos",
                    faz(Msg::EnviaPedidoAmigoPorNome(alvo.clone())),
                )
            }
        }));
        no_banner = no_banner.push(botao_no_banner(icones::reticencias(), "Mais", menu));
    }
    let clicavel = |e: Element<'a, Msg>| {
        button(e)
            .padding(0)
            .style(tema::botao_transparente)
            .on_press(ver_perfil())
    };
    let anel = if escolha.tema.is_some() {
        iced::Color::TRANSPARENT
    } else {
        c.elevado
    };
    let foto = container(crate::ui::avatar::avatar_com(
        d.avatar,
        d.uid,
        d.nome,
        FOTO,
        d.status,
        c.elevado,
        escolha.decoracao.as_ref().map(|x| x.arquivo.as_str()),
        true,
    ))
    .padding(5)
    .style(move |_| container::Style {
        background: Some(Background::Color(anel)),
        border: iced::border::rounded(FOTO),
        ..Default::default()
    });
    let mut topo = stack![
        column![
            clicavel(faixa(d.banner, cor, FAIXA, space().into())),
            space().height(48)
        ],
        container(no_banner)
            .width(Length::Fill)
            .align_x(Alignment::End)
            .padding(10),
        container(clicavel(foto.into())).padding(Padding {
            top: FAIXA - 45.0,
            left: 11.0,
            ..Default::default()
        }),
    ];
    let status = d
        .custom
        .filter(|s| !s.vencido() && !(s.texto.is_empty() && s.emoji.is_empty()))
        .map(balao_status);
    // On my own card the balloon opens the status window, even when empty.
    let status = if d.sou_eu && !d.coluna {
        let balao = status.unwrap_or_else(|| {
            balao(
                row![
                    ico(icones::mais_circulo(), 16.0, tema::texto_apagado()),
                    text("Adicionar status")
                        .size(14)
                        .color(tema::texto_apagado()),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
            )
        });
        Some(
            button(balao)
                .padding(0)
                .style(tema::botao_transparente)
                .on_press(faz(Msg::AbreStatusCustom))
                .into(),
        )
    } else {
        status
    };
    topo = topo.extend(status.map(|s| {
        container(s)
            .padding(Padding {
                top: FAIXA - 4.0,
                left: 108.0,
                ..Default::default()
            })
            .into()
    }));

    let mut usuario = row![].spacing(8).align_y(Alignment::Center);
    if let Some(u) = d.usuario {
        usuario = usuario.push(text(u.to_string()).size(13));
    }
    if let Some(p) = d.perfil.filter(|p| !p.insignias.is_empty()) {
        usuario = usuario.push(crate::ui::perfil::insignias(&p.insignias));
    } else if let Some(s) = d.status {
        usuario = usuario
            .push(text("•").size(13).style(fraco))
            .push(text(rotulo_status(s)).size(13).style(fraco));
    }
    let nome = button(crate::ui::nome::nome(
        d.nome,
        escolha.nome.as_ref(),
        20.0,
        c.texto,
        negrito(),
    ))
    .padding(0)
    .style(tema::botao_transparente)
    .on_press(ver_perfil());
    let mut corpo = column![column![nome, usuario].spacing(3)].spacing(12);
    if !d.sou_eu
        && let Some(p) = d.perfil.filter(|p| !p.mutuos.is_empty())
    {
        corpo = corpo.push(em_comum(&p.mutuos));
    }
    if let Some(b) = d.bio.filter(|b| !b.trim().is_empty()) {
        corpo = corpo.push(text(b.trim().to_string()).size(14));
    }
    corpo = corpo.extend(
        d.atividade
            .as_ref()
            .and_then(crate::ui::painel::bloco_atividade),
    );
    if d.coluna
        && let Some(ms) = d.perfil.and_then(|p| p.criada_em)
    {
        corpo = corpo.push(
            column![
                text("Membro desde").size(12).font(negrito()),
                text(crate::ui::perfil::data_membro(ms)).size(13),
            ]
            .spacing(4),
        );
    }
    // The full profile opens on the games.
    corpo = corpo.extend(d.perfil.and_then(|p| colecao(&p.listas)).map(|jogos| {
        button(jogos)
            .padding(0)
            .style(tema::item_de_lista)
            .on_press(ver_perfil())
            .into()
    }));
    if let Some((conversa, nome)) = d.chamada {
        corpo = corpo.push(bloco(
            column![
                row![
                    ico(icones::chamada(), 16.0, c.sucesso_forte),
                    column![
                        text("Em uma chamada").size(12).style(fraco),
                        text(nome).size(14).font(negrito()),
                    ],
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                button(text("Abrir chamada").size(13).center())
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(tema::botao_secundario)
                    .on_press(faz(Msg::AbreSala(conversa))),
            ]
            .spacing(10),
        ));
    }
    let margem = Padding {
        top: 4.0,
        right: 16.0,
        bottom: 16.0,
        left: 16.0,
    };
    if d.coluna {
        return column![topo, container(corpo).padding(margem)].into();
    }
    corpo = corpo.push(if d.sou_eu {
        Element::from(
            button(
                container(
                    row![
                        ico(icones::lapis(), 15.0, iced::Color::WHITE),
                        text("Editar perfil").size(14).font(tema::media())
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .center_x(Length::Fill),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(tema::botao_primario)
            .on_press(faz(Msg::AbreEditarPerfil)),
        )
    } else if d.perfil.is_some_and(|p| !p.amigo_de_mim) {
        // Direct conversations are only between friends.
        button(
            text("Adicionar amigo")
                .size(14)
                .font(tema::media())
                .width(Length::Fill)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 12])
        .style(tema::botao_primario)
        .on_press(faz(Msg::EnviaPedidoAmigoPorNome(alvo.clone())))
        .into()
    } else {
        // Enter opens the direct conversation and sends it there.
        iced::widget::text_input(&format!("Conversar com @{}", d.nome), d.texto)
            .on_input(Msg::DigitaNaPrevia)
            .on_submit(Msg::EnviaDaPrevia {
                uid: d.uid.to_string(),
                nome: d.nome.to_string(),
            })
            .size(14)
            .padding([13, 16])
            .style(|t, st| iced::widget::text_input::Style {
                background: Background::Color(tema::veu(tema::cores().texto, 0.06)),
                border: iced::border::rounded(tema::RAIO),
                ..tema::campo(t, st)
            })
            .into()
    });
    cartao(
        column![topo, container(corpo).padding(margem)].into(),
        &escolha,
    )
}

/// Prévia de um app (o bot do Wordle).
pub fn previa_app<'a>(nome: &'a str) -> Element<'a, Msg> {
    let c = tema::cores();
    let faixa_app = faixa(None, c.palco, 64.0, space().into());
    let logo = container(ico(icones::grade(), 30.0, c.texto))
        .padding(12)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.elevado)),
            border: Border {
                color: c.lateral,
                width: 4.0,
                radius: 40.0.into(),
            },
            ..Default::default()
        });
    let topo = column![faixa_app, space().height(30)];
    let foto = container(logo).padding(Padding {
        top: 24.0,
        left: 14.0,
        ..Default::default()
    });
    let selo = container(
        text("APP")
            .size(10)
            .font(negrito())
            .color(iced::Color::WHITE),
    )
    .padding([1, 5])
    .style(move |_| container::Style {
        background: Some(Background::Color(c.destaque)),
        border: Border {
            radius: 3.0.into(),
            ..Default::default()
        },
        ..Default::default()
    });
    let info = column![
        row![text(nome).size(17).font(negrito()), selo]
            .spacing(8)
            .align_y(Alignment::Center),
        text("Aplicativo do chat").size(12).style(fraco),
        space().height(6),
        text("Adivinhe a palavra de 5 letras em 6 tentativas. Uma palavra nova por dia, igual para todo mundo.")
            .size(13),
    ]
    .spacing(2);
    cartao(
        column![
            stack![topo, foto],
            container(info).padding([6, 14]),
            space().height(10)
        ]
        .into(),
        &crate::cosmeticos::Escolha::default(),
    )
}
