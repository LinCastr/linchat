//! Painel da direita (C4): no grupo, os membros; na conversa direta, o perfil
//! da outra pessoa.

use crate::ui::fluido::{button, scrollable};
use iced::widget::{Column, column, container, row, space, text};
use iced::{Alignment, Background, Border, Element, Length};

use crate::api::Atividade;
use crate::avisos::{EstadoAvisos, Membro};
use crate::ui::conversa::InfoConversa;
use crate::{Msg, avatar, fraco, icones, negrito, tema, ui};

fn atividade_de(m: &Membro, avisos: &EstadoAvisos) -> Option<Atividade> {
    let v = avisos
        .atividade_amigos
        .get(&m.uid)
        .or(m.atividade.as_ref())?;
    serde_json::from_value(v.clone()).ok()
}

/// Há quanto tempo (mm:ss ou h:mm:ss) o jogo está aberto.
pub(crate) fn tempo_de_jogo(desde_ms: u64) -> String {
    let agora = chrono::Utc::now().timestamp_millis().max(0) as u64;
    ui::coluna::formata_duracao(agora.saturating_sub(desde_ms) / 1000)
}

/// mm:ss (ou h:mm:ss) de uma duração em ms.
fn mmss(ms: u64) -> String {
    ui::coluna::formata_duracao(ms / 1000)
}

/// Bloco "Jogando" / "Ouvindo" do perfil, no formato do Discord: música com
/// capa, título, artista, álbum e barra de progresso.
pub(crate) fn bloco_atividade<'a>(a: &Atividade) -> Option<Element<'a, Msg>> {
    let c = tema::cores();
    let (rotulo, corpo): (&'static str, Element<'a, Msg>) = if let Some(j) = &a.jogo {
        let mut linha = column![text(j.nome.clone()).size(14).font(negrito())].spacing(2);
        if let Some(d) = j.desde.map(tempo_de_jogo) {
            linha = linha.push(
                row![
                    ui::efeitos::ico(icones::controle(), 13.0, c.sucesso_forte),
                    text(format!("há {d}")).size(12).style(fraco),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            );
        }
        // Jogo registrado: mostra a capa ao lado do nome.
        let capa = j
            .capa
            .and_then(|id| avatar::handle_exibicao(&crate::api::capa_url(id)));
        let corpo: Element<'a, Msg> = match capa {
            Some(h) => row![
                iced::widget::image(h)
                    .width(48)
                    .height(68)
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(tema::RAIO),
                container(linha).width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into(),
            None => container(linha).width(Length::Fill).into(),
        };
        ("Jogando", corpo)
    } else if let Some(m) = &a.musica {
        let capa: Element<'a, Msg> = match m.arte.as_deref().and_then(avatar::handle_exibicao) {
            Some(h) => iced::widget::image(h)
                .width(64)
                .height(64)
                .content_fit(iced::ContentFit::Cover)
                .border_radius(tema::RAIO)
                .into(),
            None => container(ui::efeitos::ico(icones::musica(), 26.0, c.texto_fraco))
                .width(64)
                .height(64)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.elevado)),
                    border: Border {
                        radius: tema::RAIO.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .into(),
        };
        let mut info = column![text(m.titulo.clone()).size(14).font(negrito())].spacing(2);
        if let Some(ar) = m.artista.as_deref().filter(|x| !x.is_empty()) {
            info = info.push(text(ar.to_string()).size(12));
        }
        if let Some(al) = m.album.as_deref().filter(|x| !x.is_empty()) {
            info = info.push(text(al.to_string()).size(12).style(fraco));
        }
        // Progresso: só quando o player informou posição e duração.
        let progresso: Option<Element<'a, Msg>> = match (m.inicio, m.duracao) {
            (Some(ini), Some(dur)) => {
                let agora = chrono::Utc::now().timestamp_millis().max(0) as u64;
                let pos = agora.saturating_sub(ini).min(dur);
                Some(
                    row![
                        text(mmss(pos)).size(11).style(fraco),
                        iced::widget::progress_bar(0.0..=dur as f32, pos as f32)
                            .girth(4)
                            .style(move |_| iced::widget::progress_bar::Style {
                                background: Background::Color(c.elevado),
                                bar: Background::Color(c.destaque),
                                border: Border {
                                    radius: 2.0.into(),
                                    ..Default::default()
                                },
                            }),
                        text(mmss(dur)).size(11).style(fraco),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .into(),
                )
            }
            _ => None,
        };
        let mut corpo_musica = column![
            row![capa, container(info).width(Length::Fill)]
                .spacing(12)
                .align_y(Alignment::Start)
        ]
        .spacing(10);
        if let Some(p) = progresso {
            corpo_musica = corpo_musica.push(p);
        }
        ("Ouvindo", corpo_musica.into())
    } else {
        return None;
    };
    Some(
        container(column![text(rotulo).size(12).style(fraco), corpo].spacing(10))
            .padding(12)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.fundo)),
                border: Border {
                    radius: tema::RAIO_GRANDE.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into(),
    )
}

pub fn status_de<'a>(m: &'a Membro, avisos: &'a EstadoAvisos) -> &'a str {
    avisos
        .status_amigos
        .get(&m.uid)
        .map(String::as_str)
        .or(m.status.as_deref())
        .unwrap_or("offline")
}

/// Membros ordenados: quem está por aqui primeiro, offline no fim; a ordem
/// original (de entrada no grupo) se mantém dentro de cada bloco.
pub fn ordena_membros<'a>(membros: &'a [Membro], avisos: &EstadoAvisos) -> Vec<&'a Membro> {
    let mut v: Vec<&Membro> = membros.iter().collect();
    v.sort_by_key(|m| status_de(m, avisos) == "offline");
    v
}

fn linha_de_membro<'a>(
    m: &'a Membro,
    dono: bool,
    em_chamada: bool,
    digitando: bool,
    avisos: &'a EstadoAvisos,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let st = status_de(m, avisos);
    let offline = st == "offline";
    // Offline bem apagado, como no Discord (lá a linha inteira fica a 30%).
    let fundo_painel = c.fundo;
    let apagado = tema::mistura(c.texto_fraco, fundo_painel, 0.45);
    let sub = ui::status::Sub::de_pessoa(
        m.status_custom.as_ref(),
        atividade_de(m, avisos).as_ref(),
        "",
    );
    // The dot on the picture already says online or offline.
    let sub: Option<Element<'a, Msg>> = if em_chamada {
        Some(ui::status::em_uma_chamada("Em uma chamada", 12.0))
    } else {
        (!sub.vazio()).then(|| {
            ui::status::sub_widget(&sub, 12.0, if offline { apagado } else { c.texto_fraco })
        })
    };
    let mut nome = row![ui::nome::nome_de(
        &m.uid,
        &m.name,
        16.0,
        if offline { apagado } else { c.texto_medio },
        tema::media()
    )]
    .spacing(6)
    .align_y(Alignment::Center);
    if dono {
        nome = nome.push(ui::moderacao::badge_dono());
    }
    let previa = Msg::AbrePrevia {
        uid: Some(m.uid.clone()),
        nome: m.name.clone(),
        app: false,
    };
    let foto = ui::avatar::avatar(
        m.avatar.as_deref(),
        &m.uid,
        &m.name,
        32.0,
        Some(if digitando { "digitando" } else { st }),
        fundo_painel,
    );
    let foto: Element<'a, Msg> = if offline {
        let veu = container(space().width(32).height(32)).style(move |_| container::Style {
            background: Some(Background::Color(iced::Color {
                a: 0.6,
                ..fundo_painel
            })),
            border: iced::Border {
                radius: 16.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        iced::widget::stack![foto, veu].into()
    } else {
        foto
    };
    let conteudo = row![
        foto,
        container(Column::new().push(nome).extend(sub))
            .width(Length::Fill)
            .clip(true),
    ]
    .spacing(12)
    .height(ui::coluna::ALTURA_DA_LINHA)
    .align_y(Alignment::Center);
    let id_hover = format!("memb-{}", m.uid);
    let corpo: Element<'a, Msg> = crate::ui::loja::com_placa(
        container(conteudo).padding([0, 8]).into(),
        &m.uid,
        crate::anim::dentro_desde(&id_hover),
        crate::ui::loja::forca_da_placa(offline, &id_hover),
        fundo_painel,
        tema::RAIO.into(),
    );
    let btn = button(corpo)
        .width(Length::Fill)
        .padding(0)
        .style(crate::ui::efeitos::item_suave(id_hover.clone(), false))
        .on_press(previa);
    crate::ui::paira::paira(
        id_hover,
        iced::widget::mouse_area(btn).on_right_press(Msg::AbreMenuPessoa {
            uid: m.uid.clone(),
            usuario: m.usuario.clone(),
            nome: m.name.clone(),
        }),
    )
}

fn lista_de_membros<'a>(
    info: &InfoConversa<'a>,
    avisos: &'a EstadoAvisos,
    digitando: &[&str],
) -> Element<'a, Msg> {
    let c = tema::cores();
    let conv = info.conversa;
    let dentro = avisos.chamadas.get(&conv.id);
    let mut col = Column::new()
        .spacing(2)
        .padding(iced::Padding::from([20, 8]));
    col = col.push(
        container(
            text(format!("Membros — {}", conv.membros.len()))
                .size(14)
                .font(tema::media())
                .color(c.texto_medio),
        )
        .padding(iced::Padding::from([0, 8]).bottom(4)),
    );
    for m in ordena_membros(&conv.membros, avisos) {
        let dono = conv.dono.as_deref() == Some(m.uid.as_str());
        let em_chamada = dentro.is_some_and(|d| d.contains(&m.uid));
        col = col.push(crate::ui::fluido::viaja(
            format!("membro-{}", m.uid),
            linha_de_membro(
                m,
                dono,
                em_chamada,
                digitando.contains(&m.uid.as_str()),
                avisos,
            ),
        ));
    }
    scrollable(col).style(tema::rolagem).into()
}

/// The other person's profile beside a direct conversation.
fn perfil_da_conversa_direta<'a>(
    m: &'a Membro,
    info: &InfoConversa<'a>,
    avisos: &'a EstadoAvisos,
) -> Element<'a, Msg> {
    let escolha = crate::cosmeticos::de(&m.uid);
    let alvo = m.usuario.clone().unwrap_or_else(|| m.name.clone());
    let dados = ui::previa::DadosPrevia {
        uid: &m.uid,
        nome: &m.name,
        usuario: m.usuario.as_deref(),
        avatar: m.avatar.as_deref(),
        banner: m.banner_url.as_deref(),
        cor: m.cor.as_deref().and_then(ui::perfil::parse_hex_color),
        status: Some(status_de(m, avisos)),
        bio: m
            .bio
            .as_deref()
            .or(info.perfil.and_then(|p| p.bio.as_deref())),
        custom: m.status_custom.as_ref(),
        perfil: info.perfil,
        chamada: None,
        sou_eu: false,
        atividade: atividade_de(m, avisos),
        coluna: true,
        texto: "",
    };
    let fundo = ui::loja::fundo_do_cartao(&escolha);
    let com_tema = escolha.tema.is_some();
    let perfil: Element<'a, Msg> =
        container(ui::loja::com_efeito(ui::previa::previa(dados), &escolha))
            .style(move |_| container::Style {
                background: com_tema.then_some(fundo),
                ..Default::default()
            })
            .into();
    let corpo = column![
        scrollable(ui::loja::com_moldura(perfil, &escolha))
            .height(Length::Fill)
            .style(tema::rolagem),
        container(
            button(
                text("Ver perfil completo")
                    .size(14)
                    .width(Length::Fill)
                    .align_x(Alignment::Center)
            )
            .width(Length::Fill)
            .padding([10, 12])
            .style(tema::botao_secundario)
            .on_press(Msg::AbrePerfilUsuario(alvo))
        )
        .padding(12),
    ];
    // A card of its own, 8 px away from everything around it.
    let c = tema::cores();
    container(
        container(corpo)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(c.lateral.into()),
                border: Border {
                    color: tema::mistura(c.lateral, c.texto, 0.08),
                    width: 1.0,
                    radius: tema::RAIO_GRANDE.into(),
                },
                ..Default::default()
            }),
    )
    .padding(8)
    .into()
}

fn largura_cheia(info: &InfoConversa<'_>) -> f32 {
    match info.conversa.outra_pessoa(info.meu_usuario) {
        Some(_) => ui::previa::LARGURA + 18.0,
        None => 264.0,
    }
}

/// Chat narrower than this does not share the row with the panel.
const CHAT_MINIMO: f32 = 440.0;

/// Does the panel fit beside the chat in a window `janela` wide?
pub fn cabe(info: &InfoConversa<'_>, janela: f32) -> bool {
    janela - ui::coluna::LARGURA - largura_cheia(info) >= CHAT_MINIMO
}

pub const DURACAO: std::time::Duration = std::time::Duration::from_millis(200);

/// How much room the panel takes now (it slides when toggled).
pub fn largura(info: &InfoConversa<'_>, aberto: bool) -> f32 {
    let cheia = largura_cheia(info);
    let falta = crate::anim::progresso("painel-direito").map_or(0.0, |p| (1.0 - p).powi(3));
    cheia * if aberto { 1.0 - falta } else { falta }
}

/// O painel completo, já com largura e fundo.
pub fn painel_direito<'a>(
    info: &InfoConversa<'a>,
    avisos: &'a EstadoAvisos,
    digitando: &[&str],
) -> Element<'a, Msg> {
    let conteudo = match info.conversa.outra_pessoa(info.meu_usuario) {
        Some(m) => perfil_da_conversa_direta(m, info, avisos),
        None => lista_de_membros(info, avisos, digitando),
    };
    let cheia = largura_cheia(info);
    container(conteudo)
        .width(cheia)
        .height(Length::Fill)
        .style(tema::painel_membros)
        .into()
}

#[cfg(test)]
mod testes {
    #[test]
    fn atividade_limpa_nao_volta_do_retrato_da_conversa() {
        use crate::avisos::{EstadoAvisos, Evento, Membro};
        let mut st = EstadoAvisos::default();
        let musica = serde_json::json!({ "musica": { "titulo": "Sonora" } });
        let membro = Membro {
            uid: "local:1".into(),
            atividade: Some(musica.clone()),
            ..Default::default()
        };
        // Sem evento nenhum, vale o retrato da conversa.
        assert!(atividade_de(&membro, &st).is_some());
        // Avisaram que parou: o retrato velho não pode ressuscitar a música.
        st.aplica(&Evento::AtividadeAmigo {
            uid: "local:1".into(),
            atividade: None,
        });
        assert!(atividade_de(&membro, &st).is_none());
        // E uma atividade nova volta a valer.
        st.aplica(&Evento::AtividadeAmigo {
            uid: "local:1".into(),
            atividade: Some(musica),
        });
        assert!(atividade_de(&membro, &st).is_some());
    }

    use super::*;

    fn m(uid: &str, st: &str) -> Membro {
        Membro {
            uid: uid.into(),
            status: Some(st.into()),
            ..Default::default()
        }
    }

    #[test]
    fn offline_vai_para_o_fim_mantendo_a_ordem() {
        let membros = vec![
            m("a", "offline"),
            m("b", "online"),
            m("c", "offline"),
            m("d", "ausente"),
        ];
        let av = EstadoAvisos::default();
        let uids: Vec<&str> = ordena_membros(&membros, &av)
            .iter()
            .map(|x| x.uid.as_str())
            .collect();
        assert_eq!(uids, vec!["b", "d", "a", "c"]);
    }

    #[test]
    fn status_do_canal_vale_mais_que_o_da_lista() {
        let membros = vec![m("a", "offline"), m("b", "online")];
        let mut av = EstadoAvisos::default();
        av.status_amigos.insert("a".into(), "online".into());
        av.status_amigos.insert("b".into(), "offline".into());
        let uids: Vec<&str> = ordena_membros(&membros, &av)
            .iter()
            .map(|x| x.uid.as_str())
            .collect();
        assert_eq!(uids, vec!["a", "b"]);
    }
}
