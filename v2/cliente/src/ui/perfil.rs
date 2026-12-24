//! Módulo de perfil próprio e visualização de perfis alheios (S5).

use crate::ui::fluido::{button, scrollable};
use iced::widget::{column, container, image, row, space, stack, svg, text, text_input};
use iced::{Alignment, Color, ContentFit, Element, Length};

use crate::api::{CartaoPerfil, PerfilCompleto};
use crate::{Msg, fraco, icones, negrito, tema, texto_perigo};

/// Paleta de cores predefinidas para nome e perfil.
pub const CORES_PALETA: &[(&str, &str)] = &[
    ("Padrão", ""),
    ("Azul", "#3b82f6"),
    ("Verde", "#10b981"),
    ("Roxo", "#8b5cf6"),
    ("Dourado", "#f59e0b"),
    ("Vermelho", "#ef4444"),
    ("Rosa", "#ec4899"),
    ("Ciano", "#06b6d4"),
];

pub use crate::tema::parse_hex as parse_hex_color;

/// Estado do formulário de edição do próprio perfil e segurança.
#[derive(Debug, Clone, Default)]
pub struct EdicaoPerfil {
    pub nome: String,
    pub bio: String,
    pub cor: Option<String>,
    pub status: String,
    pub salvando: bool,
    pub erro: Option<String>,
    pub sucesso: Option<String>,
    // Troca de senha
    pub senha_atual: String,
    pub senha_nova: String,
    pub senha_nova_confirma: String,
    pub trocando_senha: bool,
    // Apagar conta
    pub confirma_apagar: bool,
    pub senha_apagar: String,
    pub apagando: bool,
    /// Listas de jogos do perfil (favorito, gosto, quero jogar) e a busca.
    pub jogos: crate::ui::jogos_perfil::EdicaoJogos,
}

/// Como o perfil aberto se relaciona comigo.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Relacao {
    Eu,
    Amigo,
    PedidoEnviado,
    PedidoRecebido,
    Nenhuma,
}

/// Tabs on the right side of the profile window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AbaVer {
    #[default]
    Jogos,
    Atividade,
    Mural,
}

/// Window of someone's profile (or mine).
#[derive(Debug, Clone, Default)]
pub struct EstadoVerPerfil {
    pub aba: AbaVer,
    pub recados: Vec<crate::api::Recado>,
    pub carregando: bool,
    pub rascunho: String,
    pub erro: Option<String>,
}

fn data_curta(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%d/%m/%Y")
                .to_string()
        })
        .unwrap_or_default()
}

/// "1 de set. de 2026".
pub fn data_membro(ms: i64) -> String {
    use chrono::Datelike;
    const MESES: [&str; 12] = [
        "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
        "dez.",
    ];
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.with_timezone(&chrono::Local))
        .map(|d| {
            format!(
                "{} de {} de {}",
                d.day(),
                MESES[d.month0() as usize],
                d.year()
            )
        })
        .unwrap_or_default()
}

fn aviso_so_amigos<'a>(texto: &'static str) -> Element<'a, Msg> {
    vazio(icones::amigos(), texto)
}

/// Empty state of a tab: big faded icon and one line.
fn vazio<'a>(icone: svg::Handle, texto: &'static str) -> Element<'a, Msg> {
    let c = tema::cores();
    container(
        column![
            crate::ui::efeitos::ico(icone, 40.0, c.forte),
            text(texto).size(14).style(fraco).center(),
        ]
        .spacing(12)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([56, 24])
    .align_x(Alignment::Center)
    .into()
}

/// Block of the profile window: title, optional hint and content.
pub(crate) fn bloco_perfil<'a>(
    titulo: String,
    dica: Option<String>,
    corpo: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut cab = column![text(titulo).size(14).font(negrito())].spacing(1);
    if let Some(d) = dica {
        cab = cab.push(text(d).size(12).style(fraco));
    }
    container(column![cab, corpo].spacing(12))
        .padding(16)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(c.elevado)),
            border: iced::border::rounded(tema::RAIO_GRANDE),
            ..Default::default()
        })
        .into()
}

/// Icon and color of each badge the server knows how to give.
fn icone_insignia(id: &str) -> (svg::Handle, Color) {
    match id {
        "veterano" => (icones::escudo_ok(), Color::from_rgb8(0x5b, 0xb8, 0xff)),
        "dono-de-grupo" => (icones::coroa(), Color::from_rgb8(0xf0, 0xb2, 0x32)),
        "colecionador" => (icones::controle(), Color::from_rgb8(0xb4, 0x8c, 0xff)),
        "wordle" => (icones::grade_3x3(), Color::from_rgb8(0x4f, 0xc7, 0x7a)),
        "popular" => (icones::amigos(), Color::from_rgb8(0xff, 0x7a, 0xb8)),
        _ => (icones::estrela(), Color::from_rgb8(0xf0, 0xb2, 0x32)),
    }
}

/// Row of badges in a dark pill; the name shows up on hover.
pub(crate) fn insignias<'a>(lista: &'a [crate::api::Insignia]) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut linha = row![].spacing(6).align_y(Alignment::Center);
    for i in lista {
        let (icone, cor) = icone_insignia(&i.id);
        let cor = if tema::luminancia(c.fundo) > 0.5 {
            tema::mistura(cor, Color::BLACK, 0.3)
        } else {
            cor
        };
        let mut dica = column![text(&i.nome).size(12).font(negrito())].spacing(1);
        if !i.detalhe.is_empty() {
            dica = dica.push(text(&i.detalhe).size(11).style(fraco));
        }
        linha = linha.push(
            iced::widget::tooltip(
                crate::ui::efeitos::ico(icone, 17.0, cor),
                container(dica).padding([6, 10]).style(tema::dica),
                iced::widget::tooltip::Position::Top,
            )
            .gap(8),
        );
    }
    container(linha)
        .padding([4, 7])
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(tema::veu(c.texto, 0.07))),
            border: iced::border::rounded(tema::RAIO),
            ..Default::default()
        })
        .into()
}

/// Big profile window: a loose card with who the person is on the left, and
/// games, activity and wall in tabs on the right.
pub fn modal_perfil_usuario<'a>(
    perfil: &'a PerfilCompleto,
    relacao: Relacao,
    ver: &'a EstadoVerPerfil,
    meu_uid: &'a str,
    foto_de: &dyn Fn(&str) -> Option<String>,
) -> Element<'a, Msg> {
    use crate::ui::efeitos;
    const LARG_CARTAO: f32 = 344.0;
    const ALT: f32 = 640.0;
    const MARGEM: f32 = 32.0;
    const ALT_BANNER: f32 = 124.0;
    const FOTO: f32 = 104.0;

    let cartao: &CartaoPerfil = perfil;
    let c = tema::cores();
    let cor_perfil = cartao
        .cor
        .as_deref()
        .and_then(parse_hex_color)
        .unwrap_or_else(|| crate::avatar::cor_da_pessoa(&cartao.uid, cartao.avatar.as_deref()));
    let status_str = cartao.status.as_deref().unwrap_or("online");
    let escolha = crate::cosmeticos::de(&cartao.uid);
    let topo_redondo = iced::border::top(tema::RAIO_GRANDE);

    // --- Card -----------------------------------------------------------------
    let fundo_banner: Element<'a, Msg> = match cartao
        .banner_url
        .as_deref()
        .and_then(crate::avatar::handle_exibicao)
    {
        Some(h) => image(h)
            .width(Length::Fill)
            .height(ALT_BANNER)
            .content_fit(ContentFit::Cover)
            .border_radius(topo_redondo)
            .into(),
        None => container(space())
            .width(Length::Fill)
            .height(ALT_BANNER)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(cor_perfil)),
                border: iced::Border {
                    radius: topo_redondo,
                    ..Default::default()
                },
                ..Default::default()
            })
            .into(),
    };
    let abre_foto = |conteudo: Element<'a, Msg>, url: Option<&String>, titulo: String| match url
        .filter(|u| !u.trim().is_empty())
    {
        Some(url) => button(conteudo)
            .padding(0)
            .style(tema::botao_transparente)
            .on_press(Msg::AbreFoto {
                url: url.clone(),
                titulo,
            })
            .into(),
        None => conteudo,
    };
    let banner = abre_foto(
        fundo_banner,
        cartao.banner_url.as_ref(),
        format!("Banner de {}", cartao.name),
    );
    // The ring around the picture is the card's own color, so it looks cut out
    // of the banner; with a themed (gradient) card it would show as a disc.
    let anel = if escolha.tema.is_some() {
        Color::TRANSPARENT
    } else {
        c.elevado
    };
    let foto = abre_foto(
        container(crate::ui::avatar::avatar_com(
            cartao.avatar.as_deref(),
            &cartao.uid,
            &cartao.name,
            FOTO,
            Some(status_str),
            c.elevado,
            escolha.decoracao.as_ref().map(|x| x.arquivo.as_str()),
            true,
        ))
        .padding(6)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(anel)),
            border: iced::border::rounded(FOTO),
            ..Default::default()
        })
        .into(),
        cartao.avatar.as_ref(),
        format!("Avatar de {}", cartao.name),
    );
    let topo = stack![
        column![banner, space().height(62)],
        container(foto).padding(iced::Padding {
            top: ALT_BANNER - 58.0,
            left: 18.0,
            ..Default::default()
        }),
    ];

    let mut usuario = row![text(&cartao.usuario).size(14)]
        .spacing(6)
        .align_y(Alignment::Center);
    if cartao.em_chamada {
        usuario = usuario
            .push(text("•").size(14).style(fraco))
            .push(efeitos::ico(icones::chamada(), 13.0, c.sucesso_forte))
            .push(text("Em uma chamada").size(13).color(c.sucesso_forte));
    } else {
        usuario = usuario.push(text("•").size(14).style(fraco)).push(
            text(crate::ui::status::rotulo_status(status_str))
                .size(13)
                .style(fraco),
        );
    }
    let mut info = column![
        crate::ui::nome::nome(
            &cartao.name,
            escolha.nome.as_ref(),
            24.0,
            c.texto,
            negrito()
        ),
        usuario,
    ]
    .spacing(3);
    if !perfil.insignias.is_empty() {
        info = info
            .push(space().height(4))
            .push(insignias(&perfil.insignias));
    }

    let com_icone = |icone: svg::Handle, rotulo: &'static str, cor: Color| {
        row![efeitos::ico(icone, 16.0, cor), text(rotulo).size(14)]
            .spacing(8)
            .align_y(Alignment::Center)
    };
    let principal: Element<'a, Msg> = match relacao {
        Relacao::Eu => button(com_icone(icones::lapis(), "Editar perfil", Color::WHITE))
            .padding([8, 14])
            .style(tema::botao_primario)
            .on_press(Msg::AbreEditarPerfil)
            .into(),
        _ => button(com_icone(icones::mensagem(), "Mensagem", Color::WHITE))
            .padding([8, 14])
            .style(tema::botao_primario)
            .on_press(Msg::AbreDm {
                uid: cartao.uid.clone(),
                nome: cartao.name.clone(),
                ligar: false,
            })
            .into(),
    };
    let quadrado = |icone: svg::Handle, dica: &'static str, msg: Option<Msg>| {
        efeitos::com_dica(
            button(efeitos::ico(icone, 18.0, c.texto))
                .padding([8, 9])
                .style(tema::botao_secundario)
                .on_press_maybe(msg),
            dica,
            iced::widget::tooltip::Position::Top,
        )
    };
    let mut acoes = row![principal].spacing(8).align_y(Alignment::Center);
    match relacao {
        Relacao::Eu => {
            acoes = acoes.push(quadrado(
                icones::brilho(),
                "Personalizar perfil",
                Some(Msg::AbreLoja(None)),
            ));
        }
        Relacao::Nenhuma => {
            acoes = acoes.push(quadrado(
                icones::usuario_mais(),
                "Adicionar aos amigos",
                Some(Msg::EnviaPedidoAmigoPorNome(cartao.usuario.clone())),
            ));
        }
        Relacao::PedidoEnviado => {
            acoes = acoes.push(quadrado(icones::relogio(), "Pedido enviado", None));
        }
        Relacao::PedidoRecebido => {
            acoes = acoes.push(quadrado(
                icones::relogio(),
                "Pedido recebido: responda em Amigos",
                None,
            ));
        }
        Relacao::Amigo => {}
    }
    acoes = acoes.push(quadrado(
        icones::reticencias(),
        "Mais",
        Some(Msg::AbreMenuPessoa {
            uid: cartao.uid.clone(),
            usuario: Some(cartao.usuario.clone()),
            nome: cartao.name.clone(),
        }),
    ));

    let rotulo = |t: &'static str| text(t).size(12).style(fraco);
    let mut sobre = column![].spacing(18);
    if let Some(b) = cartao.bio.as_deref().filter(|b| !b.trim().is_empty()) {
        sobre = sobre.push(column![rotulo("Bio"), text(b.trim()).size(14)].spacing(4));
    }
    if let Some(ms) = perfil.criada_em {
        sobre =
            sobre.push(column![rotulo("Membro desde"), text(data_membro(ms)).size(14)].spacing(4));
    }
    if perfil.amigo_de_mim && relacao != Relacao::Eu && !perfil.mutuos.is_empty() {
        let mut lista = column![].spacing(2);
        for m in &perfil.mutuos {
            lista = lista.push(
                button(
                    row![
                        crate::ui::avatar::avatar_com(
                            m.avatar.as_deref(),
                            &m.uid,
                            &m.name,
                            28.0,
                            None,
                            c.elevado,
                            None,
                            false,
                        ),
                        text(&m.name).size(14),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([5, 6])
                .width(Length::Fill)
                .style(tema::item_de_lista)
                .on_press(Msg::AbrePerfilUsuario(m.usuario.clone())),
            );
        }
        sobre = sobre.push(
            column![
                text(format!("Amigos em comum: {}", perfil.mutuos.len()))
                    .size(12)
                    .style(fraco),
                lista
            ]
            .spacing(6),
        );
    }

    let miolo = scrollable(container(column![info, acoes, sobre].spacing(18)).padding(
        iced::Padding {
            top: 2.0,
            right: 24.0,
            bottom: 24.0,
            left: 24.0,
        },
    ))
    .style(tema::rolagem)
    .height(Length::Fill);
    let fundo = crate::ui::loja::fundo_do_cartao(&escolha);
    let cartao_solto: Element<'a, Msg> = container(crate::ui::loja::com_efeito(
        column![topo, miolo].height(Length::Fill).into(),
        &escolha,
    ))
    .width(LARG_CARTAO)
    .height(Length::Fill)
    .clip(true)
    .style(move |_| container::Style {
        background: Some(fundo),
        border: iced::border::rounded(tema::RAIO_GRANDE),
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.25),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 18.0,
        },
        ..Default::default()
    })
    .into();

    // --- Tabs -------------------------------------------------------------------
    let painel: Element<'a, Msg> = if !perfil.amigo_de_mim {
        aviso_so_amigos("Jogos, mural e amigos em comum aparecem só para amigos.")
    } else {
        match ver.aba {
            AbaVer::Jogos => crate::ui::jogos_perfil::blocos(&perfil.listas, false),
            AbaVer::Atividade => aba_atividade(perfil),
            AbaVer::Mural => aba_mural(perfil, ver, relacao == Relacao::Eu, meu_uid, foto_de),
        }
    };
    let direita = column![
        efeitos::abas(
            "perfil",
            &[
                ("Jogos", AbaVer::Jogos),
                ("Atividade", AbaVer::Atividade),
                ("Mural", AbaVer::Mural),
            ],
            ver.aba,
            Msg::TrocaAbaVerPerfil,
        ),
        scrollable(container(painel).padding(iced::Padding {
            top: 16.0,
            right: 14.0,
            bottom: 24.0,
            left: 0.0,
        }))
        .style(tema::rolagem)
        .height(Length::Fill),
    ]
    .width(Length::Fill);

    let fechar = container(
        button(efeitos::ico(icones::fechar(), 18.0, c.texto_medio))
            .padding(7)
            .style(tema::botao_secundario)
            .on_press(Msg::FechaModalPerfil),
    )
    .width(Length::Fill)
    .align_x(Alignment::End)
    .padding(10);

    let corpo = row![
        container(cartao_solto).padding(iced::Padding {
            top: MARGEM,
            right: 0.0,
            bottom: MARGEM,
            left: MARGEM,
        }),
        container(direita)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: MARGEM + 6.0,
                right: 26.0,
                bottom: 0.0,
                left: 28.0,
            }),
    ];
    let janela: Element<'a, Msg> = container(stack![corpo, fechar])
        .width(940)
        .height(ALT)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(c.fundo)),
            text_color: Some(c.texto),
            border: iced::border::rounded(16),
            shadow: tema::sombra(),
            ..Default::default()
        })
        .into();
    // The frame sits on top of the card's upper edge and may spill out of the
    // window, so it lives outside the window's clip.
    let area_do_cartao: Element<'a, Msg> =
        space().width(LARG_CARTAO).height(ALT - 2.0 * MARGEM).into();
    stack![
        janela,
        container(crate::ui::loja::com_moldura(area_do_cartao, &escolha)).padding(iced::Padding {
            top: MARGEM,
            left: MARGEM,
            ..Default::default()
        })
    ]
    .into()
}

fn aba_atividade<'a>(perfil: &'a PerfilCompleto) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut col = column![].spacing(12).width(Length::Fill);
    let agora = perfil
        .cartao
        .atividade
        .as_ref()
        .and_then(crate::ui::painel::bloco_atividade);
    if agora.is_none() && perfil.jogos.is_empty() {
        return vazio(icones::controle(), "Nada por aqui ainda.");
    }
    if let Some(bloco) = agora {
        col = col.push(bloco);
    }
    if !perfil.jogos.is_empty() {
        let mut lista = column![].spacing(2);
        for j in perfil.jogos.iter().take(30) {
            lista = lista.push(
                container(
                    row![
                        container(crate::ui::efeitos::ico(
                            icones::controle(),
                            18.0,
                            c.texto_medio
                        ))
                        .padding(9)
                        .style(move |_| container::Style {
                            background: Some(iced::Background::Color(c.forte)),
                            border: iced::border::rounded(tema::RAIO),
                            ..Default::default()
                        }),
                        column![
                            text(&j.nome).size(14).font(negrito()),
                            text(format!(
                                "Última vez em {} · {} dia{}",
                                data_curta(j.ultima),
                                j.dias,
                                if j.dias == 1 { "" } else { "s" }
                            ))
                            .size(12)
                            .style(fraco),
                        ]
                        .spacing(1),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([6, 0]),
            );
        }
        col = col.push(bloco_perfil(
            "Jogados recentemente".into(),
            None,
            lista.into(),
        ));
    }
    col.into()
}

fn aba_mural<'a>(
    perfil: &'a PerfilCompleto,
    ver: &'a EstadoVerPerfil,
    sou_dono: bool,
    meu_uid: &'a str,
    foto_de: &dyn Fn(&str) -> Option<String>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let enviar = (!ver.rascunho.trim().is_empty()).then_some(Msg::EnviaRecado);
    let convite = if sou_dono {
        "Escreva no seu mural".to_string()
    } else {
        format!("Deixe um recado para {}", perfil.cartao.name)
    };
    let mut col = column![
        row![
            text_input(&convite, &ver.rascunho)
                .on_input(Msg::RascunhoRecado)
                .on_submit_maybe(enviar.clone())
                .padding([10, 12])
                .size(14)
                .style(tema::campo),
            button(crate::ui::efeitos::ico(
                icones::enviar(),
                18.0,
                Color::WHITE
            ))
            .padding([10, 12])
            .style(tema::botao_primario)
            .on_press_maybe(enviar),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    ]
    .spacing(10);
    if let Some(e) = &ver.erro {
        col = col.push(text(e).size(12).style(texto_perigo));
    }
    if ver.carregando {
        return col.push(text("Carregando…").size(13).style(fraco)).into();
    }
    if ver.recados.is_empty() {
        return col
            .push(vazio(icones::mensagem(), "Nenhum recado ainda."))
            .into();
    }
    for r in &ver.recados {
        let mut linha = row![
            crate::ui::avatar::avatar_com(
                foto_de(&r.de).as_deref(),
                &r.de,
                &r.de_nome,
                36.0,
                None,
                c.elevado,
                None,
                false,
            ),
            column![
                row![
                    text(&r.de_nome).size(14).font(negrito()),
                    text(data_curta(r.ts)).size(11).style(fraco),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(&r.texto).size(14),
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(12);
        if sou_dono || r.de == meu_uid {
            linha = linha.push(
                button(crate::ui::efeitos::ico(
                    icones::lixeira(),
                    15.0,
                    c.texto_fraco,
                ))
                .padding(5)
                .style(tema::item_de_lista)
                .on_press(Msg::ApagaRecado(r.id.clone())),
            );
        }
        col = col.push(
            container(linha)
                .padding(12)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(iced::Background::Color(c.elevado)),
                    border: iced::border::rounded(tema::RAIO_GRANDE),
                    ..Default::default()
                }),
        );
    }
    col.into()
}

/// Longest bio the server keeps.
const MAX_BIO: usize = 140;

fn rotulo_campo<'a>(t: &'static str) -> iced::widget::Text<'a> {
    text(t).size(14).font(negrito())
}

/// The fields of the profile editor. The live card is drawn beside it by the
/// window (`cartao_do_editor`) and the save bar under it (`barra_de_salvar`).
pub fn editor_perfil<'a>(
    ctx: &crate::ui::configuracoes::ContextoConfiguracoes<'a>,
    ed: &'a EdicaoPerfil,
) -> Element<'a, Msg> {
    use crate::ui::efeitos::ico;

    let atual = ed.cor.as_deref().unwrap_or("");
    let mut paleta = row![].spacing(8).align_y(Alignment::Center);
    for &(nome, hex) in CORES_PALETA {
        let marcada = atual.eq_ignore_ascii_case(hex);
        let cor = parse_hex_color(hex).unwrap_or_else(|| tema::cor_de_avatar(ctx.uid));
        let miolo: Element<'a, Msg> = if marcada {
            ico(icones::check(), 16.0, tema::sobre_contraste(cor))
        } else {
            space().into()
        };
        paleta = paleta.push(crate::ui::efeitos::com_dica(
            button(container(miolo).center(32))
                .padding(0)
                .style(move |_, st| button::Style {
                    background: Some(iced::Background::Color(match st {
                        button::Status::Active => cor,
                        _ => tema::mistura(cor, Color::WHITE, 0.18),
                    })),
                    border: iced::border::rounded(tema::RAIO),
                    ..Default::default()
                })
                .on_press(Msg::EscolheCorPerfil(hex.to_string())),
            nome,
            iced::widget::tooltip::Position::Top,
        ));
    }

    let midia = |titulo: &'static str, avatar: bool, tem: bool| {
        let mut botoes = row![
            button(text("Alterar").size(13))
                .padding([7, 14])
                .style(tema::botao_primario)
                .on_press(Msg::AbreMenuMidia(avatar)),
        ]
        .spacing(8);
        if tem {
            botoes = botoes.push(
                button(text("Remover").size(13))
                    .padding([7, 14])
                    .style(tema::botao_secundario)
                    .on_press(if avatar {
                        Msg::RemoveAvatar
                    } else {
                        Msg::RemoveBanner
                    }),
            );
        }
        column![rotulo_campo(titulo), botoes]
            .spacing(8)
            .width(Length::Fill)
    };

    column![
        column![
            rotulo_campo("Nome de exibição"),
            text_input(ctx.usuario, &ed.nome)
                .on_input(Msg::RascunhoNomePerfil)
                .padding([10, 12])
                .size(14)
                .style(tema::campo),
        ]
        .spacing(8),
        column![
            row![
                rotulo_campo("Sobre mim"),
                space().width(Length::Fill),
                text(MAX_BIO.saturating_sub(ed.bio.chars().count()))
                    .size(12)
                    .style(fraco),
            ]
            .align_y(Alignment::Center),
            text_input("Conte algo sobre você", &ed.bio)
                .on_input(Msg::RascunhoBioPerfil)
                .padding([10, 12])
                .size(14)
                .style(tema::campo),
        ]
        .spacing(8),
        row![
            midia("Foto", true, ctx.avatar_url.is_some()),
            midia("Banner", false, ctx.banner_url.is_some()),
        ]
        .spacing(16),
        column![
            rotulo_campo("Cor do perfil"),
            paleta,
            text_input("#RRGGBB", atual)
                .on_input(Msg::EscolheCorPerfil)
                .width(120)
                .padding([8, 12])
                .size(13)
                .style(tema::campo),
        ]
        .spacing(10),
    ]
    .spacing(24)
    .into()
}

/// The card as the others will see it, updated while typing. Picture, banner
/// and status can be clicked to change them.
pub fn cartao_do_editor<'a>(
    ctx: &crate::ui::configuracoes::ContextoConfiguracoes<'a>,
    ed: &'a EdicaoPerfil,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let escolha = crate::cosmeticos::de(ctx.uid);
    let topo = crate::ui::popup_perfil::topo_editavel(crate::ui::popup_perfil::TopoEditavel {
        prefixo: "ep",
        uid: ctx.uid,
        nome: ctx.nome_atual,
        avatar: ctx.avatar_url,
        banner: ctx.banner_url,
        cor: ed.cor.as_deref().and_then(parse_hex_color),
        status: None,
        custom: ctx.status_custom,
        ao_banner: Msg::AbreMenuMidia(false),
        ao_foto: Msg::AbreMenuMidia(true),
        ao_status: Msg::AbreStatusCustom,
    });
    let nome = if ed.nome.trim().is_empty() {
        ctx.usuario
    } else {
        ed.nome.trim()
    };
    let mut info = column![
        column![
            crate::ui::nome::nome(nome, escolha.nome.as_ref(), 20.0, c.texto, negrito()),
            text(ctx.usuario).size(13),
        ]
        .spacing(3)
    ]
    .spacing(12);
    if !ed.bio.trim().is_empty() {
        info = info.push(text(ed.bio.trim()).size(14));
    }
    if let Some(a) = ctx
        .atividade
        .as_ref()
        .and_then(crate::ui::painel::bloco_atividade)
    {
        info = info.push(a);
    }
    info = info.extend(crate::ui::previa::colecao(&ed.jogos.listas));
    crate::ui::previa::cartao(
        column![
            topo,
            container(info).padding(iced::Padding {
                top: 4.0,
                right: 16.0,
                bottom: 18.0,
                left: 16.0,
            })
        ]
        .into(),
        &escolha,
    )
}

/// Bar that slides up when there is something to save, like Discord's.
pub fn barra_de_salvar<'a>(ed: &'a EdicaoPerfil) -> Element<'a, Msg> {
    let c = tema::cores();
    let p = crate::anim::progresso("barra-salvar").unwrap_or(1.0);
    let falta = (1.0 - p).powi(3) * 80.0;
    let aviso: Element<'a, Msg> = match &ed.erro {
        Some(e) => text(e.as_str()).size(14).style(texto_perigo).into(),
        None => text("Você tem alterações que não foram salvas.")
            .size(14)
            .into(),
    };
    let barra = container(
        row![
            container(aviso).width(Length::Fill),
            button(text("Descartar").size(14))
                .padding([7, 12])
                .style(tema::botao_link)
                .on_press_maybe((!ed.salvando).then_some(Msg::DescartaPerfil)),
            button(
                text(if ed.salvando {
                    "Salvando…"
                } else {
                    "Salvar alterações"
                })
                .size(14)
            )
            .padding([7, 14])
            .style(tema::botao_sucesso)
            .on_press_maybe(
                (!ed.salvando && !ed.nome.trim().is_empty()).then_some(Msg::SalvaMeuPerfil)
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([9, 14])
    .style(move |_| container::Style {
        background: Some(iced::Background::Color(c.forte)),
        text_color: Some(c.texto),
        border: iced::border::rounded(tema::RAIO),
        shadow: tema::sombra(),
        ..Default::default()
    });
    crate::ui::fluido::desloca(barra, iced::Vector::new(0.0, falta))
}

/// Buscador de GIF para a foto ou o banner do perfil (o "Escolher GIF").
pub fn modal_gif_perfil<'a>(est: &'a crate::estado::BuscaGifPerfil) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut grade = column![].spacing(6);
    let mut linha = row![].spacing(6);
    let mut n = 0;
    for g in &est.resultados {
        let miolo: Element<'a, Msg> = match crate::avatar::handle(&g.previa) {
            Some(h) => image(h)
                .width(Length::Fill)
                .height(96)
                .content_fit(ContentFit::Cover)
                .into(),
            None => container(text("…").size(12).style(fraco))
                .width(Length::Fill)
                .height(96)
                .center_x(Length::Fill)
                .center_y(96)
                .into(),
        };
        linha = linha.push(
            button(miolo)
                .width(Length::FillPortion(1))
                .padding(0)
                .style(tema::botao_secundario)
                .on_press_maybe((!est.enviando).then(|| Msg::GifPerfilEscolhe(g.url.clone()))),
        );
        n += 1;
        if n % 3 == 0 {
            grade = grade.push(linha);
            linha = row![].spacing(6);
        }
    }
    if n % 3 != 0 {
        for _ in 0..(3 - n % 3) {
            linha = linha.push(space().width(Length::FillPortion(1)));
        }
        grade = grade.push(linha);
    }
    let estado: Element<'a, Msg> = if est.enviando {
        text("Enviando o GIF…").size(13).style(fraco).into()
    } else if est.buscando {
        text("Buscando GIFs…").size(13).style(fraco).into()
    } else if let Some(e) = &est.erro {
        text(e.clone()).size(13).style(texto_perigo).into()
    } else {
        space().height(0).into()
    };
    let titulo = if est.avatar {
        "GIF da foto de perfil"
    } else {
        "GIF do banner"
    };
    let cartao = container(
        column![
            row![
                text(titulo).size(17).font(negrito()),
                space().width(Length::Fill),
                button(crate::ui::efeitos::ico(
                    icones::fechar(),
                    16.0,
                    c.texto_fraco
                ))
                .padding(6)
                .style(tema::botao_icone(false, false))
                .on_press(Msg::GifPerfilFecha),
            ]
            .align_y(Alignment::Center),
            crate::ui::efeitos::campo_de_busca(
                "busca-gif-perfil",
                "Buscar GIF",
                &est.busca,
                Msg::GifPerfilBusca,
                Some(Msg::GifPerfilSubmete)
            ),
            estado,
            container(scrollable(grade).style(tema::rolagem)).height(340),
        ]
        .spacing(12),
    )
    .width(460)
    .padding(20)
    .style(move |_| container::Style {
        background: Some(iced::Background::Color(c.lateral)),
        text_color: Some(c.texto),
        border: iced::Border {
            radius: tema::RAIO_GRANDE.into(),
            ..Default::default()
        },
        ..Default::default()
    });
    crate::ui::efeitos::janela_fechavel("gif-perfil", cartao.into(), 0.6, Msg::GifPerfilFecha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testa_parse_hex_color() {
        assert_eq!(
            parse_hex_color("#ff0000"),
            Some(Color::from_rgb8(255, 0, 0))
        );
        assert_eq!(parse_hex_color("00ff00"), Some(Color::from_rgb8(0, 255, 0)));
        assert_eq!(parse_hex_color("invalido"), None);
        assert_eq!(parse_hex_color("aéaé"), None); // 6 bytes
    }
}
