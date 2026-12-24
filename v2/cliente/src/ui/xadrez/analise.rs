//! The review of a finished game on the screen: the table, the walk through
//! the moves, the graph, the evaluation bar and the marks over the board.

use std::sync::Arc;

use cozy_chess::Square;
use iced::widget::canvas::{self, Action, Canvas, Event, Frame, Geometry, Path, Stroke};
use iced::widget::{column, svg};
use iced::{Point, Rectangle, Renderer, Size, Theme, Vector, mouse};

use super::super::{efeitos, fluido};
use super::revisao::{self, Nota, Revisao, Rotulo};
use super::telas::{botao_da_barra, botao_de_texto, botao_do_jogo, botoes_de_navegar, caixa, foto};
use super::*;

pub(super) const BARRA: &str = "xadrez-barra";
pub(super) const SELO: &str = "xadrez-selo";
pub(super) const SELO_DURA: Duration = Duration::from_millis(1500);
/// The evaluation bar and the space until the board.
pub(super) const LARGURA_DA_BARRA: f32 = 32.0;

const CLARO: Color = tema::rgb(0xf2f3f5);
const TINTA: Color = tema::rgb(0x1f2023);
const PRETAS: Color = tema::rgb(0x44464d);

pub(super) fn selo(r: Rotulo) -> svg::Handle {
    static SELOS: LazyLock<[svg::Handle; 11]> = LazyLock::new(|| {
        macro_rules! s {
            ($($n:literal),*) => {
                [$(svg::Handle::from_memory(
                    include_bytes!(concat!("../../../assets/xadrez/selos/", $n, ".svg")).as_slice(),
                )),*]
            };
        }
        // In the order of `Rotulo`.
        s![
            "brilhante",
            "excelente",
            "traicoeiro",
            "livro",
            "melhor",
            "otimo",
            "bom",
            "imprecisao",
            "erro",
            "perdida",
            "capivarada"
        ]
    });
    SELOS[r as usize].clone()
}

pub(super) fn selo_de<'a>(r: Rotulo, lado: f32) -> Element<'a, Msg> {
    svg(selo(r)).width(lado).height(lado).into()
}

impl EstadoXadrez {
    /// The label of the move on the board, if the review is being walked.
    pub(super) fn nota(&self) -> Option<&Nota> {
        match &self.revisao {
            Some(Revisando::Pronta {
                r, resumo: false, ..
            }) => r.notas.get(self.vendo().checked_sub(1)?),
            _ => None,
        }
    }

    fn vendo_o_melhor(&self) -> bool {
        matches!(self.revisao, Some(Revisando::Pronta { melhor: true, .. }))
    }
}

/// What the review changes on the board: the squares, and the mark and the
/// arrow that go over the pieces.
pub(super) fn sobre_o_tabuleiro<'a>(
    x: &EstadoXadrez,
    t: &mut Tabuleiro,
    lado: f32,
) -> Option<Element<'a, Msg>> {
    let nota = x.nota()?;
    let mut e = Enfeites {
        t: Tabuleiro::parado(x.jogo.atual(), t.virado, t.ultimo),
        selo: None,
        seta: None,
    };
    if x.vendo_o_melhor() {
        let m = nota.melhor.as_ref()?;
        let (letras, virado) = (t.letras, t.virado);
        let (p, desliza, some) = (t.p, std::mem::take(&mut t.desliza), t.some);
        *t = Tabuleiro::parado(&m.depois, virado, Some((m.de, m.para)));
        (t.letras, t.p, t.desliza, t.some) = (letras, p, desliza, some);
        t.realce = Some(Rotulo::Melhor.cor());
        e.selo = Some((m.para, Rotulo::Melhor));
    } else {
        t.realce = Some(nota.rotulo.cor());
        e.selo = t.ultimo.map(|(_, para)| (para, nota.rotulo));
        if nota.rotulo.ruim() {
            e.seta = nota.melhor.as_ref().map(|m| (m.de, m.para));
        }
    }
    Some(Canvas::new(e).width(lado).height(lado).into())
}

/// Over the pieces; the board draws them above its own shapes.
struct Enfeites {
    t: Tabuleiro,
    selo: Option<(Square, Rotulo)>,
    seta: Option<(Square, Square)>,
}

/// Goes a little past the end and comes back.
fn salta(p: f32) -> f32 {
    let q = p - 1.0;
    1.0 + 2.70158 * q.powi(3) + 1.70158 * q.powi(2)
}

impl canvas::Program<Msg> for Enfeites {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        limites: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut q = Frame::new(renderer, limites.size());
        let casa = limites.width / 8.0;
        let meio = |c| self.t.canto(c, casa) + Vector::new(casa / 2.0, casa / 2.0);
        let p = anim::progresso(SELO).unwrap_or(1.0);
        // The piece arrives first.
        let depois = |de: f32, ate: f32| ((p - de) / (ate - de)).clamp(0.0, 1.0);

        if let Some((de, para)) = self.seta {
            let s = depois(0.2, 0.4);
            if s > 0.0 {
                seta(&mut q, meio(de), meio(para), casa, 1.0 - (1.0 - s).powi(3));
            }
        }
        let Some((c, r)) = self.selo else {
            return vec![q.into_geometry()];
        };
        if r == Rotulo::Brilhante && p < 1.0 {
            for atraso in [0.0, 0.12] {
                let s = depois(0.13 + atraso, 0.62 + atraso);
                if s == 0.0 {
                    continue;
                }
                let onda = 1.0 - (1.0 - s).powi(3);
                q.stroke(
                    &Path::circle(meio(c), casa * (0.45 + 1.1 * onda)),
                    Stroke::default()
                        .with_width(casa * 0.09 * (1.0 - s))
                        .with_color(Color {
                            a: (1.0 - s) * 0.9,
                            ..r.cor()
                        }),
                );
            }
        }
        let raio = casa * 0.2;
        let canto = self.t.canto(c, casa) + Vector::new(casa * 0.95, casa * 0.05);
        let dentro = |v: f32| v.clamp(raio, limites.width - raio);
        let lugar = Point::new(dentro(canto.x), dentro(canto.y));
        let s = salta(depois(0.1, 0.3)).max(0.0) * raio;
        q.draw_svg(
            Rectangle::new(lugar - Vector::new(s, s), Size::new(2.0 * s, 2.0 * s)),
            iced::advanced::svg::Svg::new(selo(r)),
        );
        // The rare ones say their name.
        if matches!(
            r,
            Rotulo::Brilhante | Rotulo::Excelente | Rotulo::Traicoeiro
        ) && p > 0.15
            && p < 1.0
        {
            let sobe = 1.0 - (1.0 - depois(0.15, 0.35)).powi(3);
            let some = 1.0 - depois(0.8, 1.0);
            let largura = casa * 1.35;
            let alto = casa * 0.32;
            let x = (meio(c).x).clamp(largura / 2.0, limites.width - largura / 2.0);
            // Below the square in the first line, where there is nothing above.
            let base = self.t.canto(c, casa).y;
            let y = if base < alto * 1.4 {
                base + casa + alto * 0.8 * sobe
            } else {
                base - alto * 0.35 - alto * 0.5 * sobe
            };
            let cor = |cor: Color| Color {
                a: some * sobe,
                ..cor
            };
            q.fill(
                &Path::rounded_rectangle(
                    Point::new(x - largura / 2.0, y - alto / 2.0),
                    Size::new(largura, alto),
                    (alto / 2.0).into(),
                ),
                cor(Color::WHITE),
            );
            q.fill_text(canvas::Text {
                content: format!("{}!", r.nome()),
                position: Point::new(x, y),
                color: cor(tema::mistura(r.cor(), Color::BLACK, 0.2)),
                size: (casa * 0.2).into(),
                font: negrito(),
                align_x: iced::widget::text::Alignment::Center,
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        vec![q.into_geometry()]
    }
}

/// From the center of a square to the center of another; the one of a knight
/// goes round the corner.
fn seta(q: &mut Frame, de: Point, para: Point, casa: f32, p: f32) {
    let cor = Color {
        a: 0.85 * p,
        ..Rotulo::Melhor.cor()
    };
    let d = para - de;
    let (cx, cy) = ((d.x / casa).abs().round(), (d.y / casa).abs().round());
    let canto = (cx.min(cy) == 1.0 && cx.max(cy) == 2.0).then(|| {
        if cx > cy {
            Point::new(para.x, de.y)
        } else {
            Point::new(de.x, para.y)
        }
    });
    let de_onde = canto.unwrap_or(de);
    let unidade = |v: Vector| v * (1.0 / v.x.hypot(v.y).max(0.001));
    let u = unidade(para - de_onde);
    let ponta = de_onde + (para - de_onde) * p;
    let ponta = ponta + u * (casa * 0.12);
    let base = ponta - u * (casa * 0.34);
    let saida = de + unidade(canto.unwrap_or(para) - de) * (casa * 0.32);
    q.stroke(
        &Path::new(|b| {
            b.move_to(saida);
            if let Some(c) = canto {
                b.line_to(c);
            }
            b.line_to(base);
        }),
        Stroke::default()
            .with_width(casa * 0.2)
            .with_color(cor)
            .with_line_join(canvas::LineJoin::Miter),
    );
    let lado = Vector::new(-u.y, u.x) * (casa * 0.26);
    q.fill(
        &Path::new(|b| {
            b.move_to(ponta);
            b.line_to(base + lado);
            b.line_to(base - lado);
            b.close();
        }),
        cor,
    );
}

/// Who is better, beside the board.
struct Avaliada {
    brancas: f32,
    texto: String,
    virado: bool,
}

impl canvas::Program<Msg> for Avaliada {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        limites: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut q = Frame::new(renderer, limites.size());
        let (l, h) = (limites.width, limites.height);
        q.fill(
            &Path::rounded_rectangle(Point::ORIGIN, limites.size(), 5.0.into()),
            PRETAS,
        );
        let alto = h * self.brancas / 100.0;
        if alto > 0.5 {
            let canto = iced::border::Radius::default();
            let cheia = alto > h - 0.5;
            let (y, r) = match (self.virado, cheia) {
                (_, true) => (0.0, 5.0.into()),
                (false, _) => (h - alto, canto.bottom(5.0)),
                (true, _) => (0.0, canto.top(5.0)),
            };
            q.fill(
                &Path::rounded_rectangle(Point::new(0.0, y), Size::new(l, alto), r),
                Color::WHITE,
            );
        }
        let melhores_brancas = self.brancas >= 50.0;
        q.fill_text(canvas::Text {
            content: self.texto.clone(),
            position: Point::new(
                l / 2.0,
                if melhores_brancas == self.virado {
                    10.0
                } else {
                    h - 10.0
                },
            ),
            color: if melhores_brancas { TINTA } else { CLARO },
            size: 10.0.into(),
            font: negrito(),
            align_x: iced::widget::text::Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });
        vec![q.into_geometry()]
    }
}

pub(super) fn barra_de_avaliacao<'a>(x: &EstadoXadrez, lado: f32) -> Option<Element<'a, Msg>> {
    let Some(Revisando::Pronta { r, barra, .. }) = &x.revisao else {
        return None;
    };
    let n = x.vendo();
    // With the best move on the board, what it was worth.
    let (cp, mate) = r.avaliacao(if x.vendo_o_melhor() { n - 1 } else { n });
    let p = anim::progresso(BARRA).unwrap_or(1.0);
    let ate = revisao::chance(cp);
    let brancas = barra + (ate - barra) * (1.0 - (1.0 - p).powi(3));
    Some(
        Canvas::new(Avaliada {
            brancas: if mate.is_some() || cp.abs() > 20_000 {
                brancas
            } else {
                brancas.clamp(4.0, 96.0)
            },
            texto: revisao::placar(cp, mate)
                .trim_start_matches(['+', '−'])
                .to_string(),
            virado: x.virado,
        })
        .width(LARGURA_DA_BARRA - 8.0)
        .height(lado)
        .into(),
    )
}

/// How the game went, from the first move to the last. A click goes there.
struct Grafico {
    r: Arc<Revisao>,
    vendo: usize,
}

impl Grafico {
    fn lance_em(&self, limites: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let p = cursor.position_in(limites)?;
        let n = self.r.notas.len();
        Some(((p.x / limites.width * n as f32).round() as usize).clamp(1, n))
    }
}

impl canvas::Program<Msg> for Grafico {
    type State = ();

    fn update(
        &self,
        (): &mut (),
        evento: &Event,
        limites: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Msg>> {
        match evento {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let i = self.lance_em(limites, cursor)?;
                Some(Action::publish(manda(XadrezMsg::VaiAo(i))).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => Some(Action::request_redraw()),
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        limites: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut q = Frame::new(renderer, limites.size());
        let (l, h) = (limites.width, limites.height);
        let n = self.r.notas.len();
        let ponto = |i: usize| {
            let c = revisao::chance(self.r.avaliacao(i).0).clamp(4.0, 96.0);
            Point::new(l * i as f32 / n as f32, h * (1.0 - c / 100.0))
        };
        q.fill(
            &Path::rounded_rectangle(Point::ORIGIN, limites.size(), 6.0.into()),
            PRETAS,
        );
        q.fill(
            &Path::new(|b| {
                b.move_to(Point::new(0.0, h));
                for i in 0..=n {
                    b.line_to(ponto(i));
                }
                b.line_to(Point::new(l, h));
                b.close();
            }),
            CLARO,
        );
        q.fill_rectangle(
            Point::new(0.0, h / 2.0 - 0.5),
            Size::new(l, 1.0),
            tema::rgb(0x8d8f96),
        );
        let linha = |q: &mut Frame, i: usize, cor: Color| {
            let x = (ponto(i).x - 1.0).clamp(0.0, l - 2.0);
            q.fill_rectangle(Point::new(x, 0.0), Size::new(2.0, h), cor);
        };
        if let Some(nota) = self.vendo.checked_sub(1).and_then(|i| self.r.notas.get(i)) {
            linha(&mut q, self.vendo, nota.rotulo.cor());
        }
        for (i, nota) in self.r.notas.iter().enumerate() {
            if nota.rotulo.chama_atencao() {
                q.fill(&Path::circle(ponto(i + 1), 3.2), nota.rotulo.cor());
            }
        }
        if let Some(i) = self.lance_em(limites, cursor) {
            linha(&mut q, i, tema::rgb(0x5865f2));
            let (cp, mate) = self.r.avaliacao(i);
            let largura = 44.0;
            let x = (ponto(i).x - largura / 2.0).clamp(2.0, l - largura - 2.0);
            q.fill(
                &Path::rounded_rectangle(Point::new(x, 3.0), Size::new(largura, 17.0), 4.0.into()),
                TINTA,
            );
            q.fill_text(canvas::Text {
                content: revisao::placar(cp, mate),
                position: Point::new(x + largura / 2.0, 11.5),
                color: Color::WHITE,
                size: 11.0.into(),
                font: negrito(),
                align_x: iced::widget::text::Alignment::Center,
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        vec![q.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _: &(),
        limites: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(limites) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

fn grafico<'a>(r: &Arc<Revisao>, vendo: usize) -> Element<'a, Msg> {
    Canvas::new(Grafico {
        r: r.clone(),
        vendo,
    })
    .width(Length::Fill)
    .height(56)
    .into()
}

fn vazia<'a>(titulo: String, embaixo: Element<'a, Msg>) -> Element<'a, Msg> {
    container(
        column![
            ico(icones::cavalo(), 44.0, APAGADO),
            text(titulo)
                .size(15)
                .font(tema::media())
                .color(Color::WHITE),
            embaixo,
        ]
        .spacing(14)
        .align_x(Alignment::Center),
    )
    .center(Length::Fill)
    .padding(24)
    .into()
}

/// Downloading, thinking, or what went wrong.
fn espera<'a>(baixando: bool, p: f32) -> Element<'a, Msg> {
    let trilho = responsive(move |t| {
        container(
            container(space().height(8))
                .width((t.width * p.clamp(0.02, 1.0)).max(8.0))
                .style(caixa(VERDE, 4.0)),
        )
        .width(Length::Fill)
        .style(caixa(PAINEL_FORTE, 4.0))
        .into()
    })
    .height(8);
    let detalhe = if baixando {
        "É o motor de xadrez que avalia os lances. Só na primeira vez."
    } else {
        "O Stockfish está pensando em cada lance."
    };
    vazia(
        if baixando {
            format!("Baixando o Stockfish… {:.0}%", p * 100.0)
        } else {
            format!("Analisando a partida… {:.0}%", p * 100.0)
        },
        column![
            trilho,
            text(detalhe)
                .size(13)
                .color(APAGADO)
                .align_x(Alignment::Center)
                .width(Length::Fill),
        ]
        .spacing(12)
        .into(),
    )
}

/// The label, the move, how the game is and why.
fn balao<'a>(x: &EstadoXadrez, r: &Revisao) -> Element<'a, Msg> {
    let n = x.vendo();
    let Some(i) = n.checked_sub(1) else {
        return container(
            text("Posição inicial. Use → para andar pelos lances.")
                .size(14)
                .color(TINTA),
        )
        .padding(12)
        .width(Length::Fill)
        .height(112)
        .style(caixa(CLARO, tema::RAIO))
        .into();
    };
    let nota = &r.notas[i];
    let (rotulo, lance, frase, por_que, (cp, mate)) = match &nota.melhor {
        Some(m) if x.vendo_o_melhor() => (
            Rotulo::Melhor,
            m.nome.clone(),
            "era o melhor lance",
            format!(
                "O que o motor jogaria no lugar de {}.",
                x.jogo.passos[i].nome
            ),
            r.avaliacao(i),
        ),
        _ => (
            nota.rotulo,
            x.jogo.passos[i].nome.clone(),
            nota.rotulo.frase(),
            nota.por_que.clone(),
            (nota.cp, nota.mate),
        ),
    };
    let s = anim::progresso(SELO).map_or(1.0, |p| salta((p / 0.25).min(1.0)));
    container(
        column![
            row![
                fluido::cresce(selo_de(rotulo, 24.0), 0.7 + 0.3 * s, (0.5, 0.5)),
                iced::widget::rich_text![
                    iced::widget::span::<(), _>(lance).font(negrito()),
                    iced::widget::span(format!(" {frase}"))
                        .font(tema::media())
                        .color(tema::mistura(rotulo.cor(), Color::BLACK, 0.42)),
                ]
                .size(15)
                .color(TINTA)
                .width(Length::Fill),
                container(
                    text(revisao::placar(cp, mate))
                        .size(12)
                        .font(negrito())
                        .color(TINTA)
                )
                .padding([3, 7])
                .style(caixa(tema::rgb(0xd9dbdf), 4.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(por_que).size(13).color(tema::rgb(0x43454b)),
        ]
        .spacing(7),
    )
    .padding(12)
    .width(Length::Fill)
    .height(112)
    .clip(true)
    .style(caixa(CLARO, tema::RAIO))
    .into()
}

/// What is under the balloon: see the best move and go on.
fn seguir<'a>(x: &EstadoXadrez) -> Element<'a, Msg> {
    let n = x.vendo();
    let mut l = row![].spacing(8);
    if x.vendo_o_melhor() {
        l = l.push(botao_de_texto(
            "Voltar ao jogo",
            PAINEL_FORTE,
            Color::WHITE,
            Some(XadrezMsg::Melhor(false)),
        ));
    } else if x.nota().is_some_and(|n| n.melhor.is_some()) {
        l = l.push(botao_de_texto(
            "Ver o melhor",
            PAINEL_FORTE,
            Color::WHITE,
            Some(XadrezMsg::Melhor(true)),
        ));
    }
    l.push(if n < x.no_fim() {
        botao_de_texto(
            "Próximo",
            VERDE,
            Color::WHITE,
            Some(XadrezMsg::VaiAo(n + 1)),
        )
    } else {
        botao_de_texto("Ver o resumo", VERDE, Color::WHITE, Some(XadrezMsg::Resumo))
    })
    .into()
}

fn tabela<'a>(p: &Partida, r: &Revisao, membros: &'a [Membro]) -> Element<'a, Msg> {
    const COLUNA: f32 = 66.0;
    let coluna = |e: Element<'a, Msg>| container(e).center_x(COLUNA);
    let precisao = |l: usize| {
        let (fundo, cor) = if l == 0 {
            (Color::WHITE, TINTA)
        } else {
            (PAINEL_FORTE, Color::WHITE)
        };
        let t = r.precisao[l].map_or("–".into(), |v| format!("{v:.1}").replace('.', ","));
        coluna(
            container(text(t).size(15).font(negrito()).color(cor))
                .center_x(54)
                .padding([4, 0])
                .style(caixa(fundo, 5.0))
                .into(),
        )
    };
    let nome = |t: &'a str| {
        text(t)
            .size(13)
            .font(tema::media())
            .color(tema::rgb(0xd5d6d9))
            .width(Length::Fill)
    };
    let pessoa = |l: usize| {
        let ganhou = p.fim.as_ref().and_then(|f| f.vencedor) == Some(l);
        coluna(
            container(foto(p.jogador(l), membros, 38.0, PAINEL))
                .padding(2)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: if ganhou { VERDE } else { Color::TRANSPARENT },
                        width: 2.0,
                        radius: 21.0.into(),
                    },
                    ..Default::default()
                })
                .into(),
        )
    };
    let mut col = column![
        row![nome("Jogadores"), pessoa(0), space().width(24), pessoa(1)].align_y(Alignment::Center),
        row![
            nome("Precisão"),
            precisao(0),
            space().width(24),
            precisao(1)
        ]
        .align_y(Alignment::Center),
        space().height(2),
    ]
    .spacing(6);
    for t in Rotulo::TODOS {
        let conta = |l: usize| {
            let v = r.conta(t, l);
            coluna(
                text(v.to_string())
                    .size(14)
                    .font(negrito())
                    .color(if v == 0 {
                        tema::mistura(t.cor(), PAINEL, 0.55)
                    } else {
                        t.cor()
                    })
                    .into(),
            )
        };
        col = col.push(
            row![
                nome(t.nome()),
                conta(0),
                selo_de(t, 20.0),
                space().width(4),
                conta(1)
            ]
            .align_y(Alignment::Center)
            .height(20),
        );
    }
    col.padding(Padding::ZERO.horizontal(14)).into()
}

/// The whole panel beside the board while the review is open.
pub(super) fn painel<'a>(
    x: &EstadoXadrez,
    p: &Partida,
    membros: &'a [Membro],
    altura: f32,
) -> Element<'a, Msg> {
    let walking = matches!(x.revisao, Some(Revisando::Pronta { resumo: false, .. }));
    let mut topo = row![].spacing(4).align_y(Alignment::Center);
    if walking {
        topo = topo.push(botao_da_barra(
            icones::voltar(),
            "Resumo",
            XadrezMsg::Resumo,
        ));
    }
    let topo = topo
        .push(
            container(
                text("Revisão da partida")
                    .size(16)
                    .font(negrito())
                    .color(Color::WHITE),
            )
            .width(Length::Fill)
            .padding(Padding::ZERO.left(if walking { 0.0 } else { 8.0 })),
        )
        .push(botao_da_barra(
            icones::fechar(),
            "Fechar a revisão",
            XadrezMsg::SaiDaRevisao,
        ))
        .padding([6, 6]);
    let baixo = |e| {
        container(e)
            .padding(10)
            .style(caixa(tema::rgb(0x1b1c1f), 0.0))
    };
    let corpo: Element<'a, Msg> = match &x.revisao {
        Some(Revisando::Andando { baixando, p, .. }) => espera(*baixando, *p),
        Some(Revisando::Falhou(e)) => vazia(
            e.clone(),
            botao_de_texto(
                "Tentar de novo",
                VERDE,
                Color::WHITE,
                Some(XadrezMsg::Revisa),
            ),
        ),
        Some(Revisando::Pronta {
            r, resumo: true, ..
        }) => {
            let mut miolo = column![
                container(grafico(r, x.vendo())).padding(Padding::ZERO.horizontal(12)),
                tabela(p, r, membros),
            ]
            .spacing(10);
            if let Some(a) = &r.abertura {
                miolo = miolo.push(
                    text(a.clone())
                        .size(12)
                        .color(APAGADO)
                        .width(Length::Fill)
                        .align_x(Alignment::Center),
                );
            }
            column![
                fluido::scrollable(miolo).height(Length::Fill),
                baixo(botao_de_texto(
                    "Começar a revisão",
                    VERDE,
                    Color::WHITE,
                    Some(XadrezMsg::VaiAo(1)),
                )),
            ]
            .into()
        }
        Some(Revisando::Pronta { r, .. }) => column![
            container(column![balao(x, r), seguir(x)].spacing(8))
                .padding(Padding::new(10.0).top(2.0)),
            container(super::telas::lista_de_lances(x)).height(Length::Fill),
            baixo(
                column![grafico(r, x.vendo()), botoes_de_navegar(x)]
                    .spacing(8)
                    .into()
            ),
        ]
        .into(),
        None => space().into(),
    };
    container(column![
        topo,
        efeitos::troca("xadrez-revisao", container(corpo).height(Length::Fill)),
    ])
    .width(LATERAL)
    .height(altura)
    .clip(true)
    .style(caixa(PAINEL, tema::RAIO_GRANDE))
    .into()
}

/// Without room beside the board: only the walk through the moves.
pub(super) const FAIXA: f32 = 168.0;

pub(super) fn faixa<'a>(x: &EstadoXadrez) -> Option<Element<'a, Msg>> {
    let conteudo = match x.revisao.as_ref()? {
        Revisando::Andando { baixando, p, .. } => espera(*baixando, *p),
        Revisando::Falhou(e) => text(e.clone()).size(14).color(Color::WHITE).into(),
        Revisando::Pronta { r, .. } => column![balao(x, r), seguir(x)].spacing(8).into(),
    };
    Some(container(conteudo).height(FAIXA).into())
}

/// Opens the review, for anybody who sees a finished game.
pub(super) fn botao_revisar<'a>(p: &Partida) -> Option<Element<'a, Msg>> {
    if p.fim.is_none() || p.lances.len() < 2 {
        return None;
    }
    Some(
        button(
            container(
                row![
                    selo_de(Rotulo::Melhor, 18.0),
                    text("Revisar partida").size(15).font(negrito()),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .center_x(Length::Fill),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(botao_do_jogo(tema::rgb(0x5f9338), Color::WHITE))
        .on_press(manda(XadrezMsg::Revisa))
        .into(),
    )
}
