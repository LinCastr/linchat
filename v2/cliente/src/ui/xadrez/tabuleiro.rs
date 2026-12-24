//! The chess board: squares, marks and pieces, by click or by dragging.

use cozy_chess::{Board, Color as Lado, File, Piece, Rank, Square};
use iced::widget::canvas::{self, Action, Canvas, Event, Frame, Geometry, Path, Stroke};
use iced::widget::svg;
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
use std::sync::LazyLock;

use super::XadrezMsg;
use super::estilo::{self, Acabamento, Pecas};
use super::regras::Casas;
use crate::tema;

const MARCA: Color = tema::rgb(0xf6f55c);
const PREMOVE: Color = tema::rgb(0xf42a32);
const PERIGO: Color = tema::rgb(0xe8513f);

/// By set, color and piece.
static PECAS: LazyLock<[[[svg::Handle; 6]; 2]; 3]> = LazyLock::new(|| {
    macro_rules! lado {
        ($c:literal, $l:literal) => {
            [
                lado!($c, "peao", $l),
                lado!($c, "cavalo", $l),
                lado!($c, "bispo", $l),
                lado!($c, "torre", $l),
                lado!($c, "dama", $l),
                lado!($c, "rei", $l),
            ]
        };
        ($c:literal, $p:literal, $l:literal) => {
            svg::Handle::from_memory(
                include_bytes!(concat!(
                    "../../../assets/pecas/",
                    $c,
                    "/",
                    $p,
                    "-",
                    $l,
                    ".svg"
                ))
                .as_slice(),
            )
        };
    }
    [
        [lado!("classicas", "b"), lado!("classicas", "p")],
        [lado!("planas", "b"), lado!("planas", "p")],
        [lado!("torneio", "b"), lado!("torneio", "p")],
    ]
});

pub fn peca_de(conjunto: Pecas, lado: Lado, p: Piece) -> svg::Handle {
    PECAS[conjunto as usize][lado as usize][p as usize].clone()
}

pub fn peca(lado: Lado, p: Piece) -> svg::Handle {
    peca_de(estilo::atual().pecas, lado, p)
}

/// Captured pieces in a line, as flat figures that read well over the dark
/// stage; the ones of the same kind overlap.
struct Capturadas(Lado, Vec<Piece>);

const ALTO: f32 = 18.0;

impl Capturadas {
    fn lugares(&self) -> impl Iterator<Item = (f32, Piece)> {
        let mut x = -4.0;
        let mut antes = None;
        self.1.iter().map(move |&p| {
            x += match antes {
                None => 0.0,
                Some(a) if a == p => 7.0,
                Some(_) => 14.0,
            };
            antes = Some(p);
            (x, p)
        })
    }
}

impl canvas::Program<crate::Msg> for Capturadas {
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
        let cor = if self.0 == Lado::White {
            tema::rgb(0xe3e4e6)
        } else {
            tema::rgb(0x8a8c93)
        };
        for (x, p) in self.lugares() {
            q.draw_svg(
                Rectangle::new(Point::new(x, 0.0), Size::new(ALTO, ALTO)),
                iced::advanced::svg::Svg::new(peca_de(Pecas::Planas, self.0, p)).color(cor),
            );
        }
        vec![q.into_geometry()]
    }
}

pub fn capturadas<'a>(cor: Lado, pecas: Vec<Piece>) -> Element<'a, crate::Msg> {
    let c = Capturadas(cor, pecas);
    let largura = c.lugares().last().map_or(0.0, |(x, _)| x + ALTO - 3.0);
    Canvas::new(c).width(largura).height(ALTO).into()
}

/// Everything a drawing of the board needs.
#[derive(Debug, Clone)]
pub struct Tabuleiro {
    pub casas: Casas,
    /// Black at the bottom.
    pub virado: bool,
    pub ultimo: Option<(Square, Square)>,
    pub escolhida: Option<Square>,
    pub destinos: Vec<(Square, bool)>,
    pub xeque: Option<Square>,
    /// Pieces on their way: (from, to), `p` of the way there.
    pub desliza: Vec<(Square, Square)>,
    /// The captured piece, fading out.
    pub some: Option<(Square, Lado, Piece)>,
    pub p: f32,
    /// Whose pieces can be picked up here.
    pub mexe: Option<Lado>,
    pub letras: bool,
    /// The squares of the moves waiting for the other side to play.
    pub premoves: Vec<Square>,
    /// In a review the last move has the color of its label.
    pub realce: Option<Color>,
}

impl Tabuleiro {
    pub fn parado(pos: &Board, virado: bool, ultimo: Option<(Square, Square)>) -> Self {
        let xeque = super::regras::rei_em_xeque(pos);
        Self {
            casas: super::regras::casas(pos),
            virado,
            ultimo,
            escolhida: None,
            destinos: Vec::new(),
            xeque,
            desliza: Vec::new(),
            some: None,
            p: 1.0,
            mexe: None,
            letras: false,
            premoves: Vec::new(),
            realce: None,
        }
    }

    pub fn desenha<'a>(self, lado: f32) -> Element<'a, XadrezMsg> {
        Canvas::new(self)
            .width(Length::Fixed(lado))
            .height(Length::Fixed(lado))
            .into()
    }

    /// Column and line on the screen, from the top left.
    pub fn na_tela(virado: bool, c: Square) -> (u8, u8) {
        let (f, r) = (c.file() as u8, c.rank() as u8);
        if virado { (7 - f, r) } else { (f, 7 - r) }
    }

    pub(super) fn canto(&self, c: Square, casa: f32) -> Point {
        let (x, y) = Self::na_tela(self.virado, c);
        Point::new(f32::from(x) * casa, f32::from(y) * casa)
    }

    fn casa_em(&self, p: Point, casa: f32) -> Option<Square> {
        let (x, y) = ((p.x / casa).floor(), (p.y / casa).floor());
        if !(0.0..8.0).contains(&x) || !(0.0..8.0).contains(&y) {
            return None;
        }
        let (x, y) = (x as usize, y as usize);
        let (f, r) = if self.virado { (7 - x, y) } else { (x, 7 - y) };
        Some(Square::new(File::index(f), Rank::index(r)))
    }

    fn minha(&self, c: Square) -> bool {
        self.mexe.is_some() && self.casas[c as usize].map(|(l, _)| l) == self.mexe
    }
}

fn eh_escura(c: Square) -> bool {
    (c.file() as u8 + c.rank() as u8).is_multiple_of(2)
}

/// Glass or wood over the plain color of a square.
fn acabamento(q: &mut Frame, casas: &estilo::Casas, c: Square, cor: Color, p: Point, casa: f32) {
    match casas.acabamento {
        Acabamento::Vidro if casa >= 20.0 => {
            let luz = canvas::gradient::Linear::new(p, p + Vector::new(casa * 0.4, casa))
                .add_stop(0.0, tema::mistura(cor, Color::WHITE, 0.10))
                .add_stop(0.55, cor)
                .add_stop(1.0, tema::mistura(cor, Color::BLACK, 0.12));
            q.fill_rectangle(p, Size::new(casa, casa), luz);
            q.stroke(
                &Path::rectangle(p + Vector::new(1.0, 1.0), Size::new(casa - 2.0, casa - 2.0)),
                Stroke::default().with_width(1.5).with_color(tema::mistura(
                    cor,
                    Color::WHITE,
                    0.16,
                )),
            );
        }
        Acabamento::Madeira if casa >= 20.0 => {
            // Each square is another piece of wood, always the same one.
            let mut s = (c as u32 + 7).wrapping_mul(2_654_435_761);
            let mut sorteio = || {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                (s % 1000) as f32 / 1000.0
            };
            for i in 0..6 {
                let y = p.y + casa * (0.08 + 0.15 * i as f32 + 0.08 * sorteio());
                let onda = casa * 0.05 * (sorteio() - 0.5);
                let veio = Path::new(|b| {
                    b.move_to(Point::new(p.x, y));
                    b.bezier_curve_to(
                        Point::new(p.x + casa * 0.33, y + onda),
                        Point::new(p.x + casa * 0.66, y - onda),
                        Point::new(p.x + casa, y + onda * 0.4),
                    );
                });
                q.stroke(
                    &veio,
                    Stroke::default()
                        .with_width(casa * (0.012 + 0.03 * sorteio()))
                        .with_color(tema::mistura(cor, Color::BLACK, 0.05 + 0.08 * sorteio())),
                );
            }
        }
        _ => {}
    }
}

#[derive(Default)]
pub struct Mao {
    /// Piece held, and whether it was already the chosen one before the press.
    segura: Option<(Square, bool)>,
    /// The mouse left the square it picked up from: it is a drag, not a click.
    arrastou: bool,
}

impl canvas::Program<XadrezMsg> for Tabuleiro {
    type State = Mao;

    fn update(
        &self,
        mao: &mut Mao,
        evento: &Event,
        limites: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<XadrezMsg>> {
        self.mexe?;
        let lado = limites.width / 8.0;
        let sob = cursor
            .position_from(limites.position())
            .and_then(|p| self.casa_em(p, lado));
        match evento {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let c = sob?;
                if let Some(de) = self.escolhida
                    && self.destinos.iter().any(|(d, _)| *d == c)
                {
                    return Some(
                        Action::publish(XadrezMsg::Joga {
                            de,
                            para: c,
                            arrastou: false,
                        })
                        .and_capture(),
                    );
                }
                if self.minha(c) {
                    mao.segura = Some((c, self.escolhida == Some(c)));
                    mao.arrastou = false;
                    return Some(Action::publish(XadrezMsg::Escolhe(Some(c))).and_capture());
                }
                Some(Action::publish(XadrezMsg::Escolhe(None)).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
                if !self.premoves.is_empty() && sob.is_some() =>
            {
                Some(Action::publish(XadrezMsg::EsquecePremoves).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (de, _) = mao.segura?;
                mao.arrastou |= sob != Some(de);
                Some(Action::request_redraw())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let (de, repetida) = mao.segura.take()?;
                match sob {
                    Some(c) if self.destinos.iter().any(|(d, _)| *d == c) => Some(
                        Action::publish(XadrezMsg::Joga {
                            de,
                            para: c,
                            arrastou: true,
                        })
                        .and_capture(),
                    ),
                    // Second click on the chosen piece lets go of it.
                    Some(c) if c == de && repetida && !mao.arrastou => {
                        Some(Action::publish(XadrezMsg::Escolhe(None)))
                    }
                    _ => Some(Action::request_redraw()),
                }
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        mao: &Mao,
        renderer: &Renderer,
        _: &Theme,
        limites: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut q = Frame::new(renderer, limites.size());
        let estilo = estilo::atual();
        let casas = estilo.casas();
        let casa = limites.width / 8.0;
        let raio = (limites.width / 90.0).clamp(3.0, 6.0);
        let tam = Size::new(casa, casa);
        let rato = cursor.position_from(limites.position());
        let sob = rato.and_then(|p| self.casa_em(p, casa));

        for &c in &Square::ALL {
            let escura = eh_escura(c);
            let base = if escura { casas.escura } else { casas.clara };
            let marcada = ((estilo.ultimo || self.realce.is_some())
                && self.ultimo.is_some_and(|(a, b)| a == c || b == c))
                || self.escolhida == Some(c);
            let cor = if self.xeque == Some(c) {
                tema::mistura(base, PERIGO, 0.75)
            } else if self.premoves.contains(&c) {
                tema::mistura(base, PREMOVE, 0.55)
            } else if marcada {
                tema::mistura(base, self.realce.unwrap_or(MARCA), 0.62)
            } else {
                base
            };
            let (x, y) = Self::na_tela(self.virado, c);
            let mut r = iced::border::Radius::default();
            match (x, y) {
                (0, 0) => r = r.top_left(raio),
                (7, 0) => r = r.top_right(raio),
                (7, 7) => r = r.bottom_right(raio),
                (0, 7) => r = r.bottom_left(raio),
                _ => {}
            }
            let p = self.canto(c, casa);
            q.fill(&Path::rounded_rectangle(p, tam, r), cor);
            if r == iced::border::Radius::default() {
                acabamento(&mut q, &casas, c, cor, p, casa);
            }

            if let Some((_, toma)) = self.destinos.iter().find(|(d, _)| *d == c) {
                let meio = p + Vector::new(casa / 2.0, casa / 2.0);
                let sombra = tema::mistura(cor, Color::BLACK, 0.2);
                if sob == Some(c) {
                    q.stroke(
                        &Path::rectangle(
                            p + Vector::new(casa * 0.035, casa * 0.035),
                            Size::new(casa * 0.93, casa * 0.93),
                        ),
                        Stroke::default()
                            .with_width(casa * 0.07)
                            .with_color(tema::mistura(cor, Color::WHITE, 0.75)),
                    );
                }
                if !estilo.destinos {
                    // Only the frame under the mouse.
                } else if *toma {
                    q.stroke(
                        &Path::circle(meio, casa * 0.42),
                        Stroke::default().with_width(casa * 0.09).with_color(sombra),
                    );
                } else {
                    q.fill(&Path::circle(meio, casa * 0.155), sombra);
                }
            }

            if self.letras && estilo.coordenadas {
                let cor = if escura { casas.clara } else { casas.escura };
                let letra = |conteudo: String, em: Point, fim: bool| canvas::Text {
                    content: conteudo,
                    position: em,
                    color: cor,
                    size: (casa * 0.17).clamp(9.0, 14.0).into(),
                    font: crate::negrito(),
                    align_x: if fim {
                        iced::widget::text::Alignment::Right
                    } else {
                        iced::widget::text::Alignment::Left
                    },
                    align_y: if fim {
                        iced::alignment::Vertical::Bottom
                    } else {
                        iced::alignment::Vertical::Top
                    },
                    ..Default::default()
                };
                let folga = casa * 0.05;
                if x == 0 {
                    let n = (c.rank() as u8 + 1).to_string();
                    q.fill_text(letra(n, p + Vector::new(folga, folga * 0.5), false));
                }
                if y == 7 {
                    let l = char::from(b'a' + c.file() as u8).to_string();
                    q.fill_text(letra(l, p + Vector::new(casa - folga, casa), true));
                }
            }
        }

        let desenha = |q: &mut Frame, em: Point, lado: f32, cor: Lado, p: Piece, opaco: f32| {
            q.draw_svg(
                Rectangle::new(em, Size::new(lado, lado)),
                iced::advanced::svg::Svg::new(peca(cor, p)).opacity(opaco),
            );
        };
        if let Some((c, cor, p)) = self.some
            && self.p < 1.0
        {
            desenha(&mut q, self.canto(c, casa), casa, cor, p, 1.0 - self.p);
        }
        let na_mao = mao.segura.filter(|_| mao.arrastou).map(|(c, _)| c);
        let mut por_ultimo = Vec::new();
        for &c in &Square::ALL {
            let Some((cor, p)) = self.casas[c as usize] else {
                continue;
            };
            let fica = self.canto(c, casa);
            if na_mao == Some(c)
                && let Some(r) = rato
            {
                // In the hand it is a little bigger and over everything.
                let l = casa * 1.12;
                por_ultimo.push((r - Vector::new(l / 2.0, l / 2.0), l, cor, p));
            } else if let Some((de, _)) = self.desliza.iter().find(|(_, para)| *para == c)
                && self.p < 1.0
            {
                let de = self.canto(*de, casa);
                por_ultimo.push((de + (fica - de) * self.p, casa, cor, p));
            } else {
                desenha(&mut q, fica, casa, cor, p, 1.0);
            }
        }
        for (em, l, cor, p) in por_ultimo {
            desenha(&mut q, em, l, cor, p, 1.0);
        }
        vec![q.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        mao: &Mao,
        limites: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if mao.segura.is_some() {
            return mouse::Interaction::Grabbing;
        }
        let sob = cursor
            .position_in(limites)
            .and_then(|p| self.casa_em(p, limites.width / 8.0));
        match sob {
            Some(c) if self.destinos.iter().any(|(d, _)| *d == c) => mouse::Interaction::Pointer,
            Some(c) if self.minha(c) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_square_and_the_place_where_it_is_drawn_agree() {
        for virado in [false, true] {
            let t = Tabuleiro::parado(&Board::default(), virado, None);
            for &c in &Square::ALL {
                let meio = t.canto(c, 50.0) + Vector::new(25.0, 25.0);
                assert_eq!(t.casa_em(meio, 50.0), Some(c));
            }
            assert_eq!(t.casa_em(Point::new(-1.0, 10.0), 50.0), None);
            assert_eq!(t.casa_em(Point::new(10.0, 400.0), 50.0), None);
        }
        // White at the bottom: a1 is a dark square, down on the left.
        assert_eq!(Tabuleiro::na_tela(false, Square::A1), (0, 7));
        assert!(eh_escura(Square::A1));
        assert!(!eh_escura(Square::D1));
    }
}
