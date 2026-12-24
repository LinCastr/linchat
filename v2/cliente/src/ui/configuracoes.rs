//! Central unificada de configurações em abas (U2).
//!
//! Abas: Áudio, Vídeo, Atalhos (PTT), Aparência (Temas/Wallust), Conta (Perfil/Segurança).
//! Direção visual: sóbrio, denso, hierarquia pelo texto (AGENTS §9).

use crate::ui::fluido::{button, interruptor, scrollable};
use iced::alignment::Alignment;
use iced::widget::{
    Column, column, container, pick_list, row, slider, space, svg, text, text_input,
};
use iced::{Color, Element, Length};

use crate::captura_camera::DispositivoCamera;
use crate::captura_tela::PerfilTela;
use crate::icones;
use crate::ptt::PttConfig;
use crate::tema::{self, InfoTema};
use crate::ui::config_secoes::titulo;
use crate::ui::perfil::{self, EdicaoPerfil};
use crate::{Msg, PainelAudio, destaque, fraco, negrito, texto_perigo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AbaConfig {
    Conta,
    Perfil,
    #[default]
    VozVideo,
    Atalhos,
    Aparencia,
    Notificacoes,
    Sistema,
    JogosRegistrados,
}

impl AbaConfig {
    pub const GRUPOS: [(&'static str, &'static [Self]); 3] = [
        (
            "Configurações de usuário",
            &[Self::Conta, Self::Notificacoes],
        ),
        (
            "Experiência",
            &[
                Self::VozVideo,
                Self::Aparencia,
                Self::Atalhos,
                Self::Sistema,
            ],
        ),
        ("Jogos", &[Self::JogosRegistrados]),
    ];

    /// Titles of the sections, in the order they appear in the tab.
    pub fn secoes(self) -> &'static [&'static str] {
        match self {
            Self::Conta | Self::Perfil => &["Alterar senha", "Apagar conta"],
            Self::VozVideo => &["Voz", "Sons do aplicativo", "Câmera", "Transmissão de tela"],
            Self::Atalhos => &[
                "Apertar para falar",
                "Outros atalhos",
                "Fora do app",
                "Ajuda e diagnóstico",
            ],
            Self::Aparencia => &["Tema", "Densidade", "Desempenho"],
            Self::Notificacoes => &["Notificações do sistema", "Chamadas"],
            Self::Sistema => &[
                "Inicialização",
                "Janela",
                "Relatório de problemas",
                "Atualização",
                "Sobre",
            ],
            Self::JogosRegistrados => &["Jogo atual", "Jogos adicionados"],
        }
    }

    /// Search in the sidebar: by tab name or by the name of one of its sections.
    fn combina(self, busca: &str) -> bool {
        let busca = crate::ui::loja::normaliza(busca.trim());
        busca.is_empty()
            || std::iter::once(&self.rotulo())
                .chain(self.secoes())
                .any(|t| crate::ui::loja::normaliza(t).contains(&busca))
    }

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Conta => "Minha conta",
            Self::Perfil => "Perfil",
            Self::VozVideo => "Voz e vídeo",
            Self::Atalhos => "Atalhos",
            Self::Aparencia => "Aparência",
            Self::Notificacoes => "Notificações",
            Self::Sistema => "Sistema",
            Self::JogosRegistrados => "Jogos registrados",
        }
    }

    pub fn icone(self) -> iced::widget::svg::Handle {
        match self {
            Self::Conta => icones::conta(),
            Self::Perfil => icones::lapis(),
            Self::VozVideo => icones::mic(),
            Self::Atalhos => icones::teclado(),
            Self::Aparencia => icones::aparencia(),
            Self::Notificacoes => icones::notificacoes(),
            Self::Sistema => icones::computador(),
            Self::JogosRegistrados => icones::jogos(),
        }
    }
}

pub struct ContextoConfiguracoes<'a> {
    /// Mostra só o editor de perfil, numa janela própria (sem a coluna de abas).
    pub so_perfil: bool,
    pub busca: &'a str,
    /// Section being read, for the mark in the sidebar.
    pub secao: usize,
    pub perfil_alterado: bool,
    pub aba_ativa: AbaConfig,
    pub prefs: &'a crate::prefs_conversas::PrefsConversas,
    pub atalhos: &'a crate::atalhos::Atalhos,
    pub capturando_atalho: Option<&'a str>,
    pub aviso_atalho: Option<&'a str>,
    // Áudio
    pub painel_audio: &'a PainelAudio,
    // Vídeo
    pub cameras: &'a [DispositivoCamera],
    pub camera_selecionada: Option<usize>,
    pub espelhar_camera: bool,
    pub perfil_tela: PerfilTela,
    // Atalhos
    pub ptt: &'a PttConfig,
    pub capturando_ptt: bool,
    pub portal_global_ativo: bool,
    pub minimizar_para_bandeja: bool,
    // Aparência
    pub tema_atual: String,
    pub temas: Vec<InfoTema>,
    pub densidade: crate::ui::layout::Densidade,
    // Conta
    pub edicao_perfil: Option<&'a EdicaoPerfil>,
    pub usuario: &'a str,
    pub avatar_url: Option<&'a str>,
    pub banner_url: Option<&'a str>,
    pub uid: &'a str,
    pub nome_atual: &'a str,
    pub janela: iced::Size,
    pub volume_mic: Option<f32>,
    pub volume_saida: Option<f32>,
    pub status_custom: Option<&'a crate::api::StatusCustom>,
    pub atividade: Option<crate::api::Atividade>,
    // Jogos registrados
    pub jogos_reg: &'a [crate::jogos_registrados::JogoRegistrado],
    pub jogos_reg_renomeando: Option<(&'a str, &'a str)>,
    // Sistema → atualização
    pub atualizacao_status: Option<&'a str>,
    pub atualizando: bool,
}

/// A tab in the sidebar, with its sections underneath while it is open.
fn item_da_aba<'a>(aba: AbaConfig, ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let c = tema::cores();
    let ativa = ctx.aba_ativa == aba;
    let cor = if ativa { c.texto } else { c.texto_medio };
    let botao = button(
        row![
            svg(aba.icone())
                .width(20)
                .height(20)
                .style(tema::icone_cor(cor)),
            text(aba.rotulo()).size(15).color(cor),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 10])
    .style(tema::aba_solta(ativa))
    .on_press(Msg::TrocaAbaConfig(aba));
    let botao = crate::ui::efeitos::com_marca("config", ativa, botao);
    if !ativa {
        return botao;
    }
    // The branch opens downwards when the tab is chosen.
    let p = crate::anim::progresso(ANIM_RAMO).map_or(1.0, |p| 1.0 - (1.0 - p).powi(3));
    let itens = aba.secoes().iter().enumerate().map(|(i, nome)| {
        let aqui = ctx.secao == i;
        let marca =
            container(space().width(2).height(Length::Fill)).style(move |_| container::Style {
                background: Some(iced::Background::Color(if aqui {
                    c.texto
                } else {
                    c.forte
                })),
                ..Default::default()
            });
        row![
            marca,
            button(
                crate::ui::uma_linha::uma_linha(*nome)
                    .size(14)
                    .color(if aqui { c.texto } else { c.texto_fraco }),
            )
            .width(Length::Fill)
            .padding([6, 14])
            .style(tema::botao_transparente)
            .on_press(Msg::RolaConfig(i)),
        ]
        .height(32.0 * p)
        .into()
    });
    column![
        botao,
        container(Column::with_children(itens))
            .padding(iced::Padding {
                top: 4.0 * p,
                right: 0.0,
                bottom: 4.0 * p,
                left: 19.0,
            })
            .clip(true),
    ]
    .into()
}

/// The branch of sections opening in the sidebar.
pub const ANIM_RAMO: &str = "config-ramo";

/// Line between two sections, with room to breathe.
fn entre_secoes<'a>() -> Element<'a, Msg> {
    container(divisoria()).padding([14, 0]).into()
}

fn divisoria<'a>() -> Element<'a, Msg> {
    container(space().height(1)).style(tema::divisoria).into()
}

fn janela_editar_perfil<'a>(ctx: ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let c = tema::cores();
    let Some(ed) = ctx.edicao_perfil else {
        return text("Não foi possível carregar os dados da conta.")
            .size(14)
            .style(fraco)
            .into();
    };
    let cabecalho = container(
        row![
            text("Editar perfil").size(20).font(negrito()),
            space().width(Length::Fill),
            button(crate::ui::efeitos::ico(
                icones::fechar(),
                18.0,
                c.texto_medio
            ))
            .padding(7)
            .style(tema::botao_secundario)
            .on_press(Msg::FechaConfiguracoes),
        ]
        .align_y(Alignment::Center),
    )
    .padding(iced::Padding {
        top: 16.0,
        right: 16.0,
        bottom: 12.0,
        left: 28.0,
    });
    let campos = scrollable(
        column![
            perfil::editor_perfil(&ctx, ed),
            crate::ui::loja::secao_editor(ctx.uid, ctx.nome_atual),
            crate::ui::jogos_perfil::editor(&ed.jogos),
            // Room for the save bar, which floats over the end of the list.
            space().height(if ctx.perfil_alterado { 56 } else { 0 }),
        ]
        .spacing(32)
        .padding(iced::Padding {
            top: 8.0,
            right: 24.0,
            bottom: 28.0,
            left: 28.0,
        }),
    )
    .height(Length::Fill);
    let previa = container(perfil::cartao_do_editor(&ctx, ed))
        // Room above for the frames that rise over the card.
        .padding(iced::Padding {
            top: 34.0,
            right: 28.0,
            left: 16.0,
            ..Default::default()
        });
    let corpo = column![
        cabecalho,
        row![container(campos).width(Length::Fill), previa]
    ];
    let mut camadas = iced::widget::stack![corpo];
    if ctx.perfil_alterado {
        camadas = camadas.push(
            container(perfil::barra_de_salvar(ed))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::End)
                .padding(16),
        );
    }
    container(camadas)
        .width((ctx.janela.width - 60.0).clamp(560.0, 920.0))
        .height((ctx.janela.height - 60.0).clamp(300.0, 760.0))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(c.fundo)),
            text_color: Some(c.texto),
            border: iced::border::rounded(16),
            shadow: tema::sombra(),
            ..Default::default()
        })
        .into()
}

pub fn modal_configuracoes<'a>(ctx: ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    if ctx.so_perfil {
        return janela_editar_perfil(ctx);
    }
    let c = tema::cores();

    // 1. Barra lateral de abas (esquerda)
    let mut menu_lateral = Column::new().spacing(4).padding(14).width(260);
    // Cabeçalho do usuário (print 12): foto, nome e atalho para editar o perfil.
    menu_lateral = menu_lateral.push(crate::ui::efeitos::com_hover(
        "cfg-cabecalho",
        button(
            row![
                crate::ui::avatar::avatar(
                    ctx.avatar_url,
                    ctx.uid,
                    ctx.nome_atual,
                    44.0,
                    None,
                    c.lateral
                ),
                column![
                    text(ctx.nome_atual).size(15).font(negrito()),
                    // Com o mouse em cima, o @ dá lugar ao atalho (print 12).
                    if crate::anim::dentro("cfg-cabecalho") {
                        Element::from(
                            row![
                                crate::ui::efeitos::ico(icones::lapis(), 12.0, c.texto),
                                text("Editar perfil").size(13),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                    } else {
                        text(format!("@{}", ctx.usuario))
                            .size(13)
                            .style(fraco)
                            .into()
                    },
                ]
                .spacing(1),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([6, 8])
        .style(tema::item_de_lista)
        .on_press(Msg::AbreEditarPerfil),
    ));
    menu_lateral = menu_lateral.push(space().height(10));

    menu_lateral = menu_lateral.push(
        text_input("Buscar", ctx.busca)
            .on_input(Msg::BuscaConfig)
            .padding([9, 10])
            .size(14)
            .style(tema::campo),
    );
    menu_lateral = menu_lateral.push(space().height(6));

    let mut lista = Column::new().spacing(2);
    let mut algum = false;
    for (grupo, abas) in AbaConfig::GRUPOS {
        let visiveis: Vec<AbaConfig> = abas
            .iter()
            .copied()
            .filter(|a| a.combina(ctx.busca))
            .collect();
        if visiveis.is_empty() {
            continue;
        }
        if algum {
            lista = lista.push(container(divisoria()).padding([8, 8]));
        }
        algum = true;
        lista = lista
            .push(
                container(text(grupo).size(13).style(fraco)).padding(iced::Padding {
                    top: 2.0,
                    right: 10.0,
                    bottom: 4.0,
                    left: 10.0,
                }),
            )
            .extend(visiveis.into_iter().map(|aba| item_da_aba(aba, &ctx)));
    }
    if !algum {
        lista =
            lista.push(container(text("Nada encontrado.").size(14).style(fraco)).padding([8, 10]));
    }
    menu_lateral = menu_lateral.push(
        scrollable(container(lista).padding(iced::Padding::ZERO.right(10.0)))
            .height(Length::Fill)
            .style(tema::rolagem),
    );
    menu_lateral = menu_lateral.push(
        button(
            row![
                svg(icones::deslogar())
                    .width(18)
                    .height(18)
                    .style(tema::icone_cor(c.perigo_texto())),
                text("Sair").size(15).color(c.perigo_texto()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([7, 10])
        .style(tema::item_de_lista)
        .on_press(Msg::Deslogar),
    );

    let painel_lateral = container(menu_lateral)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(c.lateral)),
            text_color: Some(c.texto),
            border: iced::Border {
                radius: iced::border::Radius {
                    top_left: 16.0,
                    bottom_left: 16.0,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        });

    // 2. Área de conteúdo da aba ativa (direita)
    let conteudo_aba: Element<'a, Msg> = match ctx.aba_ativa {
        AbaConfig::VozVideo => column![
            renderiza_aba_audio(&ctx),
            entre_secoes(),
            renderiza_aba_video(&ctx)
        ]
        .spacing(14)
        .into(),
        AbaConfig::Atalhos => renderiza_aba_atalhos(&ctx),
        AbaConfig::Aparencia => renderiza_aba_aparencia(&ctx),
        AbaConfig::Conta | AbaConfig::Perfil => renderiza_aba_conta(&ctx),
        AbaConfig::Notificacoes => renderiza_aba_notificacoes(&ctx),
        AbaConfig::Sistema => renderiza_aba_sistema(&ctx),
        AbaConfig::JogosRegistrados => renderiza_aba_jogos(&ctx),
    };

    let cabecalho_conteudo = container(
        row![
            text(ctx.aba_ativa.rotulo())
                .size(16)
                .font(negrito())
                .width(Length::Fill),
            button(
                svg(icones::fechar())
                    .width(20)
                    .height(20)
                    .style(tema::icone_cor(c.texto_medio))
            )
            .padding(6)
            .style(tema::item_de_lista)
            .on_press(Msg::FechaConfiguracoes),
        ]
        .align_y(Alignment::Center),
    )
    .padding([10, 18]);

    let painel_conteudo = container(column![
        cabecalho_conteudo,
        divisoria(),
        scrollable(
            container(container(conteudo_aba).max_width(700))
                .center_x(Length::Fill)
                .padding([36, 40])
        )
        .id(ID_ROLAGEM)
        .on_scroll(|_| Msg::MedeConfig)
        .height(Length::Fill)
        .style(tema::rolagem),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(iced::Background::Color(c.fundo)),
        text_color: Some(c.texto),
        border: iced::Border {
            radius: iced::border::Radius {
                top_right: 16.0,
                bottom_right: 16.0,
                ..Default::default()
            },
            ..Default::default()
        },
        ..Default::default()
    });

    // Overlay grande no meio da janela (o app continua visível atrás); Esc fecha.
    let largura = (ctx.janela.width - 80.0).clamp(640.0, 1400.0);
    let altura = (ctx.janela.height - 80.0).clamp(420.0, 870.0);
    container(row![
        painel_lateral,
        crate::linha_vertical(),
        painel_conteudo
    ])
    .width(largura)
    .height(altura)
    .clip(true)
    .style(move |_| container::Style {
        background: Some(iced::Background::Color(c.fundo)),
        border: iced::Border {
            radius: tema::RAIO_GRANDE.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .into()
}

/// Popup to register a program that is open now as a game.
pub fn popup_adicionar_jogo<'a>(
    processos: &'a [String],
    registrados: &[crate::jogos_registrados::JogoRegistrado],
    filtro: &'a str,
) -> Element<'a, Msg> {
    let busca = filtro.trim().to_lowercase();
    let mut achados = processos
        .iter()
        .filter(|p| busca.is_empty() || p.contains(&busca))
        .filter(|p| !registrados.iter().any(|j| j.exec.as_ref() == Some(*p)))
        .peekable();
    let lista: Element<'a, Msg> = if achados.peek().is_none() {
        container(
            text("Nenhum programa aberto com esse nome.")
                .size(14)
                .style(fraco),
        )
        .center(Length::Fill)
        .height(220)
        .into()
    } else {
        scrollable(
            Column::with_children(achados.map(|p| {
                button(crate::ui::uma_linha::uma_linha(p).size(14))
                    .width(Length::Fill)
                    .padding([8, 10])
                    .style(tema::item_de_lista)
                    .on_press(Msg::JogosRegAdiciona(p.clone()))
                    .into()
            }))
            .spacing(1),
        )
        .height(220)
        .style(tema::rolagem)
        .into()
    };
    container(
        column![
            text("Adicionar jogo").size(15).font(negrito()),
            text_input("Buscar programa aberto", filtro)
                .on_input(Msg::JogosRegFiltro)
                .padding([9, 10])
                .size(14)
                .style(tema::campo),
            lista,
        ]
        .spacing(10),
    )
    .padding(12)
    .width(300)
    .style(tema::flutuante)
    .into()
}

/// Rolagem do conteúdo da aba: volta ao topo ao trocar de aba.
pub const ID_ROLAGEM: &str = "config-rolagem";

// --- Conteúdo da Aba Áudio ---

/// Um dispositivo na lista suspensa.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpcaoDisp {
    guid: String,
    nome: String,
}

impl std::fmt::Display for OpcaoDisp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.nome)
    }
}

fn opcoes(lista: &[crate::dispositivos::DispositivoAudio]) -> Vec<OpcaoDisp> {
    lista
        .iter()
        .map(|d| OpcaoDisp {
            guid: d.guid.clone(),
            nome: nome_de_dispositivo(&d.nome),
        })
        .collect()
}

/// "default: USB PnP Audio Device Mono" → "USB PnP Audio Device Mono (padrão)".
/// O libwebrtc cola o prefixo cru no dispositivo padrão do sistema.
pub(crate) fn nome_de_dispositivo(nome: &str) -> String {
    match nome.strip_prefix("default:") {
        Some(resto) if !resto.trim().is_empty() => format!("{} (padrão)", resto.trim()),
        _ => nome.to_string(),
    }
}

/// Setting that turns on and off: name, one line of help, switch on the right.
fn ajuste<'a>(
    titulo: &'static str,
    ajuda: &'static str,
    ligado: bool,
    msg: Msg,
) -> Element<'a, Msg> {
    let mut textos = column![text(titulo).size(15).font(negrito())]
        .spacing(3)
        .width(Length::Fill);
    if !ajuda.is_empty() {
        textos = textos.push(text(ajuda).size(14).style(fraco));
    }
    row![textos, interruptor(ligado, msg)]
        .spacing(24)
        .align_y(Alignment::Center)
        .into()
}

/// The level right now, and the handle of the lowest one that is sent: yellow
/// stays here, green goes out.
fn barra_de_sensibilidade<'a>(nivel: f32, limiar: u8) -> Element<'a, Msg> {
    let c = tema::cores();
    let parte = |largura: f32, cor: Color| {
        container(space().height(8))
            .width(Length::FillPortion((largura * 10.0) as u16))
            .style(move |_| container::Style {
                background: Some(cor.into()),
                border: iced::border::rounded(4),
                ..Default::default()
            })
    };
    let nivel = nivel.clamp(0.0, 100.0);
    let cor = if nivel >= f32::from(limiar) {
        c.sucesso_forte
    } else {
        c.alerta
    };
    let mut barra = row![];
    if nivel >= 0.1 {
        barra = barra.push(parte(nivel, cor));
    }
    if nivel <= 99.9 {
        barra = barra.push(space().width(Length::FillPortion(((100.0 - nivel) * 10.0) as u16)));
    }
    let trilho = container(barra)
        .width(Length::Fill)
        .height(8)
        .style(move |_| container::Style {
            background: Some(c.forte.into()),
            border: iced::border::rounded(4),
            ..Default::default()
        });
    iced::widget::stack![
        container(trilho).height(24).align_y(Alignment::Center),
        slider(0..=100, limiar, Msg::DefineSensibilidade)
            .step(1)
            .on_release(Msg::SalvaSensibilidade)
            .height(24)
            .style(|t: &iced::Theme, st| {
                let mut e = tema::estilo_slider(t, st);
                e.rail.backgrounds = (Color::TRANSPARENT.into(), Color::TRANSPARENT.into());
                e
            }),
    ]
    .into()
}

fn campo_rotulado<'a>(rotulo_txt: &'a str, corpo: Element<'a, Msg>) -> Column<'a, Msg> {
    column![text(rotulo_txt).size(14).style(fraco), corpo].spacing(6)
}

/// Slider 0–100% do volume do sistema (aplica ao soltar).
pub(crate) fn slider_volume<'a>(mic: bool, valor: Option<f32>) -> Element<'a, Msg> {
    let c = tema::cores();
    match valor {
        Some(v) => row![
            slider(0.0..=1.0, v, move |x| Msg::VolumeSistema(mic, x))
                .step(0.01_f32)
                .on_release(Msg::AplicaVolumeSistema(mic))
                .style(tema::estilo_slider)
                .width(Length::Fill),
            text(format!("{:.0}%", v * 100.0))
                .size(13)
                .width(40)
                .color(c.texto_medio),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into(),
        None => text("Volume do sistema indisponível (precisa do wpctl/PipeWire).")
            .size(13)
            .style(fraco)
            .into(),
    }
}

fn renderiza_aba_audio<'a>(ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let c = tema::cores();
    let pa = ctx.painel_audio;
    let entradas = opcoes(&pa.entradas);
    let saidas = opcoes(&pa.saidas);
    let sel_e = pa
        .entrada_selecionada
        .as_ref()
        .and_then(|g| entradas.iter().find(|o| &o.guid == g).cloned());
    let sel_s = pa
        .saida_selecionada
        .as_ref()
        .and_then(|g| saidas.iter().find(|o| &o.guid == g).cloned());
    let lista_e: Element<'a, Msg> = if entradas.is_empty() {
        text("Nenhum microfone detectado.")
            .size(14)
            .style(fraco)
            .into()
    } else {
        pick_list(entradas, sel_e, |o| Msg::SelecionaEntradaAudio(o.guid))
            .placeholder("Escolha o microfone")
            .width(Length::Fill)
            .padding([8, 12])
            .text_size(13)
            .style(tema::lista_suspensa)
            .menu_style(tema::menu_suspenso)
            .into()
    };
    let lista_s: Element<'a, Msg> = if saidas.is_empty() {
        text("Nenhuma saída de som detectada.")
            .size(14)
            .style(fraco)
            .into()
    } else {
        pick_list(saidas, sel_s, |o| Msg::SelecionaSaidaAudio(o.guid))
            .placeholder("Escolha a saída")
            .width(Length::Fill)
            .padding([8, 12])
            .text_size(13)
            .style(tema::lista_suspensa)
            .menu_style(tema::menu_suspenso)
            .into()
    };

    let mut col = Column::new().spacing(18);
    col = col.push(titulo("Voz"));
    col = col.push(
        row![
            campo_rotulado("Microfone", lista_e).width(Length::FillPortion(1)),
            campo_rotulado("Alto-falante", lista_s).width(Length::FillPortion(1)),
        ]
        .spacing(24),
    );
    col = col.push(
        row![
            campo_rotulado("Volume do microfone", slider_volume(true, ctx.volume_mic))
                .width(Length::FillPortion(1)),
            campo_rotulado(
                "Volume do alto-falante",
                slider_volume(false, ctx.volume_saida)
            )
            .width(Length::FillPortion(1)),
        ]
        .spacing(24),
    );
    let vol_chamada = ctx.prefs.volume_chamada.min(200);
    col = col.push(campo_rotulado(
        "Volume das vozes e transmissões na chamada",
        row![
            slider(0..=200u16, vol_chamada, Msg::DefineVolumeChamada)
                .step(5u16)
                .style(tema::estilo_slider)
                .width(Length::Fill),
            text(format!("{vol_chamada}%"))
                .size(13)
                .width(40)
                .color(c.texto_medio),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into(),
    ));

    // Teste de microfone com medidor em segmentos.
    let btn_teste = button(
        text(if pa.testando_mic {
            "Parar teste"
        } else {
            "Teste do microfone"
        })
        .size(14),
    )
    .padding([9, 16])
    .style(tema::botao_primario)
    .on_press(Msg::AlternaTesteMic);
    const SEGMENTOS: usize = 60;
    let acesos = ((pa.nivel_mic / 100.0).clamp(0.0, 1.0) * SEGMENTOS as f32).round() as usize;
    let medidor = row((0..SEGMENTOS).map(|i| -> Element<'a, Msg> {
        let ligado = pa.testando_mic && i < acesos;
        container(space().width(Length::Fill).height(24))
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(if ligado {
                    c.sucesso_forte
                } else {
                    c.forte
                })),
                border: iced::Border {
                    radius: 2.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    }))
    .spacing(4);
    col = col.push(
        row![btn_teste, medidor]
            .spacing(16)
            .align_y(Alignment::Center),
    );

    if ctx.ptt.ativo {
        // With push to talk the key decides.
    } else {
        col = col.push(ajuste(
            "Ajustar automaticamente a sensibilidade de entrada",
            "Desligue para escolher o volume a partir do qual a sua voz é transmitida.",
            pa.sensibilidade.is_none(),
            Msg::AlternaSensibilidadeAutomatica,
        ));
        if let Some(limiar) = pa.sensibilidade {
            col = col.push(barra_de_sensibilidade(pa.nivel_mic, limiar));
        }
    }

    col = col.push(ajuste(
        "Supressão de ruído avançada",
        "Tira teclado, ventilador e barulho de fundo do microfone.",
        pa.supressao_ruido,
        Msg::AlternaSupressaoRuido,
    ));

    col = col.push(entre_secoes());
    col = col.push(titulo("Sons do aplicativo"));

    // Mesma grade de duas colunas da seção "Voz", para os sliders terem a
    // mesma largura; liga/desliga sempre como interruptor.
    let slider_pct = |valor: u8, msg: fn(u8) -> Msg| -> Element<'a, Msg> {
        row![
            slider(0..=100, valor, msg)
                .step(1)
                .style(tema::estilo_slider)
                .width(Length::Fill),
            text(format!("{valor}%"))
                .size(13)
                .width(40)
                .color(c.texto_medio),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    };
    col = col.push(
        row![
            campo_rotulado(
                "Volume do toque de chamada",
                slider_pct(ctx.prefs.volume_toque, Msg::DefineVolumeToque)
            )
            .width(Length::FillPortion(1)),
            campo_rotulado(
                "Volume dos efeitos e do soundboard",
                slider_pct(ctx.prefs.volume_efeitos, Msg::DefineVolumeEfeitos)
            )
            .width(Length::FillPortion(1)),
        ]
        .spacing(24),
    );
    col = col.push(
        row![
            campo_rotulado(
                "Toque de chamada",
                pick_list(
                    crate::som::Melodia::TODAS,
                    Some(ctx.prefs.melodia),
                    Msg::EscolheToque
                )
                .width(Length::Fill)
                .text_size(15)
                .padding([10, 12])
                .style(tema::lista_suspensa)
                .menu_style(tema::menu_suspenso)
                .into()
            )
            .width(Length::FillPortion(1)),
            container(
                button(
                    row![
                        svg(icones::volume())
                            .width(16)
                            .height(16)
                            .style(tema::icone_cor(c.texto)),
                        text("Ouvir").size(14),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([10, 16])
                .style(tema::botao_secundario)
                .on_press(Msg::TestaToque)
            )
            .width(Length::FillPortion(1)),
        ]
        .spacing(24)
        .align_y(Alignment::End),
    );
    col = col.push(ajuste(
        "Tocar som quando alguém ligar",
        "",
        ctx.prefs.som_do_toque,
        Msg::AlternaSomDoToque,
    ));
    col = col.push(ajuste(
        "Ouvir o soundboard dos outros",
        "",
        !ctx.prefs.soundboard_mudo,
        Msg::AlternaMuteSoundboardGlobal,
    ));
    col.into()
}

// --- Conteúdo da Aba Vídeo ---
fn renderiza_aba_video<'a>(ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let mut col = Column::new().spacing(14);

    // Câmera
    let mut col_cam = Column::new().spacing(6);
    col_cam = col_cam.push(titulo("Câmera"));

    if ctx.cameras.is_empty() {
        col_cam = col_cam.push(
            text("Nenhuma câmera detectada em /dev/video*.")
                .size(13)
                .style(fraco),
        );
    } else {
        let opcoes: Vec<(usize, String)> = ctx
            .cameras
            .iter()
            .map(|c| (c.indice, c.nome.clone()))
            .collect();
        let atual = ctx
            .camera_selecionada
            .or_else(|| ctx.cameras.first().map(|c| c.indice))
            .unwrap_or(0);
        col_cam = col_cam.push(crate::ui::tela::segmentos(
            &opcoes,
            atual,
            Msg::SelecionaCameraConfig,
        ));
    }
    col = col.push(col_cam);

    // Espelhar vídeo
    col = col.push(ajuste(
        "Espelhar minha câmera",
        "Só para você: os outros veem a imagem normal.",
        ctx.espelhar_camera,
        Msg::AlternaEspelharCamera,
    ));

    col = col.push(entre_secoes());

    // Transmissão de Tela
    let mut col_tela = Column::new().spacing(6);
    col_tela = col_tela.push(titulo("Transmissão de tela"));
    col_tela = col_tela.push(
        text("Ajuste a resolução e taxa de quadros padrão ao apresentar a tela.")
            .size(13)
            .style(fraco),
    );

    col_tela = col_tela.push(
        text(format!("Atual: {}", ctx.perfil_tela.rotulo()))
            .size(13)
            .style(fraco),
    );
    col_tela = col_tela.push(crate::ui::tela::seletor_de_qualidade(
        ctx.perfil_tela,
        Msg::SelecionaPerfilTelaConfig,
    ));
    col = col.push(col_tela);

    col.into()
}

// --- Conteúdo da Aba Atalhos ---
fn renderiza_aba_atalhos<'a>(ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut col = Column::new().spacing(14);

    let mut col_ptt = Column::new().spacing(8);
    col_ptt = col_ptt.push(titulo("Apertar para falar"));

    col_ptt = col_ptt.push(ajuste(
        "Usar apertar para falar",
        "O microfone só transmite enquanto a tecla estiver pressionada.",
        ctx.ptt.ativo,
        Msg::AlternaPttAtivo,
    ));

    if ctx.ptt.ativo {
        let texto_btn = if ctx.capturando_ptt {
            "Pressione qualquer tecla ou Esc para cancelar...".to_string()
        } else {
            format!("Tecla atual: {}", ctx.ptt.rotulo)
        };

        let linha_tecla = row![
            text("Tecla de atalho:").size(14),
            button(text(texto_btn).size(13).font(negrito()))
                .padding([6, 12])
                .style(if ctx.capturando_ptt {
                    tema::botao_primario
                } else {
                    tema::botao_secundario
                })
                .on_press(if ctx.capturando_ptt {
                    Msg::CancelaCapturaPtt
                } else {
                    Msg::IniciaCapturaPtt
                }),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        col_ptt = col_ptt.push(linha_tecla);
    }

    col = col.push(col_ptt);
    col = col.push(entre_secoes());

    // Mudo, surdo, atender e desligar: clique e aperte a tecla nova.
    col = col.push(titulo("Outros atalhos"));
    col = col.push(
        text("Clique na tecla e aperte a combinação nova (Esc cancela).")
            .size(13)
            .style(fraco),
    );
    for (id, nome, _) in crate::atalhos::ACOES
        .iter()
        .filter(|(id, _, _)| *id != "ptt")
    {
        let capturando = ctx.capturando_atalho == Some(*id);
        let combo = ctx.atalhos.combo(id);
        let tecla = button(
            text(if capturando {
                "Aperte a tecla…".to_string()
            } else {
                combo
            })
            .size(13)
            .font(negrito()),
        )
        .padding([5, 12])
        .style(if capturando {
            tema::botao_primario
        } else {
            tema::botao_secundario
        })
        .on_press(Msg::CapturaAtalho((*id).to_string()));
        col = col.push(
            row![
                text(*nome).size(14).width(Length::Fill),
                tecla,
                button(text("Padrão").size(13))
                    .padding([4, 8])
                    .style(tema::botao_secundario)
                    .on_press(Msg::RestauraAtalho((*id).to_string())),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if let Some(a) = ctx.aviso_atalho {
        col = col.push(text(a.to_string()).size(13).style(texto_perigo));
    }
    col = col.push(entre_secoes());

    // On Hyprland the portal only works with these lines in its configuration.
    col = col.push(titulo("Fora do app"));
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        let lua = crate::atalhos::hyprland_em_lua();
        let mut linhas = String::new();
        for (id, _, _) in crate::atalhos::ACOES.iter() {
            let combo = if *id == "ptt" {
                ctx.ptt.rotulo.clone()
            } else {
                ctx.atalhos.combo(id)
            };
            linhas.push_str(&crate::atalhos::linha_hyprland(id, &combo, lua));
            linhas.push('\n');
        }
        col = col.push(
            text(format!(
                "Para os atalhos valerem com o app fora de foco, cole no {}:",
                if lua { "hyprland.lua" } else { "hyprland.conf" }
            ))
            .size(13)
            .style(fraco),
        );
        col = col.push(
            container(
                text(linhas.trim_end().to_owned())
                    .size(13)
                    .font(iced::Font::MONOSPACE),
            )
            .padding(10)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(c.palco)),
                border: iced::Border {
                    radius: tema::RAIO.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
        col = col.push(
            button(text("Copiar linhas").size(13))
                .padding([6, 12])
                .style(tema::botao_secundario)
                .on_press(Msg::CopiaTexto(linhas)),
        );
    } else {
        col = col.push(
            text(if ctx.portal_global_ativo {
                "Os atalhos valem mesmo com o Linchat em segundo plano."
            } else {
                "Por enquanto os atalhos só valem com a janela do Linchat em foco."
            })
            .size(13)
            .style(fraco),
        );
    }
    col = col.push(entre_secoes());

    // Ajuda e diagnóstico: os botões do topo da sala saíram.
    col = col.push(titulo("Ajuda e diagnóstico"));
    col = col.push(
        row![
            button(text("Manual (F1)").size(14))
                .padding([6, 12])
                .style(tema::botao_secundario)
                .on_press(Msg::AbreManual),
            button(text("Diagnóstico de rede (Ctrl+Shift+D)").size(14))
                .padding([6, 12])
                .style(tema::botao_secundario)
                .on_press(Msg::TogglePainelDiagnostico),
        ]
        .spacing(8),
    );

    col.into()
}

// --- Conteúdo da Aba Aparência ---
fn renderiza_aba_aparencia<'a>(ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let mut col = Column::new().spacing(12);

    // 1. Tema e cores
    let mut cab = row![titulo("Tema"), space().width(Length::Fill)].align_y(Alignment::Center);
    if tema::wallust_disponivel() {
        cab = cab.push(
            button(text("Recarregar Wallust").size(14))
                .padding([6, 12])
                .style(tema::botao_secundario)
                .on_press(Msg::Tema(crate::ui::tema::TemaMsg::RecarregarWallust)),
        );
    }
    col = col.push(cab);
    col = col.push(crate::ui::tema::grade(&ctx.temas, &ctx.tema_atual).map(Msg::Tema));
    col = col.push(entre_secoes());

    // 2. Densidade visual
    col = col.push(titulo("Densidade"));
    col = col.push(crate::ui::layout::seletor_densidade(ctx.densidade));
    col = col.push(entre_secoes());

    // Desempenho (como no Discord): menos movimento e GIF sob demanda.
    let desemp = crate::desempenho::atual();
    col = col.push(titulo("Desempenho"));
    col = col.push(ajuste(
        "Reduzir animações",
        "Desliga as transições. GIFs só andam com o mouse em cima.",
        desemp.reduz_animacoes,
        Msg::AlternaReduzAnimacoes,
    ));
    col = col.push(ajuste(
        "Animar GIFs só com o mouse em cima",
        "Avatares, banners e figurinhas ficam parados até você passar o mouse.",
        desemp.gif_so_hover,
        Msg::AlternaGifSoHover,
    ));
    col.into()
}

// --- Conteúdo da Aba Conta ---
fn renderiza_aba_conta<'a>(ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let c = tema::cores();
    let Some(ed) = ctx.edicao_perfil else {
        return text("Não foi possível carregar os dados da conta.")
            .size(14)
            .style(fraco)
            .into();
    };

    // Who is signed in: banner, picture and the two names.
    let dado = |rotulo: &'static str, valor: &'a str| {
        column![
            text(rotulo).size(14).style(fraco),
            text(valor).size(15).font(negrito())
        ]
        .spacing(2)
    };
    let cor = ed
        .cor
        .as_deref()
        .and_then(perfil::parse_hex_color)
        .unwrap_or_else(|| crate::avatar::cor_da_pessoa(ctx.uid, ctx.avatar_url));
    let faixa = crate::ui::previa::faixa(ctx.banner_url, cor, 96.0, space().into());
    let foto = container(crate::ui::avatar::avatar(
        ctx.avatar_url,
        ctx.uid,
        ctx.nome_atual,
        76.0,
        None,
        c.elevado,
    ))
    .padding(5)
    .style(move |_| container::Style {
        background: Some(iced::Background::Color(c.elevado)),
        border: iced::border::rounded(43),
        ..Default::default()
    });
    let cartao = container(column![
        iced::widget::stack![
            column![faixa, space().height(48)],
            container(foto).padding(iced::Padding {
                top: 56.0,
                left: 14.0,
                ..Default::default()
            }),
            container(
                button(text("Editar perfil").size(14))
                    .padding([7, 14])
                    .style(tema::botao_primario)
                    .on_press(Msg::AbreEditarPerfil),
            )
            .width(Length::Fill)
            .align_x(Alignment::End)
            .padding(iced::Padding {
                top: 108.0,
                right: 16.0,
                ..Default::default()
            }),
        ],
        row![
            dado("Nome de exibição", ctx.nome_atual).width(Length::Fill),
            dado("Nome de usuário", ctx.usuario).width(Length::Fill),
        ]
        .spacing(16)
        .padding(iced::Padding {
            top: 6.0,
            right: 20.0,
            bottom: 18.0,
            left: 20.0,
        }),
    ])
    .style(tema::painel_elevado_grande);

    let senha = |dica: &'static str, valor: &'a str, msg: fn(String) -> Msg| {
        text_input(dica, valor)
            .secure(true)
            .on_input(msg)
            .padding([10, 12])
            .size(14)
            .style(tema::campo)
    };
    let mut col = column![
        cartao,
        titulo("Alterar senha"),
        senha("Senha atual", &ed.senha_atual, Msg::RascunhoSenhaAtual),
        row![
            senha(
                "Nova senha (8 caracteres ou mais)",
                &ed.senha_nova,
                Msg::RascunhoSenhaNova
            ),
            senha(
                "Repita a nova senha",
                &ed.senha_nova_confirma,
                Msg::RascunhoSenhaNovaConfirma
            ),
        ]
        .spacing(12),
        button(
            text(if ed.trocando_senha {
                "Alterando…"
            } else {
                "Alterar senha"
            })
            .size(14)
        )
        .padding([8, 16])
        .style(tema::botao_primario)
        .on_press_maybe((!ed.trocando_senha).then_some(Msg::SubmeteTrocaSenha)),
    ]
    .spacing(14);
    if let Some(t) = &ed.sucesso {
        col = col.push(text(t.as_str()).size(14).color(c.sucesso_forte));
    }
    if let Some(e) = &ed.erro {
        col = col.push(text(e.as_str()).size(14).style(texto_perigo));
    }

    col = col.push(space().height(6)).push(titulo("Apagar conta"));
    if ed.confirma_apagar {
        col = col
            .push(
                text("Sua conta, suas mensagens e suas amizades são apagadas para sempre.")
                    .size(14)
                    .style(texto_perigo),
            )
            .push(senha(
                "Digite a sua senha para confirmar",
                &ed.senha_apagar,
                Msg::RascunhoSenhaApagarConta,
            ))
            .push(
                row![
                    button(
                        text(if ed.apagando {
                            "Apagando…"
                        } else {
                            "Apagar para sempre"
                        })
                        .size(14)
                    )
                    .padding([8, 16])
                    .style(tema::botao_perigo)
                    .on_press_maybe((!ed.apagando).then_some(Msg::SubmeteApagarConta)),
                    button(text("Cancelar").size(14))
                        .padding([8, 16])
                        .style(tema::botao_secundario)
                        .on_press(Msg::CancelaConfirmacaoApagarConta),
                ]
                .spacing(8),
            );
    } else {
        col = col.push(
            button(text("Apagar minha conta").size(14))
                .padding([8, 16])
                .style(tema::botao_perigo)
                .on_press(Msg::IniciaConfirmacaoApagarConta),
        );
    }
    col.into()
}

// --- Conteúdo da Aba Notificações ---
fn renderiza_aba_notificacoes<'a>(ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let linha = |ligado: bool, titulo: &'static str, ajuda: &'static str, msg: Msg| {
        ajuste(titulo, ajuda, ligado, msg)
    };
    let mut col = Column::new().spacing(14);
    col = col.push(titulo("Notificações do sistema"));
    col = col.push(linha(
        ctx.prefs.notificar_mensagens,
        "Mensagens",
        "Avisar de mensagem nova quando a janela não está à vista. Conversas silenciadas ficam de fora.",
        Msg::AlternaNotificaMensagens,
    ));
    col = col.push(linha(
        ctx.prefs.notificar_mencoes,
        "Menções",
        "Avisar quando alguém citar você com @, mesmo em conversa silenciada.",
        Msg::AlternaNotificaMencoes,
    ));
    col = col.push(entre_secoes());
    col = col.push(titulo("Chamadas"));
    col = col.push(linha(
        ctx.prefs.som_do_toque,
        "Som de chamada",
        "Tocar o toque quando alguém ligar. O aviso do sistema vem sempre que a janela está fora de foco.",
        Msg::AlternaSomDoToque,
    ));
    col = col.push(linha(
        ctx.prefs.sons_de_retorno,
        "Sons de retorno",
        "Tons só para você ao mutar o microfone, desligar o fone, entrar ou sair da chamada, e ao começar, parar ou assistir transmissões.",
        Msg::AlternaSonsDeRetorno,
    ));
    col.into()
}

fn arquivo_autostart() -> Option<std::path::PathBuf> {
    let d = directories::BaseDirs::new()?;
    Some(d.config_dir().join("autostart").join("linchat.desktop"))
}

/// `None` when off; `Some(true)` when it opens straight in the tray.
fn autostart() -> Option<bool> {
    let entrada = std::fs::read_to_string(arquivo_autostart()?).ok()?;
    Some(entrada.contains(crate::NA_BANDEJA))
}

/// Liga/desliga a abertura com a sessão (entrada em `~/.config/autostart`), ou
/// só se ela abre na bandeja (o que liga as duas).
pub fn alterna_autostart(bandeja: bool) {
    let Some(p) = arquivo_autostart() else { return };
    let novo = match (autostart(), bandeja) {
        (Some(_), false) => None,
        (atual, true) => Some(atual != Some(true)),
        (None, false) => Some(false),
    };
    let Some(na_bandeja) = novo else {
        let _ = std::fs::remove_file(&p);
        return;
    };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let exe = super::atualizacao::exe_do_app()
        .and_then(|e| e.to_str().map(str::to_string))
        .unwrap_or_else(|| "linchat".into());
    let resto = if na_bandeja {
        format!(" {}", crate::NA_BANDEJA)
    } else {
        String::new()
    };
    let conteudo = format!(
        "[Desktop Entry]\nType=Application\nName=Linchat\nExec={exe}{resto}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    let _ = std::fs::write(p, conteudo);
}

// --- Conteúdo da aba Sistema ---
fn renderiza_aba_sistema<'a>(ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let linha = |ligado: bool, titulo: &'static str, ajuda: &'static str, msg: Msg| {
        ajuste(titulo, ajuda, ligado, msg)
    };
    let mut col = Column::new().spacing(14);
    col = col.push(titulo("Inicialização"));
    col = col.push(linha(
        autostart().is_some(),
        "Abrir o Linchat ao entrar no sistema",
        "",
        Msg::AlternaAutostart(false),
    ));
    col = col.push(linha(
        autostart() == Some(true),
        "Abrir minimizado",
        "Ao entrar no sistema, o Linchat abre só na bandeja.",
        Msg::AlternaAutostart(true),
    ));
    col = col.push(entre_secoes());
    col = col.push(titulo("Janela"));
    col = col.push(linha(
        ctx.minimizar_para_bandeja,
        "Minimizar para a bandeja ao fechar",
        "Fechar a janela deixa o app rodando na bandeja do sistema.",
        Msg::AlternaMinimizarParaBandeja,
    ));
    col = col.push(entre_secoes());
    col = col.push(titulo("Relatório de problemas"));
    col = col.push(linha(
        crate::relatorio::enviar_ligado(),
        "Enviar o log do app aos desenvolvedores ao fechar",
        "Ajuda a achar defeitos. Tokens e senhas de convite são removidos antes do envio.",
        Msg::AlternaEnviarRelatorio,
    ));
    col = col.push(entre_secoes());
    col = col.push(titulo("Atualização"));
    col = col.push(
        text("Ao abrir, o app procura uma versão nova e se atualiza sozinho.")
            .size(13)
            .style(fraco),
    );
    col = col.push(
        row![
            button(text("Verificar atualização").size(14))
                .padding([7, 14])
                .style(tema::botao_primario)
                .on_press_maybe((!ctx.atualizando).then_some(Msg::VerificaAtualizacaoManual)),
            text(ctx.atualizacao_status.unwrap_or(""))
                .size(13)
                .style(fraco),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    );
    col = col.push(entre_secoes());
    col = col.push(titulo("Sobre"));
    col = col.push(text(format!("Linchat {}", env!("CARGO_PKG_VERSION"))).size(14));
    col.into()
}

// --- Conteúdo da aba Jogos registrados ---
fn miniatura_de_jogo<'a>(capa: Option<u64>) -> Element<'a, Msg> {
    let c = tema::cores();
    match capa.and_then(|id| crate::avatar::handle_exibicao(&crate::api::capa_url(id))) {
        Some(h) => iced::widget::image(h)
            .width(36)
            .height(50)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(tema::RAIO)
            .into(),
        None => container(crate::ui::efeitos::ico(
            icones::controle(),
            18.0,
            c.texto_fraco,
        ))
        .width(36)
        .height(50)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(c.elevado)),
            border: iced::Border {
                radius: tema::RAIO.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into(),
    }
}

/// Modal de visão geral com detalhes do jogo (capa grande, processo, última atividade).
pub fn modal_visao_jogo<'a>(j: &'a crate::estado::ModalVisaoJogo) -> Element<'a, Msg> {
    let c = tema::cores();
    let capa_elem: Element<'a, Msg> = match j
        .capa
        .and_then(|id| crate::avatar::handle_exibicao(&crate::api::capa_url(id)))
    {
        Some(h) => iced::widget::image(h)
            .width(130)
            .height(180)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(tema::RAIO)
            .into(),
        None => container(crate::ui::efeitos::ico(
            icones::controle(),
            48.0,
            c.texto_fraco,
        ))
        .width(130)
        .height(180)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(c.elevado)),
            border: iced::Border {
                radius: tema::RAIO.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into(),
    };

    let cabecalho = row![
        text("Visão Geral do Jogo").size(16).font(negrito()),
        space().width(Length::Fill),
        button(
            svg(icones::fechar())
                .width(16)
                .height(16)
                .style(tema::icone_cor(c.texto_fraco)),
        )
        .padding(4)
        .style(tema::botao_secundario)
        .on_press(Msg::FechaVisaoJogo),
    ]
    .align_y(Alignment::Center);

    let mut detalhes = column![
        text(&j.nome).size(18).font(negrito()),
        row![
            container(
                text(if j.manual {
                    "Adicionado à mão"
                } else {
                    "Detectado automaticamente"
                })
                .size(13)
                .style(destaque)
            )
            .padding([2, 6])
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(c.elevado)),
                border: iced::Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        space().height(4),
        text(format!(
            "Última atividade: {}",
            crate::jogos_registrados::ha_quanto_tempo(j.ultimo)
        ))
        .size(13)
        .style(fraco),
    ]
    .spacing(4)
    .width(Length::Fill);

    if let Some(exec) = &j.exec {
        detalhes = detalhes.push(
            text(format!("Executável / Processo: {exec}"))
                .size(13)
                .style(fraco),
        );
    }

    let corpo = row![capa_elem, detalhes]
        .spacing(16)
        .align_y(Alignment::Start);

    let rodape = row![
        space().width(Length::Fill),
        button(text("Fechar").size(14))
            .padding([8, 16])
            .style(tema::botao_primario)
            .on_press(Msg::FechaVisaoJogo),
    ]
    .align_y(Alignment::Center);

    let painel = container(
        column![cabecalho, entre_secoes(), corpo, space().height(8), rodape]
            .spacing(12)
            .width(480),
    )
    .padding(20)
    .style(move |_| container::Style {
        background: Some(iced::Background::Color(c.fundo)),
        border: iced::Border {
            radius: tema::RAIO_GRANDE.into(),
            ..Default::default()
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.4),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 20.0,
        },
        ..Default::default()
    });

    crate::ui::efeitos::janela_fechavel("visao-jogo", painel.into(), 0.65, Msg::FechaVisaoJogo)
}

fn renderiza_aba_jogos<'a>(ctx: &ContextoConfiguracoes<'a>) -> Element<'a, Msg> {
    let c = tema::cores();
    let cartao = move |corpo: Element<'a, Msg>| {
        container(corpo)
            .padding(12)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(c.elevado)),
                border: iced::Border {
                    radius: tema::RAIO_GRANDE.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
    };
    let mut col = Column::new().spacing(14);

    col = col.push(titulo("Jogo atual"));
    let atual = ctx.atividade.as_ref().and_then(|a| a.jogo.as_ref());
    col = col.push(match atual {
        Some(j) => {
            let visao = crate::estado::ModalVisaoJogo {
                nome: j.nome.clone(),
                exec: None,
                capa: j.capa,
                manual: false,
                ultimo: chrono::Utc::now().timestamp_millis() as u64,
            };
            cartao(
                row![
                    button(miniatura_de_jogo(j.capa))
                        .padding(0)
                        .style(tema::botao_transparente)
                        .on_press(Msg::AbreVisaoJogo(visao.clone())),
                    column![
                        button(text(j.nome.clone()).size(14).font(negrito()))
                            .padding(0)
                            .style(tema::botao_transparente)
                            .on_press(Msg::AbreVisaoJogo(visao)),
                        row![
                            container(space().width(8).height(8)).style(move |_| {
                                container::Style {
                                    background: Some(iced::Background::Color(c.destaque)),
                                    border: iced::Border {
                                        radius: 4.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }
                            }),
                            text("Jogando agora!").size(13).style(destaque),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    interruptor(true, Msg::JogosRegAlternaAtivo(j.nome.clone())),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .into(),
            )
        }
        None => cartao(text("Nenhum jogo detectado").size(13).style(fraco).into()),
    });

    let link_adicionar = row![
        text("Não está vendo seu jogo?").size(13).style(fraco),
        button(text("Adicione-o!").size(14))
            .padding(0)
            .style(tema::botao_link)
            .on_press(Msg::JogosRegAlternaSeletor),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    col = col.push(link_adicionar);

    col = col.push(entre_secoes());

    col = col.push(titulo("Jogos adicionados"));
    col = col.push(
        text(
            "Jogos detectados e adicionados à sua biblioteca. Clique no nome para ver a visão geral ou no lápis para renomear.",
        )
        .size(13)
        .style(fraco),
    );
    if ctx.jogos_reg.is_empty() {
        col = col.push(text("Nenhum jogo registrado ainda.").size(13).style(fraco));
    }
    let mut ordenados: Vec<&crate::jogos_registrados::JogoRegistrado> =
        ctx.jogos_reg.iter().collect();
    ordenados.sort_by(|a, b| b.ultimo.cmp(&a.ultimo).then(a.nome.cmp(&b.nome)));
    for j in ordenados {
        let chave = j.exec.as_deref().unwrap_or(j.nome.as_str());
        let renomeando_este = ctx
            .jogos_reg_renomeando
            .as_ref()
            .map(|(k, _)| *k == chave || *k == j.nome.as_str())
            .unwrap_or(false);

        let visao = crate::estado::ModalVisaoJogo {
            nome: j.nome.clone(),
            exec: j.exec.clone(),
            capa: j.capa,
            manual: j.manual,
            ultimo: j.ultimo,
        };

        let miniatura = button(miniatura_de_jogo(j.capa))
            .padding(0)
            .style(tema::botao_transparente)
            .on_press(Msg::AbreVisaoJogo(visao.clone()));

        let info_col: Element<'a, Msg> = if renomeando_este {
            let rascunho = ctx
                .jogos_reg_renomeando
                .as_ref()
                .map(|(_, r)| *r)
                .unwrap_or(&j.nome);
            row![
                text_input("Novo nome do jogo…", rascunho)
                    .on_input(Msg::JogosRegRascunhoNome)
                    .padding([4, 8])
                    .size(13)
                    .style(tema::campo)
                    .width(Length::Fill),
                button(text("Salvar").size(13))
                    .padding([4, 8])
                    .style(tema::botao_primario)
                    .on_press(Msg::JogosRegSalvaNome),
                button(text("Cancelar").size(13))
                    .padding([4, 8])
                    .style(tema::botao_secundario)
                    .on_press(Msg::JogosRegCancelaRenomear),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
        } else {
            let mut info = column![
                button(text(j.nome.clone()).size(14).font(negrito()))
                    .padding(0)
                    .style(tema::botao_transparente)
                    .on_press(Msg::AbreVisaoJogo(visao)),
                text(crate::jogos_registrados::ha_quanto_tempo(j.ultimo))
                    .size(13)
                    .style(fraco),
            ]
            .spacing(2)
            .width(Length::Fill);
            if let (true, Some(e)) = (j.manual, j.exec.as_deref()) {
                info = info.push(
                    text(format!("Adicionado à mão · {e}"))
                        .size(13)
                        .style(fraco),
                );
            }
            info.into()
        };

        col = col.push(
            row![
                miniatura,
                info_col,
                crate::ui::efeitos::com_dica(
                    button(crate::ui::efeitos::ico(
                        icones::lapis(),
                        14.0,
                        c.texto_fraco
                    ))
                    .padding(6)
                    .style(tema::botao_secundario)
                    .on_press(Msg::JogosRegIniciaRenomear {
                        exec: chave.to_string(),
                        nome_atual: j.nome.clone(),
                    }),
                    "Renomear jogo",
                    iced::widget::tooltip::Position::Left,
                ),
                interruptor(j.ativo, Msg::JogosRegAlternaAtivo(chave.to_string()),),
                crate::ui::efeitos::com_dica(
                    button(crate::ui::efeitos::ico(
                        icones::lixeira(),
                        14.0,
                        c.texto_fraco
                    ))
                    .padding(6)
                    .style(tema::botao_secundario)
                    .on_press(Msg::JogosRegRemove(j.nome.clone())),
                    "Remover da lista",
                    iced::widget::tooltip::Position::Left,
                ),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }

    col.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_do_dispositivo_padrao_fica_legivel() {
        assert_eq!(
            nome_de_dispositivo("default: USB PnP Audio Device Mono"),
            "USB PnP Audio Device Mono (padrão)"
        );
        assert_eq!(nome_de_dispositivo("Fone Bluetooth"), "Fone Bluetooth");
        assert_eq!(nome_de_dispositivo("default:"), "default:");
    }

    #[test]
    fn testa_todas_as_abas_config() {
        // O perfil tem janela própria (Editar perfil): não é uma aba das configurações.
        let abas: Vec<AbaConfig> = AbaConfig::GRUPOS
            .iter()
            .flat_map(|(_, a)| a.iter().copied())
            .collect();
        assert_eq!(abas.len(), 7);
        assert!(!abas.contains(&AbaConfig::Perfil));
        assert_eq!(AbaConfig::Conta.rotulo(), "Minha conta");
        assert_eq!(AbaConfig::VozVideo.rotulo(), "Voz e vídeo");
        assert_eq!(AbaConfig::Atalhos.rotulo(), "Atalhos");
        assert_eq!(AbaConfig::Aparencia.rotulo(), "Aparência");
        assert_eq!(AbaConfig::Notificacoes.rotulo(), "Notificações");
        assert_eq!(AbaConfig::default(), AbaConfig::VozVideo);
    }
}
