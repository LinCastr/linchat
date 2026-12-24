//! Compartilhar tela em duas etapas (C10): o que transmitir, e depois som e
//! qualidade. É uma janela por cima da conversa.

use crate::ui::fluido::button;
use iced::widget::{Column, checkbox, column, container, row, space, svg, text};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::captura_tela::{FPS_DA_TELA, PerfilTela, ResolucaoTela};
use crate::{AppTocando, Msg, fraco, icones, negrito, rotulo, tema};

/// O que fica guardado entre uma transmissão e outra
/// (`~/.config/linchat/transmissao.json`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Guardado {
    resolucao: Option<String>,
    fps: Option<u32>,
    auto_bitrate: Option<bool>,
    #[serde(default)]
    todo_pc: bool,
    /// Executáveis marcados na última vez.
    #[serde(default)]
    apps: Vec<String>,
    sem_discord: Option<bool>,
}

fn caminho_guardado() -> Option<std::path::PathBuf> {
    let d = directories::ProjectDirs::from("", "", "linchat")?;
    Some(d.config_dir().join("transmissao.json"))
}

fn le_guardado() -> Guardado {
    caminho_guardado()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn chave_do_app(a: &AppTocando) -> String {
    if a.binario.is_empty() {
        a.nome.clone()
    } else {
        a.binario.clone()
    }
}

#[derive(Debug, Clone)]
pub struct ConfigCompartilharTela {
    pub perfil: PerfilTela,
    pub auto_bitrate: bool,
    pub apps: Vec<(AppTocando, bool)>,
    /// "Todo o PC": todo o som, menos o do próprio app (e da chamada).
    pub todo_pc: bool,
    /// No sound of any Discord client, even with the whole PC chosen.
    pub sem_discord: bool,
    /// A lista de sons está aberta (popup abaixo do botão).
    pub som_aberto: bool,
    /// Changing a stream that is already going (button "Aplicar").
    pub ajustando: bool,
    /// Ask the system again instead of using the remembered screen or window.
    pub outra_fonte: bool,
}

impl Default for ConfigCompartilharTela {
    fn default() -> Self {
        Self {
            perfil: PerfilTela::PADRAO,
            auto_bitrate: true,
            apps: Vec::new(),
            todo_pc: false,
            sem_discord: true,
            som_aberto: false,
            ajustando: false,
            outra_fonte: false,
        }
    }
}

impl ConfigCompartilharTela {
    /// Começa com o que a pessoa escolheu da última vez.
    pub fn guardada() -> Self {
        let g = le_guardado();
        let mut c = Self::default();
        if let Some(r) = g
            .resolucao
            .and_then(|n| ResolucaoTela::TODAS.into_iter().find(|r| r.rotulo() == n))
        {
            c.perfil.resolucao = r;
        }
        if let Some(f) = g.fps.filter(|f| FPS_DA_TELA.contains(f)) {
            c.perfil.fps = f;
        }
        if let Some(a) = g.auto_bitrate {
            c.auto_bitrate = a;
        }
        c.todo_pc = g.todo_pc;
        c.sem_discord = g.sem_discord.unwrap_or(true);
        c
    }

    /// Marca de novo os aplicativos escolhidos da última vez (os que ainda tocam).
    pub fn remarca_apps(&mut self) {
        let g = le_guardado();
        for (a, marcado) in &mut self.apps {
            *marcado = g.apps.contains(&chave_do_app(a));
        }
    }

    /// The sounds of the last stream, as `Comando::AjustaTela` wants them.
    pub fn sons_guardados(&self) -> Vec<String> {
        self.sons(le_guardado().apps)
    }

    /// The sounds marked in the window.
    pub fn sons_escolhidos(&self) -> Vec<String> {
        self.sons(self.marcados().map(chave_do_app).collect())
    }

    fn sons(&self, apps: Vec<String>) -> Vec<String> {
        let mut sons = if self.todo_pc { vec!["*".into()] } else { apps };
        if self.sem_discord && !sons.is_empty() {
            sons.push(crate::sala::SEM_DISCORD.into());
        }
        sons
    }

    fn marcados(&self) -> impl Iterator<Item = &AppTocando> {
        self.apps
            .iter()
            .filter(|(a, marcado)| *marcado && !(self.sem_discord && a.discord))
            .map(|(a, _)| a)
    }

    pub fn salva(&self) {
        let Some(p) = caminho_guardado() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Só troca a lista de apps quando ela foi carregada (senão apagaria a antiga).
        let apps = if self.apps.is_empty() {
            le_guardado().apps
        } else {
            self.apps
                .iter()
                .filter(|(_, m)| *m)
                .map(|(a, _)| chave_do_app(a))
                .collect()
        };
        let g = Guardado {
            resolucao: Some(self.perfil.resolucao.rotulo().to_string()),
            fps: Some(self.perfil.fps),
            auto_bitrate: Some(self.auto_bitrate),
            todo_pc: self.todo_pc,
            sem_discord: Some(self.sem_discord),
            apps,
        };
        if let Ok(j) = serde_json::to_string_pretty(&g) {
            let _ = std::fs::write(p, j);
        }
    }
}

struct Opcao<T> {
    valor: T,
    rotulo: String,
}

impl<T> Clone for Opcao<T>
where
    T: Copy,
{
    fn clone(&self) -> Self {
        Self {
            valor: self.valor,
            rotulo: self.rotulo.clone(),
        }
    }
}

impl<T> PartialEq for Opcao<T>
where
    T: PartialEq,
{
    fn eq(&self, o: &Self) -> bool {
        self.valor == o.valor
    }
}

impl<T> std::fmt::Display for Opcao<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.rotulo)
    }
}

/// Escolha única numa lista longa: uma caixa que abre o resto para baixo.
pub fn segmentos<'a, T: Copy + PartialEq + 'a>(
    opcoes: &[(T, String)],
    atual: T,
    ao_escolher: impl Fn(T) -> Msg + 'a,
) -> Element<'a, Msg> {
    let lista: Vec<Opcao<T>> = opcoes
        .iter()
        .map(|(v, r)| Opcao {
            valor: *v,
            rotulo: r.clone(),
        })
        .collect();
    let sel = lista.iter().find(|o| o.valor == atual).cloned();
    iced::widget::pick_list(lista, sel, move |o| ao_escolher(o.valor))
        .width(Length::Fill)
        .padding([8, 12])
        .text_size(13)
        .style(tema::lista_suspensa)
        .menu_style(tema::menu_suspenso)
        .into()
}

/// Escolha única entre poucas opções: botões lado a lado, a marcada mais clara.
pub fn botoes_segmentados<'a, T: Copy + PartialEq + 'a>(
    opcoes: impl IntoIterator<Item = (T, String)>,
    atual: T,
    ao_escolher: impl Fn(T) -> Msg,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let botoes = opcoes.into_iter().map(|(v, nome)| {
        let marcada = v == atual;
        button(
            container(
                text(nome)
                    .size(13)
                    .font(if marcada { negrito() } else { tema::FONTE }),
            )
            .center_x(Length::Fill),
        )
        .width(Length::Fill)
        .padding([7, 8])
        .style(move |t, st| {
            let mut e = tema::item_de_lista(t, st);
            if marcada {
                e.background = Some(Background::Color(c.destaque));
                e.text_color = c.sobre_destaque;
            } else if st == button::Status::Active {
                e.text_color = c.texto_medio;
            }
            e
        })
        .on_press(ao_escolher(v))
        .into()
    });
    container(row(botoes).spacing(2))
        .padding(3)
        .style(tema::poco)
        .into()
}

fn botoes_de_resolucao<'a>(
    perfil: PerfilTela,
    ao_mudar: impl Fn(PerfilTela) -> Msg,
) -> Element<'a, Msg> {
    botoes_segmentados(
        ResolucaoTela::TODAS.map(|r| (r, r.rotulo().to_string())),
        perfil.resolucao,
        |resolucao| {
            ao_mudar(PerfilTela {
                resolucao,
                ..perfil
            })
        },
    )
}

fn botoes_de_fps<'a>(perfil: PerfilTela, ao_mudar: impl Fn(PerfilTela) -> Msg) -> Element<'a, Msg> {
    botoes_segmentados(
        FPS_DA_TELA.map(|f| (f, format!("{f} fps"))),
        perfil.fps,
        |fps| ao_mudar(PerfilTela { fps, ..perfil }),
    )
}

/// A mesma escolha de resolução e fps, para as Configurações.
pub fn seletor_de_qualidade<'a>(
    perfil: PerfilTela,
    ao_mudar: fn(PerfilTela) -> Msg,
) -> Element<'a, Msg> {
    column![
        botoes_de_resolucao(perfil, ao_mudar),
        botoes_de_fps(perfil, ao_mudar)
    ]
    .spacing(8)
    .into()
}

/// Popup da seta do botão de tela, enquanto transmite: vale na hora.
pub fn menu_da_transmissao<'a>() -> Element<'a, Msg> {
    let perfil = ConfigCompartilharTela::guardada().perfil;
    let grupo = |nome: &'static str, botoes: Element<'a, Msg>| {
        container(column![text(nome).size(13).style(fraco), botoes].spacing(6)).padding([6, 8])
    };
    container(
        column![
            crate::ui::menu::item(
                icones::tela_off(),
                "Parar de transmitir",
                Msg::ParaTela,
                true
            ),
            grupo(
                "Resolução",
                botoes_de_resolucao(perfil, Msg::MudaTransmissao)
            ),
            grupo(
                "Quadros por segundo",
                botoes_de_fps(perfil, Msg::MudaTransmissao)
            ),
            crate::ui::menu::item(
                icones::volume(),
                "Escolher o som da transmissão",
                Msg::ConfiguraTransmissao,
                false,
            ),
        ]
        .spacing(4),
    )
    .padding(6)
    .width(320)
    .style(tema::flutuante)
    .into()
}

/// Cartão grande de escolha (de onde vem a imagem).
fn cartao_de_fonte<'a>(
    id: &'static str,
    icone: svg::Handle,
    titulo: &'static str,
    detalhe: &'static str,
    marcado: bool,
    msg: Msg,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let t = crate::anim::t(id);
    let tinta = if marcado {
        tema::texto_forte()
    } else {
        tema::mistura(c.texto_medio, tema::texto_forte(), t)
    };
    let b = button(
        container(
            column![
                crate::ui::fluido::cresce(
                    crate::ui::efeitos::ico(icone, 44.0, tinta),
                    1.0 + 0.08 * t,
                    (0.5, 0.5),
                ),
                column![
                    text(titulo).size(15).font(negrito()).color(tinta),
                    text(detalhe).size(13).style(fraco),
                ]
                .spacing(3)
                .align_x(Alignment::Center),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(178)
    .style(move |_, st| {
        let a = match st {
            button::Status::Hovered => 0.09,
            button::Status::Pressed => 0.13,
            _ => 0.05,
        };
        button::Style {
            background: Some(Background::Color(tema::veu(c.texto, a))),
            border: Border {
                // Same width always: the content must not move when chosen.
                color: if marcado {
                    c.destaque
                } else {
                    Color::TRANSPARENT
                },
                width: 2.0,
                radius: tema::RAIO_GRANDE.into(),
            },
            ..Default::default()
        }
    })
    .on_press(msg);
    crate::ui::efeitos::com_hover(id, b)
}

/// Janela "Compartilhar tela": de onde vem a imagem, qualidade e som. No
/// Wayland quem lista telas e janelas é o sistema, depois do clique.
pub fn modal_compartilhar_tela<'a>(
    cfg: &'a ConfigCompartilharTela,
    destino: &'a str,
    wayland: bool,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let marcados = cfg.marcados().count();
    let resumo = match (cfg.todo_pc, marcados) {
        (true, _) => "Som de todo o PC".to_string(),
        (_, 0) => "Sem som".to_string(),
        (_, 1) => "Som de 1 aplicativo".to_string(),
        (_, n) => format!("Som de {n} aplicativos"),
    };
    let com_som = cfg.todo_pc || marcados > 0;
    let botao_sons = button(
        row![
            crate::ui::efeitos::ico(
                if com_som {
                    icones::volume()
                } else {
                    icones::volume_mudo()
                },
                18.0,
                c.texto_medio,
            ),
            text(resumo).size(14),
            crate::ui::efeitos::ico(icones::seta_cima(), 14.0, c.texto_fraco),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([9, 12])
    .style(tema::botao_secundario)
    .on_press(Msg::AlternaSomTela);

    let mut corpo = column![
        row![
            text(if cfg.ajustando {
                "Opções da transmissão".to_string()
            } else {
                format!("Compartilhar com {destino}")
            })
            .size(20)
            .font(negrito())
            .color(tema::texto_forte())
            .width(Length::Fill),
            crate::botao_icone(icones::fechar(), false, false, Some(Msg::CancelaTela)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(20);
    if !cfg.ajustando {
        let lembrada = wayland && crate::portal_tela::tem_escolha_lembrada();
        corpo = corpo.push(if lembrada {
            row![
                cartao_de_fonte(
                    "fonte-mesma",
                    icones::tela(),
                    "A mesma da última vez",
                    "Começa na hora",
                    !cfg.outra_fonte,
                    Msg::EscolheOutraFonte(false),
                ),
                cartao_de_fonte(
                    "fonte-outra",
                    icones::grade(),
                    "Outra tela ou janela",
                    "O sistema mostra a lista",
                    cfg.outra_fonte,
                    Msg::EscolheOutraFonte(true),
                ),
            ]
            .spacing(12)
        } else {
            row![cartao_de_fonte(
                "fonte-outra",
                icones::tela(),
                if wayland {
                    "Tela ou janela"
                } else {
                    "Tela inteira"
                },
                if wayland {
                    "O sistema mostra a lista a seguir"
                } else {
                    "A tela principal"
                },
                true,
                Msg::EscolheOutraFonte(false),
            )]
        });
    }
    let campo = |nome: &'static str, e: Element<'a, Msg>| {
        column![rotulo(nome), e].spacing(8).width(Length::Fill)
    };
    corpo = corpo
        .push(
            row![
                campo(
                    "Resolução",
                    botoes_de_resolucao(cfg.perfil, Msg::MudaPerfilTela)
                ),
                campo(
                    "Quadros por segundo",
                    botoes_de_fps(cfg.perfil, Msg::MudaPerfilTela)
                ),
            ]
            .spacing(16),
        )
        .push(
            checkbox(cfg.auto_bitrate)
                .label("Baixar a qualidade quando a internet piorar")
                .on_toggle(Msg::AlternaAutoBitrate)
                .style(tema::caixa_de_marcar)
                .size(18)
                .text_size(14),
        )
        .push(
            checkbox(cfg.sem_discord)
                .label("Não transmitir o som do Discord")
                .on_toggle(Msg::AlternaSemDiscord)
                .style(tema::caixa_de_marcar)
                .size(18)
                .text_size(14),
        )
        .push(
            row![
                botao_sons,
                space().width(Length::Fill),
                button(
                    text(if cfg.ajustando {
                        "Aplicar"
                    } else {
                        "Transmitir"
                    })
                    .size(15)
                    .font(negrito())
                )
                .padding([9, 22])
                .style(tema::botao_primario)
                .on_press(Msg::ConfirmaTela),
            ]
            .align_y(Alignment::Center),
        );
    let janela = container(corpo)
        .padding(24)
        .width(680)
        .style(tema::flutuante);
    if !cfg.som_aberto {
        return janela.into();
    }
    // Popup logo acima do botão de som: nada empurra o resto da janela.
    // The row of buttons stays out of it: "Transmitir" works with the list open.
    let fora = container(
        iced::widget::mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
            .on_press(Msg::AlternaSomTela),
    )
    .padding(iced::Padding::ZERO.bottom(70));
    let popup = container(iced::widget::opaque(crate::ui::efeitos::entrada_de(
        "sons-da-tela",
        popup_sons(cfg),
        (0.0, 1.0),
    )))
    .height(Length::Fill)
    .align_y(Alignment::End)
    .padding(iced::Padding {
        left: 24.0,
        bottom: 70.0,
        ..Default::default()
    });
    iced::widget::stack![janela, fora, popup].into()
}

/// What a program calls its sound when it has nothing to say about it.
const SONS_SEM_NOME: [&str; 6] = [
    "playback",
    "playstream",
    "audiostream",
    "audio-src",
    "audio stream",
    "simple dc",
];

fn popup_sons<'a>(cfg: &'a ConfigCompartilharTela) -> Element<'a, Msg> {
    use crate::ui::escolha::linha;
    const ICONE: f32 = 32.0;
    let c = tema::cores();
    let icone_do_app = |i: svg::Handle| -> Element<'a, Msg> {
        container(crate::ui::efeitos::ico(i, 20.0, c.texto_medio))
            .center(ICONE)
            .into()
    };
    let todo = if cfg.sem_discord {
        "Menos a chamada e o Discord"
    } else {
        "Menos a chamada"
    };
    let mut lista = Column::new().spacing(2).width(Length::Fill).push(linha(
        icone_do_app(icones::volume()),
        "Todo o PC".into(),
        todo.into(),
        cfg.todo_pc,
        Msg::AlternaTodoPc,
    ));
    let some = |a: &AppTocando| cfg.sem_discord && a.discord;
    if cfg.apps.iter().all(|(a, _)| some(a)) {
        lista = lista.push(
            container(
                text("Nenhum aplicativo tocando som agora.")
                    .size(13)
                    .style(fraco),
            )
            .padding(8),
        );
    }
    for (i, (app, marcado)) in cfg.apps.iter().enumerate() {
        if some(app) {
            continue;
        }
        let marcado = *marcado && !cfg.todo_pc;
        let foto: Element<'a, Msg> = match &app.icone {
            Some(p) if p.extension().is_some_and(|e| e == "svg") => svg(svg::Handle::from_path(p))
                .width(ICONE)
                .height(ICONE)
                .into(),
            Some(p) => iced::widget::image(p.clone())
                .width(ICONE)
                .height(ICONE)
                .border_radius(6)
                .into(),
            None => icone_do_app(icones::grade()),
        };
        let midia = app.midia.trim();
        let calado = SONS_SEM_NOME.contains(&midia.to_lowercase().as_str())
            || midia.eq_ignore_ascii_case(&app.titulo)
            || midia.starts_with(['/', '-']);
        lista = lista.push(linha(
            foto,
            app.titulo.clone(),
            if calado { String::new() } else { midia.into() },
            marcado,
            Msg::MarcaApp(i, !marcado),
        ));
    }
    container(
        crate::ui::fluido::scrollable(lista)
            .height(Length::Shrink)
            .style(tema::rolagem),
    )
    .padding(8)
    .max_height(270)
    .width(360)
    .style(move |t| container::Style {
        background: Some(Background::Color(c.forte)),
        ..tema::flutuante(t)
    })
    .into()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn comeca_com_o_perfil_padrao() {
        let c = ConfigCompartilharTela::default();
        assert_eq!(c.perfil, PerfilTela::PADRAO);
        assert!(c.auto_bitrate && c.apps.is_empty());
    }

    #[test]
    fn discord_stays_out_until_asked() {
        let app = |nome: &str, discord| AppTocando {
            nome: nome.into(),
            titulo: nome.into(),
            icone: None,
            binario: String::new(),
            midia: String::new(),
            discord,
        };
        let mut c = ConfigCompartilharTela {
            apps: vec![(app("Jogo", false), true), (app("Chromium", true), true)],
            ..Default::default()
        };
        assert_eq!(c.sons_escolhidos(), ["Jogo", "-discord"]);
        c.todo_pc = true;
        assert_eq!(c.sons_escolhidos(), ["*", "-discord"]);
        c.sem_discord = false;
        assert_eq!(c.sons_escolhidos(), ["*"]);
        c.todo_pc = false;
        assert_eq!(c.sons_escolhidos(), ["Jogo", "Chromium"]);
        // Without sound there is nothing to capture.
        (c.apps, c.sem_discord) = (Vec::new(), true);
        assert!(c.sons_escolhidos().is_empty());
    }
}
