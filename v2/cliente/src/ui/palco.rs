//! Palco da chamada: avatares quando é só voz, grade 16:9 quando há vídeo, e
//! um vídeo em foco com o resto numa fila embaixo. O palco é sempre escuro.

use iced::widget::{column, container, mouse_area, row, space, stack, svg, text, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Size};

use crate::estado::Video;
use crate::ui::efeitos::Efeito;
use crate::ui::fluido::{self, button};
use crate::ui::video::{self, EstadoTransmissao};
use crate::{Msg, anim, icones, negrito, tema, ui};

/// Hover id of the whole stage: the controls over a video follow it.
pub const ID_PALCO: &str = "palco";
/// The stage in a window of its own.
pub const ID_SOLTO: &str = "palco-solto";

const AVATAR: f32 = 80.0;
const ESPACO: f32 = 8.0;
const ALTURA_FILA: f32 = 92.0;

#[derive(Clone, Copy)]
pub struct PessoaNoPalco<'a> {
    /// Conversation id (to stop ringing this person).
    pub conversa: &'a str,
    pub uid: &'a str,
    pub nome: &'a str,
    pub usuario: Option<&'a str>,
    pub avatar: Option<&'a str>,
    pub falando: bool,
    pub mudo: bool,
    pub surdo: bool,
    /// I turned this person down to 0: the ring still lights, but I hear nothing.
    pub calado: bool,
    /// Está tocando: ainda não entrou.
    pub chamando: bool,
    /// Camera on: the camera rectangle takes the place of the avatar tile.
    pub com_camera: bool,
}

#[derive(Clone, Copy)]
pub struct BarraDoPalco {
    pub mudo: bool,
    pub mudo_forcado: bool,
    pub camera: bool,
    pub apresentando: bool,
    pub menu_dispositivos_aberto: bool,
    pub menu_atividades_aberto: bool,
    pub menu_mais_aberto: bool,
    pub menu_tela_aberto: bool,
    pub sons_abertos: bool,
}

impl BarraDoPalco {
    fn algum_menu(&self) -> bool {
        self.menu_dispositivos_aberto
            || self.menu_atividades_aberto
            || self.menu_mais_aberto
            || self.menu_tela_aberto
            || self.sons_abertos
    }
}

/// The tile of the activity: who opened it and whether I am in it (minimized).
#[derive(Clone, Copy)]
pub struct Atividade<'a> {
    pub uid: &'a str,
    pub nome: &'a str,
    pub avatar: Option<&'a str>,
    pub eu_estou: bool,
}

/// Tudo que o palco desenha.
pub struct Palco<'a> {
    pub pessoas: Vec<PessoaNoPalco<'a>>,
    pub videos: &'a [Video],
    pub na_chamada: bool,
    pub barra: BarraDoPalco,
    pub pulso: bool,
    pub est: EstadoTransmissao<'a>,
    pub foco: Option<&'a Video>,
    /// Somebody in the call has the Wordle open.
    pub atividade: Option<Atividade<'a>>,
    /// The height was set from outside (divider dragged): fill it.
    pub altura_fixa: bool,
}

/// Fundo do palco: quase preto em qualquer tema, porque ali vai vídeo.
pub fn fundo() -> Color {
    let c = tema::cores();
    if tema::luminancia(c.fundo) < 0.5 {
        tema::mistura(c.palco, Color::BLACK, 0.7)
    } else {
        Color::BLACK
    }
}

/// Um degrau acima do fundo do palco (grupos de botões, blocos).
fn degrau(quanto: f32) -> Color {
    tema::mistura(fundo(), Color::WHITE, quanto)
}

const BRANCO: Color = Color::from_rgb(0.92, 0.93, 0.94);
const VERMELHO: Color = tema::rgb(0xf0565b);
const VERDE: Color = tema::rgb(0x3ddc84);

fn caixa<'a>(cor: Color, raio: f32) -> impl Fn(&iced::Theme) -> container::Style + 'a {
    move |_| container::Style {
        background: Some(Background::Color(cor)),
        border: Border {
            radius: raio.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// How many 16:9 tiles go side by side in `area`, and how wide each one is.
pub fn grade(n: usize, area: Size) -> (usize, f32) {
    let n = n.max(1);
    (1..=n)
        .map(|colunas| {
            let linhas = n.div_ceil(colunas);
            let pela_largura = (area.width - ESPACO * (colunas - 1) as f32) / colunas as f32;
            let pela_altura =
                (area.height - ESPACO * (linhas - 1) as f32) / linhas as f32 * 16.0 / 9.0;
            (colunas, pela_largura.min(pela_altura).max(0.0).floor())
        })
        .fold(
            (1, 0.0),
            |melhor, atual| {
                if atual.1 > melhor.1 { atual } else { melhor }
            },
        )
}

fn clicavel<'a>(p: &PessoaNoPalco<'a>, conteudo: Element<'a, Msg>) -> Element<'a, Msg> {
    mouse_area(conteudo)
        .interaction(iced::mouse::Interaction::Pointer)
        .on_press(Msg::AbrePrevia {
            uid: Some(p.uid.to_string()),
            nome: p.nome.to_string(),
            app: false,
        })
        .on_right_press(Msg::AbreMenuPessoa {
            uid: p.uid.to_string(),
            usuario: p.usuario.map(str::to_string),
            nome: p.nome.to_string(),
        })
        .into()
}

fn icone_mudo(p: &PessoaNoPalco<'_>) -> svg::Handle {
    if p.calado {
        icones::volume_mudo()
    } else if p.surdo {
        icones::fone_off()
    } else {
        icones::mic_off()
    }
}

/// O avatar com o anel de fala. Quem ainda está tocando fica apagado e pulsa.
fn retrato<'a>(p: &PessoaNoPalco<'a>, lado: f32, pulso: bool, fundo: Color) -> Element<'a, Msg> {
    let anel = if p.falando {
        VERDE
    } else if p.chamando && pulso {
        Color::from_rgba(1.0, 1.0, 1.0, 0.35)
    } else {
        Color::TRANSPARENT
    };
    let mut foto = ui::avatar::avatar(p.avatar, p.uid, p.nome, lado, None, fundo);
    if p.chamando {
        let veu = container(space().width(lado).height(lado))
            .style(caixa(Color { a: 0.6, ..fundo }, lado / 2.0));
        foto = stack![foto, veu].into();
    }
    container(foto)
        .padding(4)
        .style(move |_| container::Style {
            border: Border {
                color: anel,
                width: 3.0,
                radius: ((lado + 8.0) / 2.0).into(),
            },
            ..Default::default()
        })
        .into()
}

fn botao_parar_de_chamar<'a>(p: &PessoaNoPalco<'a>) -> Element<'a, Msg> {
    let b = button(ui::efeitos::ico(icones::fechar(), 12.0, Color::WHITE))
        .padding(5)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(match st {
                button::Status::Active => degrau(0.25),
                _ => VERMELHO,
            })),
            border: Border {
                color: fundo(),
                width: 2.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        })
        .on_press(Msg::ParaDeTocar {
            conversa: p.conversa.to_string(),
            uid: p.uid.to_string(),
        });
    ui::efeitos::com_dica(b, "Parar de chamar", tooltip::Position::Top)
}

/// Só voz: a foto solta no palco; o nome aparece na dica.
fn avatar_solto<'a>(p: &PessoaNoPalco<'a>, pulso: bool) -> Element<'a, Msg> {
    let lado = AVATAR + 8.0;
    let mut camadas = vec![retrato(p, AVATAR, pulso, fundo())];
    let canto = |e: Element<'a, Msg>, y: Alignment| -> Element<'a, Msg> {
        container(e)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(y)
            .into()
    };
    if p.chamando {
        camadas.push(canto(botao_parar_de_chamar(p), Alignment::Start));
    } else if p.mudo || p.surdo || p.calado {
        let selo = container(ui::efeitos::ico(icone_mudo(p), 16.0, Color::WHITE))
            .padding(5)
            .style(|_| container::Style {
                background: Some(Background::Color(tema::rgb(0xd83a42))),
                border: Border {
                    color: fundo(),
                    width: 3.0,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });
        camadas.push(canto(selo.into(), Alignment::End));
    }
    let id = format!("palco-{}", p.uid);
    // The mouse on top lifts the photo a little.
    let foto = fluido::cresce(
        stack(camadas).width(lado).height(lado),
        1.0 + 0.05 * anim::t(&id),
        (0.5, 0.5),
    );
    fluido::viaja_e_cresce(
        id_da_pessoa(p.uid),
        ui::efeitos::com_hover(
            &id,
            tooltip(
                clicavel(p, foto),
                container(
                    text(if p.calado {
                        format!("{} (silenciado para você)", p.nome)
                    } else {
                        p.nome.to_string()
                    })
                    .size(13)
                    .font(negrito()),
                )
                .padding([6, 10])
                .style(tema::dica),
                tooltip::Position::Top,
            )
            .gap(6),
        ),
    )
}

/// Nome no canto do bloco, legível sobre qualquer imagem.
fn etiqueta<'a>(icone: Option<svg::Handle>, nome: String) -> Element<'a, Msg> {
    let mut r = row![].spacing(6).align_y(Alignment::Center);
    if let Some(i) = icone {
        r = r.push(ui::efeitos::ico(i, 14.0, Color::WHITE));
    }
    container(
        r.push(
            crate::ui::uma_linha::uma_linha(nome)
                .size(13)
                .font(negrito())
                .color(Color::WHITE),
        ),
    )
    .padding([4, 8])
    .style(caixa(Color::from_rgba(0.0, 0.0, 0.0, 0.6), 6.0))
    .into()
}

fn anel_do_bloco(falando: bool) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        border: Border {
            color: if falando { VERDE } else { Color::TRANSPARENT },
            width: 2.0,
            radius: tema::RAIO.into(),
        },
        ..Default::default()
    }
}

/// The tile takes the average color of the photo; without one, the color of the
/// person.
fn cor_do_bloco(uid: &str, avatar: Option<&str>) -> Color {
    avatar
        .and_then(crate::avatar::cor_media)
        .unwrap_or_else(|| tema::mistura(tema::cor_de_avatar(uid), Color::BLACK, 0.45))
}

/// The people of the call under an activity that took the stage.
pub fn fila<'a>(pessoas: &[PessoaNoPalco<'a>], pulso: bool, altura: f32) -> Element<'a, Msg> {
    let tam = Size::new((altura * 16.0 / 9.0).floor(), altura);
    container(row(pessoas.iter().map(|p| bloco_de_pessoa(p, tam, pulso))).spacing(ESPACO))
        .center_x(Length::Fill)
        .into()
}

/// Colors of the pattern behind the activity tile, row by row.
const MOSAICO: [&str; 4] = ["---y--y", "-g-y--y", "gy-yyyg", "ggggggg"];

fn bloco_de_atividade<'a>(a: &Atividade<'a>, tam: Size) -> Element<'a, Msg> {
    let quadro = |c: char| {
        let cor = match c {
            'g' => tema::rgb(0x294427),
            'y' => tema::rgb(0x5a4610),
            _ => tema::rgb(0x444444),
        };
        container(space().width(Length::Fill).height(Length::Fill))
            .style(caixa(cor, 0.0))
            .into()
    };
    let vao = (tam.width / 60.0).max(2.0);
    let mosaico = column(MOSAICO.iter().map(|l| {
        row(l.chars().map(quadro))
            .spacing(vao)
            .height(Length::Fill)
            .into()
    }))
    .spacing(vao);
    let grande = tam.height > 150.0;
    let botao = button(
        text(if a.eu_estou {
            "Voltar ao jogo"
        } else {
            "Juntar-se à atividade"
        })
        .size(14)
        .font(negrito()),
    )
    .padding(if grande { [9, 16] } else { [5, 10] })
    .style(|_, st| button::Style {
        background: Some(Background::Color(match st {
            button::Status::Active => Color::WHITE,
            button::Status::Pressed => tema::rgb(0xc9cbd0),
            _ => tema::rgb(0xe0e1e5),
        })),
        text_color: tema::rgb(0x111214),
        border: Border {
            radius: tema::RAIO.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .on_press(Msg::Wordle(ui::wordle::WordleMsg::Entra));
    let mut meio = column![].spacing(6).align_x(Alignment::Center);
    if grande {
        let lado = (tam.height * 0.16).clamp(32.0, 56.0);
        meio = meio
            .push(ui::avatar::avatar(
                a.avatar,
                a.uid,
                a.nome,
                lado,
                None,
                Color::TRANSPARENT,
            ))
            .push(
                text(if a.eu_estou {
                    "Você está jogando".to_string()
                } else {
                    format!("{} está jogando", a.nome)
                })
                .size(14)
                .color(tema::rgb(0xc4c6ca)),
            );
    }
    meio = meio
        .push(
            text("Wordle")
                .size(if grande { 24 } else { 15 })
                .font(negrito())
                .color(Color::WHITE),
        )
        .push(botao);
    fluido::viaja_e_cresce(
        "bloco-atividade".into(),
        container(stack![
            container(mosaico).style(caixa(tema::rgb(0x5c5c5c), 0.0)),
            container(meio).center(Length::Fill),
        ])
        .width(tam.width)
        .height(tam.height)
        .clip(true),
    )
}

/// The same person everywhere on the stage (loose photo, tile, row under a
/// game), so changing the layout moves them there.
fn id_da_pessoa(uid: &str) -> String {
    format!("no-palco-{uid}")
}

/// Pessoa sem câmera na grade: retângulo na cor dela com a foto no meio.
fn bloco_de_pessoa<'a>(p: &PessoaNoPalco<'a>, tam: Size, pulso: bool) -> Element<'a, Msg> {
    let id = format!("bloco-{}", p.uid);
    let cor = tema::mistura(
        cor_do_bloco(p.uid, p.avatar),
        Color::WHITE,
        0.07 * anim::t(&id),
    );
    // Row under a game: bigger picture, the name in a hint instead of over it.
    let baixo = tam.height < 110.0;
    let lado = (tam.height * if baixo { 0.7 } else { 0.46 }).clamp(28.0, AVATAR);
    let foto = container(retrato(p, lado, pulso, cor))
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(caixa(cor, tema::RAIO));
    // The name comes up from the edge with the mouse, like the controls.
    let nome = (!baixo).then(|| {
        fluido::desloca(
            etiqueta(None, p.nome.to_string()),
            iced::Vector::new(0.0, 40.0 * (1.0 - anim::t(&id))),
        )
    });
    let mut rodape = iced::widget::Row::new()
        .extend(nome)
        .push(space().width(Length::Fill))
        .align_y(Alignment::End);
    if p.chamando {
        rodape = rodape.push(botao_parar_de_chamar(p));
    } else if p.mudo || p.surdo || p.calado {
        rodape = rodape.push(
            container(ui::efeitos::ico(icone_mudo(p), 14.0, Color::WHITE))
                .padding(5)
                .style(caixa(Color::from_rgba(0.0, 0.0, 0.0, 0.6), 12.0)),
        );
    }
    let bloco = stack![
        foto,
        container(rodape)
            .padding(8)
            .height(Length::Fill)
            .align_y(Alignment::End),
        container(space().width(Length::Fill).height(Length::Fill)).style(anel_do_bloco(p.falando)),
    ]
    .width(tam.width)
    .height(tam.height);
    let bloco = ui::efeitos::com_hover(&id, clicavel(p, container(bloco).clip(true).into()));
    let bloco = if baixo {
        ui::efeitos::com_dica(bloco, p.nome, iced::widget::tooltip::Position::Top)
    } else {
        bloco
    };
    fluido::viaja_e_cresce(id_da_pessoa(p.uid), bloco)
}

/// Botão redondo sobre a imagem (tela cheia), que só aparece com o mouse.
fn botao_sobre_video<'a>(icone: svg::Handle, dica: &'static str, msg: Msg) -> Element<'a, Msg> {
    let b = button(ui::efeitos::ico(icone, 18.0, Color::WHITE))
        .padding(8)
        .style(|_, st| button::Style {
            background: Some(Background::Color(Color::from_rgba(
                0.0,
                0.0,
                0.0,
                match st {
                    button::Status::Hovered => 0.85,
                    button::Status::Pressed => 1.0,
                    _ => 0.55,
                },
            ))),
            border: Border {
                radius: tema::RAIO.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(msg);
    ui::efeitos::com_dica(b, dica, tooltip::Position::Top)
}

/// Mute and volume of the video in focus, white like the buttons beside it.
fn volume_sobre_video<'a>(v: &Video, vol: f32) -> Element<'a, Msg> {
    let (dono, de_tela) = (v.dono.clone(), v.de_tela);
    let mudo = vol <= 0.0;
    // 100% in the middle, like Discord; louder than 200% is in the menu.
    let barra = iced::widget::slider(0.0..=2.0, vol.min(2.0), move |novo| {
        if de_tela {
            Msg::AjustaVolumeTela(dono.clone(), novo)
        } else {
            Msg::AjustaVolume(dono.clone(), novo)
        }
    })
    .step(0.05_f32)
    .style(|t, st| {
        let mut s = tema::estilo_slider(t, st);
        s.rail.backgrounds = (
            Background::Color(Color::WHITE),
            Background::Color(Color::from_rgb8(0x4e, 0x50, 0x58)),
        );
        s
    })
    .width(96);
    row![
        botao_sobre_video(
            if mudo {
                icones::volume_mudo()
            } else {
                icones::volume()
            },
            if mudo { "Ativar o som" } else { "Silenciar" },
            if de_tela {
                Msg::AlternaMuteTela(v.dono.clone())
            } else {
                Msg::AlternaMute(v.dono.clone())
            },
        ),
        ui::efeitos::com_dica(
            barra,
            format!("Volume: {:.0}%", vol * 100.0),
            iced::widget::tooltip::Position::Top,
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

impl<'a> Palco<'a> {
    fn nome_do_video(&self, v: &Video) -> (String, bool) {
        let p = self.est.pessoas.iter().find(|p| p.id == v.dono);
        let nome = if v.dono == self.est.meu_id {
            if v.de_tela { "Sua tela" } else { "Você" }.to_string()
        } else {
            p.map_or("Amigo", |p| p.nome.as_str()).to_string()
        };
        (nome, p.is_some_and(|p| p.falando) && !v.de_tela)
    }

    /// Um vídeo (tela ou câmera) no tamanho pedido.
    fn bloco_de_video(&self, v: &'a Video, tam: Size, grande: bool) -> Element<'a, Msg> {
        // Its own id in its own window: the two animate apart.
        let janela = if self.est.na_janela.is_some() {
            "solto"
        } else {
            "video"
        };
        let id = format!("{janela}-{}-{}", v.dono, v.de_tela);
        let (nome, falando) = self.nome_do_video(v);
        let minha_tela = v.de_tela && v.dono == self.est.meu_id;
        let assistindo = self.est.assiste(v);
        let em_outra = assistindo && self.est.em_outra_janela(v);
        let miolo: Element<'a, Msg> = if em_outra {
            let mut c = column![].spacing(10).align_x(Alignment::Center);
            if tam.height > 130.0 {
                c = c.push(
                    text("Aberta em outra janela")
                        .size(14)
                        .color(Color { a: 0.7, ..BRANCO }),
                );
            }
            c = c.push(
                button(
                    text("Trazer de volta")
                        .size(if tam.width < 260.0 { 12 } else { 14 })
                        .font(negrito()),
                )
                .padding([8, 16])
                .style(tema::botao_primario)
                .on_press(Msg::SoltaVideo(None)),
            );
            container(c)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into()
        } else if assistindo {
            video::quadro_de_video(v, Length::Fill, Length::Fill)
        } else {
            let aviso: Element<'a, Msg> = if minha_tela {
                text("Prévia desligada").size(14).color(BRANCO).into()
            } else {
                button(
                    text("Assistir transmissão")
                        .size(if tam.width < 260.0 { 12 } else { 14 })
                        .font(negrito()),
                )
                .padding([8, 16])
                .style(tema::botao_primario)
                .on_press(Msg::AssisteTransmissao(v.dono.clone(), v.de_tela))
                .into()
            };
            let aviso = container(aviso)
                .center_x(Length::Fill)
                .center_y(Length::Fill);
            if minha_tela {
                aviso.into()
            } else {
                // The screen itself, darkened (one frame a second reaches here).
                let forca = 0.82 - 0.12 * anim::t(&id);
                iced::widget::stack![
                    video::quadro_de_video(v, Length::Fill, Length::Fill),
                    aviso.style(caixa(Color::from_rgba(0.0, 0.0, 0.0, forca), 0.0)),
                ]
                .into()
            }
        };
        let mut camadas = vec![
            container(miolo)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(caixa(
                    if assistindo && !em_outra {
                        Color::BLACK
                    } else {
                        degrau(0.10 + 0.04 * anim::t(&id))
                    },
                    tema::RAIO,
                ))
                .into(),
        ];
        if !grande {
            camadas.push(
                container(etiqueta(v.de_tela.then(icones::tela), nome))
                    .padding(8)
                    .height(Length::Fill)
                    .align_y(Alignment::End)
                    .into(),
            );
            if v.de_tela {
                camadas.push(
                    container(
                        container(text("AO VIVO").size(11).font(negrito()).color(Color::WHITE))
                            .padding([2, 7])
                            .style(caixa(tema::rgb(0xe03a40), 6.0)),
                    )
                    .padding(8)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .into(),
                );
            }
            if assistindo && !em_outra && !minha_tela && anim::dentro(&id) {
                camadas.push(
                    container(botao_sobre_video(
                        icones::maximizar(),
                        "Tela cheia",
                        Msg::AlternaTelaCheiaVideo(Some((v.dono.clone(), v.de_tela))),
                    ))
                    .padding(8)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::End)
                    .align_y(Alignment::End)
                    .into(),
                );
            }
        }
        camadas.push(
            container(space().width(Length::Fill).height(Length::Fill))
                .style(anel_do_bloco(falando))
                .into(),
        );
        let area = mouse_area(stack(camadas).width(tam.width).height(tam.height))
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(if self.est.tela_cheia {
                Msg::Nenhum
            } else {
                Msg::AlternaFixacaoVideo(v.dono.clone(), v.de_tela)
            })
            .on_right_press(if self.est.na_janela.is_some() {
                // The menus belong to the main window.
                Msg::Nenhum
            } else {
                Msg::AbreMenuTransmissao(v.dono.clone(), v.de_tela)
            });
        fluido::viaja_e_cresce(id.clone(), ui::efeitos::com_hover(&id, area))
    }

    /// Todos os blocos menos o vídeo em foco.
    fn blocos(&self, tam: Size) -> Vec<Element<'a, Msg>> {
        let em_foco =
            |v: &Video| (self.foco).is_some_and(|f| f.dono == v.dono && f.de_tela == v.de_tela);
        self.atividade
            .iter()
            .map(|a| bloco_de_atividade(a, tam))
            .chain(
                self.videos
                    .iter()
                    .filter(|v| !em_foco(v))
                    .map(|v| self.bloco_de_video(v, tam, false)),
            )
            .chain(
                self.pessoas
                    .iter()
                    .filter(|p| !p.com_camera)
                    .map(|p| bloco_de_pessoa(p, tam, self.pulso)),
            )
            .collect()
    }

    fn quantos_blocos(&self) -> usize {
        self.videos.len()
            + self.pessoas.iter().filter(|p| !p.com_camera).count()
            + usize::from(self.atividade.is_some())
            - usize::from(self.foco.is_some())
    }

    fn vista_em_grade(&self, area: Size) -> Element<'a, Msg> {
        let (colunas, largura) = grade(self.quantos_blocos(), area);
        let mut linhas = column![].spacing(ESPACO).align_x(Alignment::Center);
        let mut blocos = self
            .blocos(Size::new(largura, (largura * 9.0 / 16.0).floor()))
            .into_iter()
            .peekable();
        while blocos.peek().is_some() {
            linhas = linhas.push(row(blocos.by_ref().take(colunas)).spacing(ESPACO));
        }
        container(linhas).center(Length::Fill).into()
    }

    fn vista_em_foco(&self, v: &'a Video, area: Size) -> Element<'a, Msg> {
        // The row only shows when it leaves the video most of the height.
        let com_fila = !self.est.tela_cheia && self.quantos_blocos() > 0 && area.height > 330.0;
        let sobra = area.height - if com_fila { ALTURA_FILA + ESPACO } else { 0.0 };
        let mut camadas = vec![self.bloco_de_video(v, Size::new(area.width, sobra), true)];
        camadas.extend(self.controles());
        let grande: Element<'a, Msg> = stack(camadas).height(sobra).into();
        if !com_fila {
            return grande;
        }
        let blocos = self.blocos(Size::new((ALTURA_FILA * 16.0 / 9.0).floor(), ALTURA_FILA));
        let fila = iced::widget::scrollable(row(blocos).spacing(ESPACO))
            .direction(iced::widget::scrollable::Direction::Horizontal(
                iced::widget::scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Shrink);
        column![grande, container(fila).center_x(Length::Fill)]
            .spacing(ESPACO)
            .into()
    }

    fn id(&self) -> &'static str {
        if self.est.na_janela.is_some() {
            ID_SOLTO
        } else {
            ID_PALCO
        }
    }

    /// Nome em cima e barra embaixo, por cima do vídeo: entram com o mouse.
    fn controles(&self) -> Vec<Element<'a, Msg>> {
        let t = if self.barra.algum_menu() {
            1.0
        } else {
            anim::t(self.id())
        };
        if t < 0.01 {
            return Vec::new();
        }
        let faixa = |de_cima: bool, conteudo: Element<'a, Msg>| -> Element<'a, Msg> {
            let escuro = Color::from_rgba(0.0, 0.0, 0.0, 0.75 * t);
            let (inicio, fim) = if de_cima {
                (escuro, Color::TRANSPARENT)
            } else {
                (Color::TRANSPARENT, escuro)
            };
            let y = if de_cima { -1.0 } else { 1.0 } * (1.0 - t) * 28.0;
            container(
                container(fluido::desloca(conteudo, iced::Vector::new(0.0, y)))
                    .padding(12)
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Gradient(
                            iced::gradient::Linear::new(iced::Degrees(180.0))
                                .add_stop(0.0, inicio)
                                .add_stop(1.0, fim)
                                .into(),
                        )),
                        ..Default::default()
                    }),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(if de_cima {
                Alignment::Start
            } else {
                Alignment::End
            })
            .into()
        };
        let mut v = Vec::new();
        let mut direita = row![].spacing(8).align_y(Alignment::Center);
        if let Some(f) = self.foco {
            let (nome, _) = self.nome_do_video(f);
            let titulo = if f.dono == self.est.meu_id || !f.de_tela {
                nome
            } else {
                format!("Tela de {nome}")
            };
            let mut topo = row![
                ui::efeitos::ico(
                    if f.de_tela {
                        icones::tela()
                    } else {
                        icones::camera()
                    },
                    18.0,
                    BRANCO,
                ),
                text(titulo).size(15).font(negrito()).color(BRANCO),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if self.est.assiste(f) && f.dono != self.est.meu_id {
                topo = topo.push(text(format!("{}p", f.altura)).size(13).color(Color {
                    a: 0.6,
                    ..Color::WHITE
                }));
            }
            if f.de_tela && f.dono == self.est.meu_id && self.est.espectadores > 0 {
                topo = topo
                    .push(space().width(4))
                    .push(ui::efeitos::ico(icones::olho(), 16.0, BRANCO))
                    .push(
                        text(self.est.espectadores.to_string())
                            .size(13)
                            .color(BRANCO),
                    );
            }
            v.push(faixa(true, topo.into()));
            if !(f.de_tela && f.dono == self.est.meu_id) && self.est.assiste(f) {
                if let Some(p) = self.est.pessoas.iter().find(|p| p.id == f.dono) {
                    let vol = if f.de_tela { p.volume_tela } else { p.volume };
                    direita = direita.push(volume_sobre_video(f, vol));
                }
                direita = if self.est.em_outra_janela(f) {
                    direita
                } else if let Some(inteira) = self.est.na_janela {
                    direita
                        .push(botao_sobre_video(
                            icones::entrar(),
                            "Trazer de volta",
                            Msg::SoltaVideo(None),
                        ))
                        .push(botao_sobre_video(
                            if inteira {
                                icones::minimizar()
                            } else {
                                icones::maximizar()
                            },
                            if inteira {
                                "Sair da tela cheia"
                            } else {
                                "Tela cheia"
                            },
                            Msg::VideoSoltoInteiro,
                        ))
                } else if self.est.tela_cheia {
                    direita.push(botao_sobre_video(
                        icones::minimizar(),
                        "Sair da tela cheia",
                        Msg::AlternaTelaCheiaVideo(None),
                    ))
                } else {
                    direita
                        .push(botao_sobre_video(
                            icones::link_externo(),
                            "Abrir em outra janela",
                            Msg::SoltaVideo(Some((f.dono.clone(), f.de_tela))),
                        ))
                        .push(botao_sobre_video(
                            icones::expandir(),
                            "Cobrir o monitor",
                            Msg::TelaCheiaExclusiva(f.dono.clone(), f.de_tela),
                        ))
                        .push(botao_sobre_video(
                            icones::maximizar(),
                            "Tela cheia",
                            Msg::AlternaTelaCheiaVideo(Some((f.dono.clone(), f.de_tela))),
                        ))
                };
            }
        }
        let embaixo = stack![
            container(barra(&self.barra, self.est.na_janela.is_some())).center_x(Length::Fill),
            container(direita)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::Center),
        ];
        v.push(faixa(false, embaixo.into()));
        v
    }

    pub fn desenha(self) -> Element<'a, Msg> {
        let com_video = (!self.videos.is_empty() || self.atividade.is_some()) && self.na_chamada;
        let altura = if com_video || self.altura_fixa {
            Length::Fill
        } else {
            Length::Shrink
        };
        let conteudo: Element<'a, Msg> = if com_video {
            let sem_folga = self.est.tela_cheia;
            let id = self.id();
            let cena = iced::widget::responsive(move |area| match self.foco {
                Some(v) => self.vista_em_foco(v, area),
                None => {
                    let mut camadas = vec![self.vista_em_grade(area)];
                    camadas.extend(self.controles());
                    stack(camadas).into()
                }
            });
            // Leaves the stage: fades out. Idle: `TickChamada` does the same.
            mouse_area(container(cena).padding(if sem_folga { 0.0 } else { ESPACO }))
                .on_enter(Msg::Hover(id.into(), true))
                .on_move(move |_| Msg::Hover(id.into(), true))
                .on_exit(Msg::Hover(id.into(), false))
                .into()
        } else {
            let avatares = row(self.pessoas.iter().map(|p| avatar_solto(p, self.pulso)))
                .spacing(16)
                .wrap()
                .align_x(Alignment::Center);
            let embaixo = if self.na_chamada {
                barra(&self.barra, false)
            } else {
                botao_entrar()
            };
            column![
                container(avatares)
                    .center_x(Length::Fill)
                    .center_y(if self.altura_fixa {
                        Length::Fill
                    } else {
                        Length::Fixed(168.0)
                    }),
                container(embaixo).center_x(Length::Fill),
            ]
            .padding(Padding {
                top: 8.0,
                bottom: 14.0,
                left: 16.0,
                right: 16.0,
            })
            .into()
        };
        container(conteudo)
            .width(Length::Fill)
            .height(altura)
            .clip(true)
            .style(|_| container::Style {
                background: Some(Background::Color(fundo())),
                ..Default::default()
            })
            .into()
    }
}

fn botao_entrar<'a>() -> Element<'a, Msg> {
    button(
        row![
            ui::efeitos::ico(icones::chamada(), 20.0, Color::WHITE),
            text("Entrar na chamada").size(15).font(negrito()),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([11, 22])
    .style(|_, st| {
        let base = tema::rgb(0x23a55a);
        button::Style {
            background: Some(Background::Color(match st {
                button::Status::Hovered => tema::mistura(base, Color::WHITE, 0.12),
                button::Status::Pressed => tema::mistura(base, Color::BLACK, 0.2),
                _ => base,
            })),
            text_color: Color::WHITE,
            border: Border {
                radius: tema::RAIO_GRANDE.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .on_press(Msg::LigarConversa)
    .into()
}

#[derive(Clone, Copy, PartialEq)]
enum Tom {
    Normal,
    /// O popup do botão está aberto.
    Aberto,
    /// Microfone fechado.
    Vermelho,
    /// Câmera ou tela no ar.
    Verde,
}

struct BotaoDaBarra {
    id: &'static str,
    icone: svg::Handle,
    dica: &'static str,
    tom: Tom,
    msg: Option<Msg>,
    efeito: Efeito,
    seta: bool,
}

impl BotaoDaBarra {
    fn novo(id: &'static str, icone: svg::Handle, dica: &'static str, msg: Msg) -> Self {
        Self {
            id,
            icone,
            dica,
            tom: Tom::Normal,
            msg: Some(msg),
            efeito: Efeito::Nenhum,
            seta: false,
        }
    }

    fn tom(mut self, tom: Tom) -> Self {
        self.tom = tom;
        self
    }

    fn balanca(mut self) -> Self {
        self.efeito = Efeito::Balanco;
        self
    }

    fn desenha<'a>(self) -> Element<'a, Msg> {
        let (cor, base) = match self.tom {
            Tom::Vermelho => (VERMELHO, 0.20),
            Tom::Verde => (VERDE, 0.20),
            Tom::Aberto => (Color::WHITE, 0.14),
            Tom::Normal => (Color::WHITE, 0.0),
        };
        let tinta = match self.tom {
            Tom::Vermelho | Tom::Verde => cor,
            _ => BRANCO,
        };
        let giro = if self.efeito == Efeito::Balanco {
            anim::balanco(self.id)
        } else {
            0.0
        };
        let (largura, lado) = if self.seta {
            (24.0, 16.0)
        } else {
            (48.0, 22.0)
        };
        let b = button(
            container(
                svg(self.icone)
                    .width(lado)
                    .height(lado)
                    .rotation(iced::Radians(giro))
                    .style(tema::icone_cor(tinta)),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        )
        .width(largura)
        .height(40)
        .padding(0)
        .style(move |_, st| {
            let a = match st {
                button::Status::Hovered => base + 0.12,
                button::Status::Pressed => base + 0.22,
                _ => base,
            };
            button::Style {
                background: (a > 0.0).then_some(Background::Color(tema::veu_sobre(
                    degrau(0.11),
                    cor,
                    a,
                ))),
                border: Border {
                    radius: tema::RAIO.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press_maybe(self.msg);
        let b = ui::efeitos::com_hover(self.id, b);
        // Com o popup aberto, a dica sairia em cima dele.
        if self.tom == Tom::Aberto {
            return b;
        }
        ui::efeitos::com_dica(b, self.dica, tooltip::Position::Top)
    }
}

fn seta<'a>(id: &'static str, dica: &'static str, tom: Tom, msg: Msg) -> Element<'a, Msg> {
    BotaoDaBarra {
        seta: true,
        ..BotaoDaBarra::novo(id, icones::seta_baixo(), dica, msg).tom(tom)
    }
    .desenha()
}

/// `solta`: in the window of a video, which has no popups to open.
fn barra<'a>(b: &BarraDoPalco, solta: bool) -> Element<'a, Msg> {
    let aberto = |sim: bool| if sim { Tom::Aberto } else { Tom::Normal };
    let grupo = |itens: Vec<Element<'a, Msg>>| {
        container(row(itens).spacing(2))
            .padding(4)
            .style(caixa(degrau(0.11), tema::RAIO_GRANDE))
    };
    let microfone = BotaoDaBarra {
        msg: (!b.mudo_forcado).then_some(Msg::AlternaMudo),
        ..BotaoDaBarra::novo(
            "palco-mic",
            if b.mudo {
                icones::mic_off()
            } else {
                icones::mic()
            },
            match (b.mudo_forcado, b.mudo) {
                (true, _) => "O dono do grupo silenciou você",
                (_, true) => "Ativar microfone",
                _ => "Silenciar",
            },
            Msg::AlternaMudo,
        )
        .tom(if b.mudo { Tom::Vermelho } else { Tom::Normal })
        .balanca()
    }
    .desenha();
    let desligar = botao_desligar();
    if solta {
        return row![grupo(vec![microfone]), desligar]
            .spacing(8)
            .align_y(Alignment::Center)
            .into();
    }
    let voz = grupo(vec![
        microfone,
        seta(
            "palco-voz",
            "Dispositivos de voz",
            aberto(b.menu_dispositivos_aberto),
            Msg::AlternaPopupVoz,
        ),
        BotaoDaBarra::novo(
            "palco-camera",
            if b.camera {
                icones::camera()
            } else {
                icones::camera_off()
            },
            if b.camera {
                "Desligar câmera"
            } else {
                "Ligar câmera"
            },
            if b.camera {
                Msg::ParaCamera
            } else {
                Msg::PedeCamera
            },
        )
        .tom(if b.camera { Tom::Verde } else { Tom::Normal })
        .desenha(),
    ]);
    let mut itens = vec![
        BotaoDaBarra::novo(
            "palco-tela",
            icones::tela(),
            if b.apresentando {
                "Parar de transmitir"
            } else {
                "Compartilhar a tela"
            },
            if b.apresentando {
                Msg::ParaTela
            } else {
                Msg::PedeTela
            },
        )
        .tom(if b.apresentando {
            Tom::Verde
        } else {
            Tom::Normal
        })
        .desenha(),
    ];
    if b.apresentando {
        itens.push(seta(
            "palco-tela-seta",
            "Opções da transmissão",
            aberto(b.menu_tela_aberto),
            Msg::AlternaMenuTela,
        ));
    }
    itens.extend([
        BotaoDaBarra::novo(
            "palco-atividades",
            icones::atividades(),
            "Atividades",
            Msg::AlternaMenuAtividades,
        )
        .tom(aberto(b.menu_atividades_aberto))
        .balanca()
        .desenha(),
        BotaoDaBarra::novo(
            "palco-sons",
            icones::musica(),
            "Sons",
            Msg::AlternaPainelSoundboard,
        )
        .tom(aberto(b.sons_abertos))
        .balanca()
        .desenha(),
        BotaoDaBarra::novo(
            "palco-mais",
            icones::reticencias(),
            "Mais opções",
            Msg::AlternaMenuMaisPalco,
        )
        .tom(aberto(b.menu_mais_aberto))
        .desenha(),
    ]);
    row![voz, grupo(itens), desligar]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

fn botao_desligar<'a>() -> Element<'a, Msg> {
    let desligar = button(
        container(ui::efeitos::ico(icones::desligar(), 24.0, Color::WHITE))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(64)
    .height(48)
    .padding(0)
    .style(|_, st| {
        let base = tema::rgb(0xda373c);
        button::Style {
            background: Some(Background::Color(match st {
                button::Status::Hovered => tema::mistura(base, Color::WHITE, 0.14),
                button::Status::Pressed => tema::mistura(base, Color::BLACK, 0.2),
                _ => base,
            })),
            border: Border {
                radius: tema::RAIO_GRANDE.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .on_press(Msg::SaiDaChamada);
    ui::efeitos::com_dica(desligar, "Desconectar", tooltip::Position::Top)
}

/// Cartão flutuante de menu (lista vertical de ações), como o do Discord.
fn cartao_de_menu<'a>(itens: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(ui::menu::coluna(itens).spacing(2))
        .padding(6)
        .width(LARGURA_DO_MENU)
        .style(tema::flutuante)
        .into()
}

pub const LARGURA_DO_MENU: f32 = 250.0;

/// Menu "Atividades" (popup acima do botão, ver `SalaAberta::camada_painel`).
pub fn menu_atividades<'a>(eh_grupo: bool) -> Element<'a, Msg> {
    let mut itens = vec![
        ui::menu::item(icones::lapis(), "Quadro branco", Msg::AlternarQuadro, false),
        ui::menu::item(icones::roda(), "Roleta", Msg::AlternarRoletas, false),
        ui::menu::item(
            icones::grafico(),
            "Enquete",
            Msg::AlternarCriadorEnquete,
            false,
        ),
        ui::menu::item(
            icones::cavalo(),
            "Xadrez",
            Msg::Xadrez(ui::xadrez::XadrezMsg::Nova),
            false,
        ),
    ];
    if eh_grupo {
        itens.push(ui::menu::item(
            icones::grade_3x3(),
            "Wordle",
            Msg::Wordle(crate::ui::wordle::WordleMsg::Inicia),
            false,
        ));
    }
    cartao_de_menu(itens)
}

pub fn menu_mais_palco<'a>() -> Element<'a, Msg> {
    cartao_de_menu(vec![
        ui::menu::item(
            icones::smile(),
            "Reações na tela",
            Msg::AlternaMenuReacoesFlutuantes,
            false,
        ),
        ui::menu::item(icones::fone(), "Sussurrar", Msg::AlternaMenuSussurro, false),
        ui::menu::item(
            icones::sinal(),
            "Diagnóstico de rede",
            Msg::TogglePainelDiagnostico,
            false,
        ),
        ui::menu::item(
            icones::configuracoes(),
            "Configurações de voz",
            Msg::AbreConfiguracoes(Some(ui::configuracoes::AbaConfig::VozVideo)),
            false,
        ),
    ])
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn the_grid_uses_the_columns_that_give_the_biggest_tile() {
        // Wide and short: everyone on one line.
        assert_eq!(grade(3, Size::new(1200.0, 200.0)).0, 3);
        // Tall and narrow: one per line.
        assert_eq!(grade(3, Size::new(400.0, 900.0)).0, 1);
        // Square-ish with 4: two by two.
        assert_eq!(grade(4, Size::new(1000.0, 600.0)).0, 2);
        // Never wider than the area, even alone or without room at all.
        let (_, l) = grade(1, Size::new(800.0, 300.0));
        assert!(l <= 800.0 && l * 9.0 / 16.0 <= 300.0);
        assert_eq!(grade(5, Size::new(0.0, 0.0)), (1, 0.0));
    }
}
