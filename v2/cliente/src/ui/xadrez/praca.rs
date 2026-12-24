//! Everything around a game: the first screen, the games of the conversation,
//! what is chosen before a game and the look of the board.

use std::sync::LazyLock;

use iced::widget::canvas::{self, Action, Canvas, Frame, Geometry, Path};
use iced::widget::{image, svg};
use iced::{Rectangle, Renderer, Theme, mouse};

use super::super::{efeitos, fluido, tela};
use super::estilo::{self, Casas, Estilo, Pecas, TABULEIROS};
use super::telas::{botao_da_barra, botao_do_jogo, botoes_de_janela, caixa, cartao_da_partida};
use super::*;
use iced::widget::column;

static CENARIO: LazyLock<image::Handle> = LazyLock::new(|| {
    image::Handle::from_bytes(include_bytes!("../../../assets/xadrez/praca.jpg").as_slice())
});
static LOGO: LazyLock<image::Handle> = LazyLock::new(|| {
    image::Handle::from_bytes(include_bytes!("../../../assets/xadrez/logo.png").as_slice())
});
const AMIGOS: &[u8] = include_bytes!("../../../assets/xadrez/amigos.svg");
const COMPUTADOR: &[u8] = include_bytes!("../../../assets/xadrez/computador.svg");
const PARTIDAS_SVG: &[u8] = include_bytes!("../../../assets/xadrez/partidas.svg");

const CLARO: Color = tema::rgb(0xb4b6bd);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lugar {
    Inicio,
    Partidas,
    Criar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filtro {
    Todas,
    Minhas,
    Abertas,
    Encerradas,
}

/// The screens before a game.
#[derive(Debug, Clone)]
pub struct Praca {
    pub lugar: Lugar,
    pub modo: Modo,
    pub filtro: Filtro,
    pub busca: String,
    pub nova: NovaPartida,
    pub carregando: bool,
}

impl Praca {
    pub fn em(lugar: Lugar, modo: Modo) -> Self {
        Self {
            lugar,
            modo,
            filtro: Filtro::Todas,
            busca: String::new(),
            nova: NovaPartida::default(),
            carregando: false,
        }
    }
}

/// What the screens need to know about the conversation.
pub struct Contexto<'a> {
    pub conversa: &'a str,
    pub membros: &'a [Membro],
    pub meu_uid: Option<&'a str>,
    pub plateia: Vec<&'a Membro>,
}

// --- The place ---------------------------------------------------------------------

/// Fireflies over the grass. They redraw themselves, without the rest of the
/// screen being built again.
struct Vagalumes;

impl canvas::Program<Msg> for Vagalumes {
    type State = ();

    fn update(
        &self,
        (): &mut (),
        evento: &canvas::Event,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Option<Action<Msg>> {
        match evento {
            canvas::Event::Window(iced::window::Event::RedrawRequested(agora))
                if !crate::desempenho::reduz_animacoes() =>
            {
                Some(Action::request_redraw_at(
                    *agora + Duration::from_millis(40),
                ))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        limites: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        static COMECO: LazyLock<Instant> = LazyLock::new(Instant::now);
        let t = COMECO.elapsed().as_secs_f32();
        let mut q = Frame::new(renderer, limites.size());
        for i in 0..26_u16 {
            // A fixed place for each one, and a slow walk around it.
            let k = f32::from(i);
            let (fx, fy) = ((k * 0.618_034).fract(), (k * 0.754_878 + 0.13).fract());
            let x = fx * limites.width + (t * (0.16 + 0.05 * (k % 3.0)) + k).sin() * 34.0;
            let y = fy * limites.height + (t * 0.21 + k * 1.7).cos() * 22.0;
            let brilho = (t * (0.7 + 0.13 * (k % 5.0)) + k * 2.4)
                .sin()
                .max(0.0)
                .powi(2);
            if brilho < 0.04 {
                continue;
            }
            for (raio, forca) in [(7.0, 0.05), (4.0, 0.12), (1.5, 0.85)] {
                q.fill(
                    &Path::circle(iced::Point::new(x, y), raio),
                    Color::from_rgba(1.0, 0.86, 0.46, forca * brilho),
                );
            }
        }
        vec![q.into_geometry()]
    }
}

/// The square at night behind `conteudo`, darkened by `veu`.
pub fn cenario<'a>(conteudo: impl Into<Element<'a, Msg>>, veu: f32) -> Element<'a, Msg> {
    let cheio = Length::Fill;
    let conteudo = conteudo.into();
    let miolo: Element<'a, Msg> = if estilo::atual().cenario {
        stack![
            image(CENARIO.clone())
                .width(cheio)
                .height(cheio)
                .content_fit(iced::ContentFit::Cover),
            Canvas::new(Vagalumes).width(cheio).height(cheio),
            container(space())
                .width(cheio)
                .height(cheio)
                .style(caixa(Color { a: veu, ..FUNDO }, 0.0)),
            conteudo,
        ]
        .into()
    } else {
        conteudo
    };
    container(miolo)
        .width(cheio)
        .height(cheio)
        .clip(true)
        .style(caixa(FUNDO, 0.0))
        .into()
}

/// Who has the chess open now.
fn plateia<'a>(pessoas: &[&'a Membro]) -> Element<'a, Msg> {
    let rostos = pessoas.iter().take(8).map(|m| {
        efeitos::com_dica(
            super::super::avatar::avatar(m.avatar.as_deref(), &m.uid, &m.name, 32.0, None, PAINEL),
            &m.name,
            iced::widget::tooltip::Position::Top,
        )
    });
    container(
        row![
            container(
                row![
                    ico(icones::olho(), 18.0, Color::WHITE),
                    text(pessoas.len().to_string())
                        .size(14)
                        .font(negrito())
                        .color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .center_y(44)
            .padding([0, 12])
            .style(caixa(PAINEL_FORTE, tema::RAIO)),
            iced::widget::row(rostos).spacing(6),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding(Padding::ZERO.right(10)),
    )
    .style(caixa(PAINEL, tema::RAIO))
    .into()
}

// --- Screens -----------------------------------------------------------------------

pub fn tela<'a>(s: &'a Praca, c: Contexto<'a>) -> Element<'a, Msg> {
    let mut topo = row![].spacing(6).align_y(Alignment::Center);
    if s.lugar != Lugar::Inicio {
        topo = topo
            .push(botao_da_barra(
                icones::voltar(),
                "Voltar",
                XadrezMsg::Vai(Lugar::Inicio),
            ))
            .push(
                text(if s.lugar == Lugar::Criar {
                    "Nova partida"
                } else {
                    "Partidas"
                })
                .size(24)
                .font(negrito())
                .color(Color::WHITE),
            );
    }
    topo = topo
        .push(space().width(Length::Fill))
        .push(botao_da_barra(
            icones::configuracoes(),
            "Tabuleiro e peças",
            XadrezMsg::Ajustes(true),
        ))
        .push(botoes_de_janela(s.modo, false));
    let (miolo, veu) = match s.lugar {
        Lugar::Inicio => (inicio(c), 0.0),
        Lugar::Partidas => (partidas(s, &c), 0.72),
        Lugar::Criar => (criar(s.nova, &c), 0.72),
    };
    cenario(
        column![
            container(topo).center_y(52).padding([0, 16]),
            efeitos::troca("xadrez", miolo),
        ],
        veu,
    )
}

/// Big button of the first screen.
struct Cartao {
    desenho: &'static [u8],
    titulo: String,
    frase: String,
    selo: usize,
    msg: XadrezMsg,
}

impl Cartao {
    fn desenha<'a>(&self, largura: f32, baixo: bool) -> Element<'a, Msg> {
        let lado = if baixo { 40.0 } else { 56.0 };
        let mut nome = row![
            text(self.titulo.clone())
                .size(17)
                .font(negrito())
                .color(Color::WHITE)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if self.selo > 0 {
            nome = nome.push(efeitos::selo(self.selo));
        }
        button(
            container(
                row![
                    svg(svg::Handle::from_memory(self.desenho))
                        .width(lado)
                        .height(lado),
                    column![nome, text(self.frase.clone()).size(13).color(CLARO)].spacing(3),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            )
            .center_y(Length::Fill),
        )
        .width(largura)
        .height(if baixo { 64.0 } else { 96.0 })
        .padding([0, 18])
        .style(|_, st| button::Style {
            background: Some(Background::Color(match st {
                button::Status::Hovered => tema::rgb(0x3b3e47),
                button::Status::Pressed => tema::rgb(0x24262b),
                _ => tema::rgb(0x2c2e35),
            })),
            border: iced::border::rounded(tema::RAIO_GRANDE),
            shadow: tema::sombra(),
            ..Default::default()
        })
        .on_press(manda(self.msg.clone()))
        .into()
    }
}

fn inicio<'a>(c: Contexto<'a>) -> Element<'a, Msg> {
    let todas = da_conversa(c.conversa);
    let andando = todas.iter().filter(|p| p.jogando()).count();
    let minha_vez = todas
        .iter()
        .filter(|p| p.jogando() && p.lado_de(c.meu_uid) == Some(p.vez()))
        .count();
    let convite = todas
        .iter()
        .any(|p| p.fim.is_none() && !p.jogando() && p.lado_de(c.meu_uid).is_none());
    let outro = c
        .membros
        .iter()
        .find(|m| Some(m.uid.as_str()) != c.meu_uid)
        .filter(|_| !c.conversa.starts_with("grp_"));
    let cartoes = [
        Cartao {
            desenho: AMIGOS,
            titulo: outro.map_or("Jogar com o grupo".into(), |m| {
                format!("Jogar com {}", m.name)
            }),
            frase: if outro.is_some() {
                "O convite vai no chat".into()
            } else {
                "Joga quem aceitar primeiro".into()
            },
            selo: 0,
            msg: XadrezMsg::Cria { computador: false },
        },
        Cartao {
            desenho: COMPUTADOR,
            titulo: "Contra o computador".into(),
            frase: "Do fácil ao difícil".into(),
            selo: 0,
            msg: XadrezMsg::Cria { computador: true },
        },
        Cartao {
            desenho: PARTIDAS_SVG,
            titulo: "Partidas".into(),
            frase: match andando {
                _ if minha_vez > 0 => "É a sua vez".into(),
                _ if convite => "Tem convite aberto".into(),
                0 => "Assista e reveja".into(),
                n => format!("{n} em andamento"),
            },
            selo: minha_vez,
            msg: XadrezMsg::Vai(Lugar::Partidas),
        },
    ];
    let miolo = responsive(move |tam| {
        let de_lado = tam.width >= 860.0;
        let baixo = tam.height < if de_lado { 400.0 } else { 560.0 };
        let largura = if de_lado {
            ((tam.width - 88.0) / 3.0).min(292.0)
        } else {
            (tam.width - 40.0).min(380.0)
        };
        let lista = cartoes.iter().map(|k| k.desenha(largura, baixo));
        let ocupa = match (de_lado, baixo) {
            (true, true) => 64.0,
            (true, false) => 96.0,
            (false, true) => 3.0 * 64.0 + 16.0,
            (false, false) => 3.0 * 96.0 + 16.0,
        };
        let lista: Element<'a, Msg> = if de_lado {
            iced::widget::row(lista).spacing(16).into()
        } else {
            Column::with_children(lista).spacing(8).into()
        };
        let alto = ((tam.height - ocupa) * 0.55)
            .clamp(56.0, 280.0)
            .min((tam.width - 40.0) * 0.46);
        // The name comes a little past its size and settles.
        let s = anim::progresso("xadrez-abre").map_or(1.0, |t| {
            1.0 - (1.0 - t).powi(2) * (std::f32::consts::PI * t * 1.5).cos() * 0.3
        });
        container(
            column![
                fluido::cresce(image(LOGO.clone()).height(alto), s, (0.5, 0.5)),
                lista
            ]
            .spacing(if baixo { 14 } else { 32 })
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into()
    });
    if c.plateia.is_empty() {
        return miolo.into();
    }
    stack![
        miolo,
        container(plateia(&c.plateia))
            .align_bottom(Length::Fill)
            .padding(14),
    ]
    .into()
}

fn partidas<'a>(s: &'a Praca, c: &Contexto<'a>) -> Element<'a, Msg> {
    let (membros, uid) = (c.membros, c.meu_uid);
    let procura = s.busca.trim().to_lowercase();
    let lista: Vec<Partida> = da_conversa(c.conversa)
        .into_iter()
        .filter(|p| match s.filtro {
            Filtro::Todas => true,
            Filtro::Minhas => p.lado_de(uid).is_some(),
            Filtro::Abertas => p.fim.is_none(),
            Filtro::Encerradas => p.fim.is_some(),
        })
        .filter(|p| {
            nome_da_partida(&p.id).to_lowercase().contains(&procura)
                || (0..2).any(|l| p.nome(l).to_lowercase().contains(&procura))
        })
        .collect();
    let filtros = tela::botoes_segmentados(
        [
            (Filtro::Todas, "Todas".to_string()),
            (Filtro::Minhas, "Minhas".to_string()),
            (Filtro::Abertas, "Abertas".to_string()),
            (Filtro::Encerradas, "Encerradas".to_string()),
        ],
        s.filtro,
        |f| manda(XadrezMsg::Filtra(f)),
    );
    let nova = button(text("Nova partida").size(14).font(tema::media()))
        .padding([9, 16])
        .style(botao_do_jogo(VERDE, Color::WHITE))
        .on_press(manda(XadrezMsg::Cria { computador: false }));
    let barra = row![
        container(filtros).width(Length::Fill).max_width(400),
        space().width(Length::Fill),
        container(efeitos::campo_de_busca(
            "xadrez-busca",
            "Buscar",
            &s.busca,
            |t| manda(XadrezMsg::Procura(t)),
            None,
        ))
        .width(190),
        nova,
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let corpo: Element<'a, Msg> = if lista.is_empty() {
        let frase = if s.carregando {
            "Buscando as partidas…"
        } else if s.busca.is_empty() {
            "Nenhuma partida por aqui"
        } else {
            "Nada com esse nome"
        };
        efeitos::vazio(icones::cavalo(), frase, None)
    } else {
        responsive(move |tam| {
            const CARTAO: f32 = 432.0;
            let colunas = ((tam.width / (CARTAO + 14.0)) as usize).max(1);
            let linhas = lista.chunks(colunas).map(|l| {
                iced::widget::row(l.iter().map(|p| {
                    container(cartao_da_partida(p, membros, uid, false))
                        .width(CARTAO.min(tam.width - 12.0))
                        .into()
                }))
                .spacing(14)
                .into()
            });
            fluido::scrollable(
                container(Column::with_children(linhas).spacing(14)).center_x(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        })
        .into()
    };
    column![barra, container(corpo).height(Length::Fill)]
        .spacing(16)
        .padding(Padding::from([4, 20]).bottom(16))
        .into()
}

/// Big choice: a tile that lights up when it is the chosen one.
fn ladrilho<'a>(
    conteudo: impl Into<Element<'a, Msg>>,
    marcado: bool,
    altura: f32,
    msg: XadrezMsg,
) -> Element<'a, Msg> {
    let destaque = tema::cores().destaque;
    button(container(conteudo).center(Length::Fill))
        .width(Length::Fill)
        .height(altura)
        .padding(4)
        .style(move |_, st| {
            let base = if marcado {
                tema::mistura(PAINEL, destaque, 0.35)
            } else {
                PAINEL_FORTE
            };
            button::Style {
                background: Some(Background::Color(match st {
                    button::Status::Hovered => tema::mistura(base, Color::WHITE, 0.1),
                    button::Status::Pressed => tema::mistura(base, Color::BLACK, 0.15),
                    _ => base,
                })),
                text_color: Color::WHITE,
                border: iced::Border {
                    color: if marcado { destaque } else { base },
                    width: 2.0,
                    radius: tema::RAIO.into(),
                },
                ..Default::default()
            }
        })
        .on_press(manda(msg))
        .into()
}

/// What is chosen before a game.
fn escolhas<'a>(n: NovaPartida, eh_grupo: bool, casas: Casas) -> Element<'a, Msg> {
    let muda = move |n: NovaPartida| XadrezMsg::Muda(n);
    let rotulo = |t: &'static str| text(t).size(14).font(tema::media()).color(CLARO);
    let quem = tela::botoes_segmentados(
        [
            (
                false,
                if eh_grupo { "Com o grupo" } else { "Convidar" }.to_string(),
            ),
            (true, "Computador".to_string()),
        ],
        n.computador,
        move |computador| manda(muda(NovaPartida { computador, ..n })),
    );
    // Each king over a square where it stands out.
    let rei = |l, lado: f32| {
        container(
            svg(tabuleiro::peca(l, Piece::King))
                .width(lado)
                .height(lado),
        )
        .style(caixa(
            if l == Lado::White {
                casas.escura
            } else {
                casas.clara
            },
            4.0,
        ))
    };
    let cor = |nome: &'static str, cor: Cor, figura: Element<'a, Msg>| {
        ladrilho(
            column![figura, text(nome).size(13).font(tema::media())]
                .spacing(5)
                .align_x(Alignment::Center),
            n.cor == cor,
            86.0,
            muda(NovaPartida { cor, ..n }),
        )
    };
    let pecas = row![
        cor("Brancas", Cor::Brancas, rei(Lado::White, 44.0).into()),
        cor(
            "Sorteio",
            Cor::Sorteio,
            row![rei(Lado::White, 44.0), rei(Lado::Black, 44.0)].into()
        ),
        cor("Pretas", Cor::Pretas, rei(Lado::Black, 44.0).into()),
    ]
    .spacing(8);
    let (nome, opcoes): (_, Element<'a, Msg>) = if n.computador {
        (
            "Nível",
            tela::botoes_segmentados(
                Nivel::TODOS.map(|v| (v, v.nome().to_string())),
                n.nivel,
                move |nivel| manda(muda(NovaPartida { nivel, ..n })),
            ),
        )
    } else {
        let linhas = RITMOS.chunks(4).map(|l| {
            iced::widget::row(l.iter().map(|&(m, i)| {
                let nome = match (m, i) {
                    (0, _) => "Sem relógio".to_string(),
                    (m, 0) => format!("{m} min"),
                    (m, i) => format!("{m} + {i}"),
                };
                ladrilho(
                    text(nome).size(14).font(tema::media()),
                    n.ritmo == (m, i),
                    40.0,
                    muda(NovaPartida { ritmo: (m, i), ..n }),
                )
            }))
            .spacing(8)
            .into()
        });
        (
            "Tempo de cada um",
            Column::with_children(linhas).spacing(8).into(),
        )
    };
    column![
        quem,
        column![rotulo("Suas peças"), pecas].spacing(8),
        column![rotulo(nome), opcoes].spacing(8),
    ]
    .spacing(16)
    .into()
}

fn criar<'a>(n: NovaPartida, c: &Contexto<'a>) -> Element<'a, Msg> {
    let eh_grupo = c.conversa.starts_with("grp_");
    responsive(move |tam| {
        let nome = match (n.computador, n.enviando) {
            (true, _) => "Jogar",
            (_, true) => "Enviando…",
            _ => "Enviar convite",
        };
        let vai = button(container(text(nome).size(16).font(negrito())).center_x(Length::Fill))
            .width(Length::Fill)
            .padding(13)
            .style(botao_do_jogo(VERDE, Color::WHITE))
            .on_press_maybe((!n.enviando).then_some(manda(XadrezMsg::Comeca)));
        let painel = container(
            column![
                escolhas(n, eh_grupo, estilo::atual().casas()),
                space().height(4),
                vai
            ]
            .spacing(16),
        )
        .padding(18)
        .width((tam.width - 40.0).min(420.0))
        .style(caixa(PAINEL, tema::RAIO_GRANDE));
        let mut linha = row![].spacing(24).align_y(Alignment::Center);
        // A board to look at while choosing, already on the chosen side.
        let livre = (tam.width - 420.0 - 64.0).min(tam.height - 32.0).min(560.0);
        if livre >= 240.0 {
            let mesa = Tabuleiro::parado(&cozy_chess::Board::default(), n.cor == Cor::Pretas, None);
            linha = linha.push(mesa.desenha((livre / 8.0).floor() * 8.0).map(manda));
        }
        linha = linha.push(fluido::scrollable(painel));
        container(linha).center(Length::Fill).into()
    })
    .into()
}

// --- Board and pieces --------------------------------------------------------------

/// Four squares of a board.
fn amostra<'a>(c: Casas, lado: f32) -> Element<'a, Msg> {
    let q = |cor, raio: iced::border::Radius| {
        container(space())
            .width(lado / 2.0)
            .height(lado / 2.0)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(cor)),
                border: iced::Border {
                    radius: raio,
                    ..Default::default()
                },
                ..Default::default()
            })
    };
    let r = iced::border::Radius::default();
    column![
        row![q(c.clara, r.top_left(5)), q(c.escura, r.top_right(5))],
        row![q(c.escura, r.bottom_left(5)), q(c.clara, r.bottom_right(5))],
    ]
    .into()
}

pub fn janela_ajustes<'a>() -> Element<'a, Msg> {
    let e = estilo::atual();
    let c = tema::cores();
    let casas = e.casas();
    let aro = |marcado: bool| {
        move |_: &Theme, st: button::Status| button::Style {
            background: Some(Background::Color(match st {
                button::Status::Hovered | button::Status::Pressed => {
                    tema::mistura(c.forte, c.texto, 0.1)
                }
                _ => c.forte,
            })),
            border: iced::Border {
                color: if marcado { c.destaque } else { c.forte },
                width: 2.0,
                radius: tema::RAIO.into(),
            },
            text_color: c.texto,
            ..Default::default()
        }
    };
    let muda = |e: Estilo| manda(XadrezMsg::Estilo(e));
    let titulo = |t: &'static str| text(t).size(14).font(tema::media()).style(crate::fraco);
    let boards = TABULEIROS.chunks(4).map(|l| {
        iced::widget::row(l.iter().map(|&t| {
            efeitos::com_dica(
                button(amostra(t, 54.0))
                    .padding(6)
                    .style(aro(t.id == casas.id))
                    .on_press(muda(Estilo {
                        tabuleiro: t.id.into(),
                        ..e.clone()
                    })),
                t.nome,
                iced::widget::tooltip::Position::Top,
            )
        }))
        .spacing(8)
        .into()
    });
    let pecas = Pecas::TODAS.map(|p| {
        button(
            column![
                svg(tabuleiro::peca_de(p, Lado::White, Piece::Knight))
                    .width(44)
                    .height(44),
                text(p.nome()).size(12).font(tema::media()),
            ]
            .spacing(2)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(8)
        .style(aro(p == e.pecas))
        .on_press(muda(Estilo {
            pecas: p,
            ..e.clone()
        }))
        .into()
    });
    let liga = |nome: &'static str, ligado: bool, novo: Estilo| {
        row![
            text(nome).size(14).width(Length::Fill),
            fluido::interruptor(ligado, muda(novo)),
        ]
        .align_y(Alignment::Center)
    };
    let esquerda = column![
        titulo("Tabuleiro"),
        Column::with_children(boards).spacing(8),
        space().height(4),
        titulo("Peças"),
        iced::widget::row(pecas).spacing(8),
    ]
    .spacing(10)
    .width(288);
    // A real position, so that everything that can be switched shows.
    let jogo = Jogo::de(&["e2e4", "e7e5", "g1f3", "b8c6", "f1c4"].map(String::from));
    let mut mesa = Tabuleiro::parado(
        jogo.atual(),
        false,
        jogo.passos.last().map(|p| (p.de, p.para)),
    );
    mesa.letras = true;
    mesa.escolhida = Some(Square::G8);
    mesa.destinos = regras::destinos(jogo.atual(), Square::G8);
    let direita = column![
        mesa.desenha(312.0).map(|_| Msg::Nenhum),
        liga(
            "Letras e números",
            e.coordenadas,
            Estilo {
                coordenadas: !e.coordenadas,
                ..e.clone()
            }
        ),
        liga(
            "Destacar o último lance",
            e.ultimo,
            Estilo {
                ultimo: !e.ultimo,
                ..e.clone()
            }
        ),
        liga(
            "Mostrar os lances possíveis",
            e.destinos,
            Estilo {
                destinos: !e.destinos,
                ..e.clone()
            }
        ),
        liga(
            "Praça ao fundo",
            e.cenario,
            Estilo {
                cenario: !e.cenario,
                ..e.clone()
            }
        ),
    ]
    .spacing(12)
    .width(312);
    container(
        column![
            efeitos::cabeca_de_janela("Tabuleiro e peças", manda(XadrezMsg::Ajustes(false))),
            row![esquerda, direita].spacing(24),
        ]
        .width(624)
        .spacing(16),
    )
    .padding(20)
    .style(tema::flutuante)
    .into()
}
