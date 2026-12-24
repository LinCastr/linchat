//! Coluna da esquerda (C1): busca, Amigos, conversas, painel de voz e o rodapé
//! do usuário. É a mesma nas telas de fora e de dentro de uma conversa.

use std::time::Instant;

use crate::ui::fluido::{button, scrollable};
use iced::widget::{Column, column, container, row, space, svg, text};
use iced::{Alignment, Background, Border, Element, Length};

use crate::api::{Atividade, Eu};
use crate::avisos::{Conversa, EstadoAvisos};
use crate::ui::efeitos;
use crate::{Msg, icones, tema, ui};
use crate::{botao_icone, fraco, linha_horizontal, negrito, nome_da_conversa};

/// O que a coluna precisa saber da chamada em que a pessoa está.
pub struct ChamadaLocal<'a> {
    pub titulo: &'a str,
    pub desde: Option<Instant>,
    pub com_camera: bool,
    pub apresentando: bool,
    /// Eu falando agora: anel verde no avatar do rodapé.
    pub falando: bool,
}

pub struct ContextoColuna<'a> {
    pub eu: Option<&'a Eu>,
    pub avisos: &'a EstadoAvisos,
    pub filtro: &'a str,
    /// Id da conversa aberta, se houver.
    pub ativa: Option<&'a str>,
    pub amigos_aberto: bool,
    pub pedidos_pendentes: usize,
    pub status: &'a str,
    pub chamada: Option<ChamadaLocal<'a>>,
    /// Wordle aberto: título da conversa e modo (cartão na coluna).
    pub wordle: Option<(&'a str, crate::ui::wordle::ModoWordle)>,
    pub xadrez: Option<&'a crate::ui::xadrez::EstadoXadrez>,
    /// Estado do microfone/áudio. `None` quando não há sala aberta: os botões
    /// ficam apagados.
    pub mudo: Option<bool>,
    pub surdo: Option<bool>,
    /// The devices popup is open: the tip of its button would cover it.
    pub popup_voz: bool,
    /// Conversas fechadas/silenciadas localmente.
    pub prefs: &'a crate::prefs_conversas::PrefsConversas,
}

/// Conversas cujo nome casa com o texto da busca (sem distinguir maiúsculas
/// nem acentos simples). Busca vazia mostra todas.
pub fn filtra_conversas<'a>(
    todas: &'a [Conversa],
    filtro: &str,
    meu_usuario: Option<&str>,
) -> Vec<&'a Conversa> {
    let f = filtro.trim().to_lowercase();
    todas
        .iter()
        .filter(|c| f.is_empty() || nome_da_conversa(c, meu_usuario).to_lowercase().contains(&f))
        .collect()
}

/// `mm:ss` (ou `h:mm:ss` passando de uma hora).
pub fn formata_duracao(seg: u64) -> String {
    let (h, m, s) = (seg / 3600, (seg / 60) % 60, seg % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn subtitulo(c: &Conversa, avisos: &EstadoAvisos, meu_usuario: Option<&str>) -> ui::status::Sub {
    if c.tipo == "grupo" {
        return ui::status::Sub::texto(format!("{} membros", c.membros.len()));
    }
    let outro = c
        .membros
        .iter()
        .find(|m| m.usuario.as_deref() != meu_usuario);
    let Some(o) = outro else {
        return ui::status::Sub::default();
    };
    let atv = avisos
        .atividade_amigos
        .get(&o.uid)
        .or(o.atividade.as_ref())
        .and_then(|v| serde_json::from_value::<Atividade>(v.clone()).ok());
    // The dot on the picture already says online or offline.
    ui::status::Sub::de_pessoa(o.status_custom.as_ref(), atv.as_ref(), "")
}

fn linha_de_conversa<'a>(
    c: &'a Conversa,
    ctx: &ContextoColuna<'a>,
    meu_usuario: Option<&str>,
) -> Element<'a, Msg> {
    let cores = tema::cores();
    let ativa = ctx.ativa == Some(c.id.as_str());
    let nome = nome_da_conversa(c, meu_usuario);
    let outros: Vec<&crate::avisos::Membro> = c
        .membros
        .iter()
        .filter(|m| m.usuario.as_deref() != meu_usuario)
        .collect();
    let icone: Element<'a, Msg> = if c.tipo == "grupo" {
        let membros: Vec<ui::avatar::MembroDoIcone<'_>> = outros
            .iter()
            .map(|m| ui::avatar::MembroDoIcone {
                chave: &m.uid,
                nome: &m.name,
                url: m.avatar.as_deref(),
            })
            .collect();
        ui::avatar::icone_grupo(c.icone.as_deref(), &membros, 32.0, cores.lateral)
    } else {
        let m = outros.first();
        let st = m.map(|m| {
            ctx.avisos
                .status_amigos
                .get(&m.uid)
                .map(String::as_str)
                .or(m.status.as_deref())
                .unwrap_or("offline")
        });
        ui::avatar::avatar(
            m.and_then(|m| m.avatar.as_deref()),
            m.map_or("", |m| m.uid.as_str()),
            &nome,
            32.0,
            st,
            cores.lateral,
        )
    };
    let em_chamada = ctx.avisos.chamadas.contains_key(&c.id);
    let sub = subtitulo(c, ctx.avisos, meu_usuario);
    // Como na lista de DMs do Discord: nome apagado em repouso, clareia com o
    // mouse em cima e fica branco na conversa aberta ou com não lidas.
    let id_hover = format!("conv-{}", c.id);
    let nao_lida = ctx.avisos.nao_lidas.get(&c.id).is_some_and(|n| *n > 0);
    let (cor_nome, fonte_nome) = if ativa || nao_lida {
        (
            tema::texto_forte(),
            if nao_lida { negrito() } else { tema::media() },
        )
    } else {
        (
            tema::mistura(cores.texto_medio, cores.texto, crate::anim::t(&id_hover)),
            tema::media(),
        )
    };
    // Conversa direta: nome com o estilo e placa da outra pessoa.
    let uid_dm = (c.tipo != "grupo")
        .then(|| outros.first().map(|m| m.uid.clone()))
        .flatten();
    let dm_offline = uid_dm.is_some()
        && outros.first().is_some_and(|m| {
            ctx.avisos
                .status_amigos
                .get(&m.uid)
                .map(String::as_str)
                .or(m.status.as_deref())
                .unwrap_or("offline")
                == "offline"
        });
    let nome_el: Element<'a, Msg> = match &uid_dm {
        Some(u) => ui::nome::nome_de(u, &nome, 16.0, cor_nome, fonte_nome),
        None => crate::ui::uma_linha::uma_linha(nome)
            .size(16)
            .font(fonte_nome)
            .color(cor_nome)
            .into(),
    };
    let textos = Column::new()
        .push(nome_el)
        .extend((!sub.vazio()).then(|| ui::status::sub_widget(&sub, 12.0, cores.texto_fraco)));
    let mut linha = row![icone, container(textos).width(Length::Fill).clip(true)]
        .spacing(12)
        .height(ALTURA_DA_LINHA)
        .align_y(Alignment::Center);
    if em_chamada {
        linha = linha.push(
            svg(icones::volume())
                .width(16)
                .height(16)
                .style(tema::icone_cor(cores.sucesso_forte)),
        );
    }
    if let Some(n) = ctx.avisos.nao_lidas.get(&c.id).filter(|n| **n > 0) {
        linha = linha.push(crate::ui::efeitos::selo(*n as usize));
    }
    let corpo: Element<'a, Msg> = match &uid_dm {
        Some(u) => crate::ui::loja::com_placa(
            container(linha).padding([0, 8]).into(),
            u,
            crate::anim::dentro_desde(&id_hover),
            crate::ui::loja::forca_da_placa(dm_offline, &id_hover),
            cores.lateral,
            tema::RAIO.into(),
        ),
        None => container(linha).padding([0, 8]).into(),
    };
    let btn = button(corpo)
        .width(Length::Fill)
        .padding(0)
        .style(efeitos::item_suave(id_hover.clone(), false))
        .on_press(Msg::AbreSala(c.id.clone()));
    ui::paira::paira(
        id_hover,
        iced::widget::mouse_area(efeitos::com_marca("coluna", ativa, btn))
            .on_right_press(Msg::AbreMenuConversa(c.id.clone())),
    )
}

/// Amigos, Loja: icon and name, as tall as a conversation.
fn item_do_topo<'a>(
    icone: svg::Handle,
    rotulo: &'static str,
    ativo: bool,
    pendentes: usize,
    msg: Msg,
) -> Element<'a, Msg> {
    let cores = tema::cores();
    let cor = if ativo {
        tema::texto_forte()
    } else {
        cores.texto_medio
    };
    let r = row![
        svg(icone).width(20).height(20).style(tema::icone_cor(cor)),
        text(rotulo)
            .size(16)
            .font(tema::media())
            .color(cor)
            .width(Length::Fill),
    ]
    .extend((pendentes > 0).then(|| efeitos::selo(pendentes)))
    .height(ALTURA_DA_LINHA)
    .spacing(12)
    .align_y(Alignment::Center);
    let b = button(r)
        .width(Length::Fill)
        .padding([0, 8])
        .style(tema::aba_solta(ativo))
        .on_press(msg);
    efeitos::com_marca("coluna", ativo, b)
}

fn painel_de_voz<'a>(ch: &ChamadaLocal<'a>) -> Element<'a, Msg> {
    let cores = tema::cores();
    let tempo = ch
        .desde
        .map(|t| formata_duracao(t.elapsed().as_secs()))
        .unwrap_or_default();
    let topo = row![
        container(
            svg(icones::sinal())
                .width(18)
                .height(18)
                .style(tema::icone_cor(cores.sucesso_forte))
        )
        .center(32)
        .style(move |_| container::Style {
            background: Some(Background::Color(tema::veu(cores.sucesso_forte, 0.12))),
            border: iced::border::rounded(tema::RAIO),
            ..Default::default()
        }),
        column![
            text("Voz conectada")
                .size(15)
                .font(tema::media())
                .color(cores.sucesso_forte),
            text(format!("{} · {}", ch.titulo, tempo))
                .size(12)
                .style(fraco),
        ]
        .width(Length::Fill),
        crate::ui::efeitos::com_dica(
            botao_icone(icones::desligar(), false, false, Some(Msg::SaiDaChamada)),
            "Desconectar da chamada",
            iced::widget::tooltip::Position::Top
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let botoes = row![
        botao_de_voz(
            "voz-camera",
            if ch.com_camera {
                icones::camera()
            } else {
                icones::camera_off()
            },
            if ch.com_camera {
                "Desligar câmera"
            } else {
                "Ligar câmera"
            },
            ch.com_camera,
            if ch.com_camera {
                Msg::ParaCamera
            } else {
                Msg::PedeCamera
            },
        ),
        botao_de_voz(
            "voz-tela",
            icones::tela(),
            if ch.apresentando {
                "Parar de transmitir"
            } else {
                "Compartilhar a tela"
            },
            ch.apresentando,
            if ch.apresentando {
                Msg::ParaTela
            } else {
                Msg::PedeTela
            },
        ),
        botao_de_voz(
            "voz-atividades",
            icones::atividades(),
            "Atividades",
            false,
            Msg::AlternaMenuAtividades,
        ),
        botao_de_voz(
            "voz-sons",
            icones::musica(),
            "Sons",
            false,
            Msg::AlternaPainelSoundboard,
        ),
    ]
    .spacing(8);
    container(column![topo, botoes].spacing(10))
        .padding([10, 10])
        .width(Length::Fill)
        .into()
}

/// Botão largo do painel de voz; verde quando está no ar.
fn botao_de_voz<'a>(
    id: &'static str,
    icone: svg::Handle,
    dica: &'static str,
    ligado: bool,
    msg: Msg,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let (cor, base) = if ligado {
        (c.sucesso_forte, 0.20)
    } else {
        (c.texto, 0.07)
    };
    let b = button(
        container(
            svg(icone)
                .width(20)
                .height(20)
                .rotation(iced::Radians(crate::anim::balanco(id)))
                .style(tema::icone_cor(if ligado { cor } else { c.texto })),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(34)
    .padding(0)
    .style(move |_, st| button::Style {
        background: Some(Background::Color(tema::veu(
            cor,
            match st {
                button::Status::Hovered => base + 0.08,
                button::Status::Pressed => base + 0.15,
                _ => base,
            },
        ))),
        border: Border {
            radius: tema::RAIO.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .on_press(msg);
    efeitos::com_dica(
        efeitos::com_hover(id, b),
        dica,
        iced::widget::tooltip::Position::Top,
    )
}

/// The small arrow beside the microphone and the headphones: devices and
/// volumes. Outside a call there is nothing to change on the spot.
fn seta_de_voz<'a>(ctx: &ContextoColuna<'a>) -> Element<'a, Msg> {
    let c = tema::cores();
    let b = button(
        svg(icones::seta_baixo())
            .width(14)
            .height(14)
            .style(tema::icone_cor(c.texto_medio)),
    )
    .padding([9, 2])
    .style(tema::botao_icone(false, false))
    .on_press(if ctx.chamada.is_some() {
        Msg::AlternaPopupVoz
    } else {
        Msg::AbreConfiguracoes(Some(ui::configuracoes::AbaConfig::VozVideo))
    });
    if ctx.popup_voz {
        return b.into();
    }
    efeitos::com_dica(
        b,
        "Dispositivos de áudio",
        iced::widget::tooltip::Position::Top,
    )
}

fn rodape_do_usuario<'a>(ctx: &ContextoColuna<'a>) -> Element<'a, Msg> {
    let cores = tema::cores();
    let nome = ctx.eu.map(|e| e.name.as_str()).unwrap_or("");
    let usuario = ctx.eu.and_then(|e| e.usuario.as_deref());
    // Status personalizado no lugar de "Online", como no Discord.
    let subtitulo = ctx
        .eu
        .and_then(|e| e.perfil.as_ref())
        .and_then(|p| p.status_custom.as_ref())
        .filter(|s| !s.vencido() && !(s.texto.is_empty() && s.emoji.is_empty()))
        .map(|s| format!("{} {}", s.emoji, s.texto).trim().to_string())
        .unwrap_or_else(|| ui::status::rotulo_status(ctx.status).to_string());
    let subtitulo: Element<'a, Msg> = if ctx.chamada.is_some() {
        ui::status::em_uma_chamada("Em chamada", 12.0)
    } else {
        crate::ui::uma_linha::uma_linha(subtitulo)
            .size(12)
            .style(fraco)
            .into()
    };
    let anel = if ctx.chamada.as_ref().is_some_and(|c| c.falando) {
        cores.sucesso_forte
    } else {
        iced::Color::TRANSPARENT
    };
    let id = row![
        // Mesma chave (uid) de todo o resto, senão a cor de fundo do avatar
        // sem foto saía diferente aqui e no chat.
        container(ui::avatar::avatar(
            ctx.eu.and_then(|e| e.avatar.as_deref()),
            ctx.avisos.meu_uid().or(usuario).unwrap_or(nome),
            nome,
            32.0,
            Some(ctx.status),
            cores.elevado,
        ))
        .padding(2)
        .style(move |_| container::Style {
            border: Border {
                color: anel,
                width: 2.0,
                radius: 20.0.into(),
            },
            ..Default::default()
        }),
        column![
            ui::nome::nome_de(
                ctx.avisos.meu_uid().unwrap_or(""),
                nome,
                14.0,
                cores.texto,
                negrito()
            ),
            subtitulo,
        ]
        .width(Length::Fill)
        .clip(true),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let meu_uid = ctx.avisos.meu_uid().unwrap_or("");
    let id = ui::paira::paira("rodape-eu", container(id).padding([2, 4]));
    let linha = container(
        row![
            button(id)
                .padding(0)
                .width(Length::Fill)
                .style(tema::item_de_lista)
                .on_press(Msg::AlternaMenuStatus),
            crate::ui::efeitos::com_dica(
                efeitos::botao_icone_anim(
                    "rodape-mic",
                    if ctx.mudo == Some(true) {
                        icones::mic_off()
                    } else {
                        icones::mic()
                    },
                    false,
                    ctx.mudo == Some(true),
                    ctx.mudo.map(|_| Msg::AlternaMudo),
                    efeitos::Efeito::Balanco,
                ),
                if ctx.mudo == Some(true) {
                    "Ativar microfone"
                } else {
                    "Silenciar microfone"
                },
                iced::widget::tooltip::Position::Top
            ),
            seta_de_voz(ctx),
            crate::ui::efeitos::com_dica(
                efeitos::botao_icone_anim(
                    "rodape-fone",
                    if ctx.surdo == Some(true) {
                        icones::fone_off()
                    } else {
                        icones::fone()
                    },
                    false,
                    ctx.surdo == Some(true),
                    ctx.surdo.map(|_| Msg::AlternaSurdo),
                    efeitos::Efeito::Balanco,
                ),
                if ctx.surdo == Some(true) {
                    "Ativar áudio"
                } else {
                    "Desativar áudio"
                },
                iced::widget::tooltip::Position::Top
            ),
            seta_de_voz(ctx),
            crate::ui::efeitos::com_dica(
                efeitos::botao_icone_anim(
                    "rodape-engrenagem",
                    icones::configuracoes(),
                    false,
                    false,
                    Some(Msg::AbreConfiguracoes(None)),
                    efeitos::Efeito::Giro,
                ),
                "Configurações",
                iced::widget::tooltip::Position::Top
            ),
        ]
        .align_y(Alignment::Center),
    )
    .padding([9, 6])
    .width(Length::Fill);
    crate::ui::loja::com_placa(
        linha.into(),
        meu_uid,
        crate::anim::dentro_desde("rodape-eu"),
        // Faded: the microphone, headset and gear icons sit on top of it.
        0.45,
        cores.elevado,
        if ctx.chamada.is_some() {
            iced::border::bottom(tema::RAIO_GRANDE)
        } else {
            tema::RAIO_GRANDE.into()
        },
    )
}

/// Same as Discord's list of conversations.
pub const LARGURA: f32 = 302.0;
/// Conversations and members.
pub const ALTURA_DA_LINHA: f32 = 42.0;

pub fn coluna<'a>(ctx: &ContextoColuna<'a>) -> Element<'a, Msg> {
    let cores = tema::cores();
    let meu_usuario = ctx.eu.and_then(|e| e.usuario.as_deref());

    let busca = container(crate::ui::efeitos::busca_da_barra(
        "busca-conversas",
        "Buscar conversa",
        ctx.filtro,
        Msg::FiltraConversas,
        None,
    ))
    .center_y(48)
    .padding([0, 8]);

    let mut lista = Column::new().spacing(2).padding(8);
    lista = lista.push(item_do_topo(
        icones::amigos(),
        "Amigos",
        ctx.amigos_aberto,
        ctx.pedidos_pendentes,
        Msg::AbreAmigos,
    ));
    lista = lista.push(item_do_topo(
        icones::loja(),
        "Loja",
        false,
        0,
        Msg::AbreLoja(None),
    ));
    lista = lista.push(container(linha_horizontal()).padding(iced::Padding::ZERO.top(8)));
    lista = lista.push(
        row![
            text("Mensagens diretas")
                .size(14)
                .font(tema::media())
                .color(cores.texto_medio),
            space().width(Length::Fill),
            efeitos::com_dica(
                button(
                    svg(icones::mais())
                        .width(16)
                        .height(16)
                        .style(tema::icone_cor(cores.texto_medio))
                )
                .padding(4)
                .style(tema::item_de_lista)
                .on_press(Msg::AbreCriarGrupo(None)),
                "Criar grupo",
                iced::widget::tooltip::Position::Top
            ),
        ]
        .align_y(Alignment::Center)
        .padding(iced::Padding {
            top: 8.0,
            bottom: 2.0,
            left: 8.0,
            right: 4.0,
        }),
    );
    let visiveis: Vec<&Conversa> = filtra_conversas(&ctx.avisos.conversas, ctx.filtro, meu_usuario)
        .into_iter()
        .filter(|c| !ctx.prefs.fechadas.contains(&c.id) || ctx.ativa == Some(c.id.as_str()))
        .collect();
    if visiveis.is_empty() {
        let t = if !ctx.filtro.trim().is_empty() {
            "Nenhuma conversa com esse nome."
        } else if ctx.avisos.conectado {
            "Nenhuma conversa ainda. Comece uma pela aba Amigos."
        } else {
            "Conectando…"
        };
        lista = lista.push(container(text(t).size(13).style(fraco)).padding([6, 10]));
    }
    for c in visiveis {
        lista = lista.push(crate::ui::fluido::viaja(
            format!("conversa-{}", c.id),
            linha_de_conversa(c, ctx, meu_usuario),
        ));
    }

    let mut base = column![
        busca,
        linha_horizontal(),
        scrollable(lista).height(Length::Fill).style(tema::rolagem),
    ];
    if let Some((titulo, modo)) = ctx.wordle {
        base =
            base.push(container(crate::ui::wordle::cartao_da_coluna(titulo, modo)).padding([0, 8]));
    }
    if let Some(x) = ctx.xadrez {
        let c = crate::ui::xadrez::cartao_da_coluna(x, ctx.avisos.meu_uid());
        base = base.push(container(c).padding([0, 8]));
    }
    let mut cartao = Column::new();
    if let Some(ch) = &ctx.chamada {
        cartao = cartao.push(painel_de_voz(ch));
        cartao = cartao.push(linha_horizontal());
    }
    cartao = cartao.push(rodape_do_usuario(ctx));
    base = base.push(
        container(
            container(cartao)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(cores.elevado)),
                    border: Border {
                        radius: tema::RAIO_GRANDE.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        )
        .padding(8),
    );

    container(base)
        .width(LARGURA)
        .height(Length::Fill)
        .style(tema::painel_lateral_reto)
        .into()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::avisos::Membro;

    fn grupo(id: &str, nome: &str) -> Conversa {
        Conversa {
            id: id.into(),
            tipo: "grupo".into(),
            nome: nome.into(),
            ..Default::default()
        }
    }

    fn dm(id: &str, outro: &str) -> Conversa {
        Conversa {
            id: id.into(),
            tipo: "dm".into(),
            membros: vec![
                Membro {
                    uid: "local:1".into(),
                    usuario: Some("eu".into()),
                    name: "Eu".into(),
                    ..Default::default()
                },
                Membro {
                    uid: "local:2".into(),
                    usuario: Some("outro".into()),
                    name: outro.into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn filtra_pelo_nome_mostrado() {
        let todas = vec![
            grupo("g1", "Os Cria"),
            dm("d1", "Caio"),
            grupo("g2", "Trabalho"),
        ];
        let nomes = |f: &str| -> Vec<String> {
            filtra_conversas(&todas, f, Some("eu"))
                .iter()
                .map(|c| c.id.clone())
                .collect()
        };
        assert_eq!(nomes("").len(), 3);
        assert_eq!(nomes("cria"), vec!["g1"]);
        assert_eq!(nomes("  CAI "), vec!["d1"]);
        assert!(nomes("zzz").is_empty());
    }

    #[test]
    fn duracao_formatada() {
        assert_eq!(formata_duracao(5), "00:05");
        assert_eq!(formata_duracao(61), "01:01");
        assert_eq!(formata_duracao(3661), "1:01:01");
    }
}
