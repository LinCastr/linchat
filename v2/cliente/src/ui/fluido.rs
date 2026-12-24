//! Motion for the whole interface. iced repaints a button from one state to
//! the other in a single frame; `button` here is a drop-in replacement that
//! eases between them, and `cresce` scales a popup or window in when it opens.

use std::time::{Duration, Instant};

use crate::anim;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{self, Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay};
use iced::{
    Background, Border, Color, Element, Event, Length, Padding, Point, Rectangle, Shadow, Size,
    Theme, Transformation, Vector, window,
};

use button::{Status, Style};

/// Same path as `iced::widget::button`, so styles keep using `button::Style`.
pub mod button {
    pub use iced::widget::button::{Status, Style};
}

/// Scrollable area with the thin scrollbar of the app.
pub fn scrollable<'a, M: 'a>(
    conteudo: impl Into<Element<'a, M>>,
) -> iced::widget::Scrollable<'a, M> {
    use iced::widget::scrollable::{Direction, Scrollbar};
    iced::widget::scrollable(conteudo)
        .direction(Direction::Vertical(
            Scrollbar::new().width(6).scroller_width(6).margin(2),
        ))
        .style(crate::tema::rolagem)
}

/// Reacting fast and letting go slowly is what makes the hover feel soft.
const ENTRA: Duration = Duration::from_millis(90);
const SAI: Duration = Duration::from_millis(190);

/// How much of each status is showing: active, hovered, pressed, disabled.
type Pesos = [f32; 4];

fn so(status: Status) -> Pesos {
    let mut p = [0.0; 4];
    p[match status {
        Status::Active => 0,
        Status::Hovered => 1,
        Status::Pressed => 2,
        Status::Disabled => 3,
    }] = 1.0;
    p
}

struct Estado {
    apertado: bool,
    status: Option<Status>,
    de: Pesos,
    desde: Instant,
}

impl Estado {
    fn duracao(&self) -> Duration {
        match self.status {
            Some(Status::Hovered | Status::Pressed) => ENTRA,
            _ => SAI,
        }
    }

    fn pesos(&self, agora: Instant) -> Pesos {
        let alvo = so(self.status.unwrap_or(Status::Active));
        if crate::desempenho::reduz_animacoes() {
            return alvo;
        }
        let x = (agora.saturating_duration_since(self.desde).as_secs_f32()
            / self.duracao().as_secs_f32())
        .min(1.0);
        let t = 1.0 - (1.0 - x) * (1.0 - x);
        std::array::from_fn(|i| self.de[i] + (alvo[i] - self.de[i]) * t)
    }
}

fn mistura_estilos(estilo: impl Fn(Status) -> Style, pesos: Pesos, forte: Status) -> Style {
    // Shape (radius, snap, gradients) comes from the state we are heading to.
    let mut fim = estilo(forte);
    if pesos.iter().any(|p| *p > 0.999) {
        return fim;
    }
    let mut fundo = [0.0f32; 4];
    let mut texto = [0.0f32; 4];
    let mut contorno = [0.0f32; 4];
    let mut sombra = [0.0f32; 4];
    let (mut largura, mut desfoque) = (0.0, 0.0);
    let soma = |acc: &mut [f32; 4], c: Color, p: f32| {
        acc[0] += c.r * c.a * p;
        acc[1] += c.g * c.a * p;
        acc[2] += c.b * c.a * p;
        acc[3] += c.a * p;
    };
    for (status, p) in [
        Status::Active,
        Status::Hovered,
        Status::Pressed,
        Status::Disabled,
    ]
    .into_iter()
    .zip(pesos)
    {
        if p <= 0.0 {
            continue;
        }
        let e = estilo(status);
        match e.background {
            Some(Background::Color(c)) => soma(&mut fundo, c, p),
            Some(Background::Gradient(_)) => return fim,
            None => {}
        }
        soma(&mut texto, e.text_color, p);
        soma(
            &mut contorno,
            if e.border.width > 0.0 {
                e.border.color
            } else {
                Color::TRANSPARENT
            },
            p,
        );
        soma(&mut sombra, e.shadow.color, p);
        largura += e.border.width * p;
        desfoque += e.shadow.blur_radius * p;
    }
    let cor = |a: [f32; 4]| {
        if a[3] <= 0.001 {
            Color::TRANSPARENT
        } else {
            Color::from_rgba(a[0] / a[3], a[1] / a[3], a[2] / a[3], a[3].min(1.0))
        }
    };
    fim.background = (fundo[3] > 0.001).then(|| Background::Color(cor(fundo)));
    fim.text_color = cor(texto);
    fim.border = Border {
        color: cor(contorno),
        width: largura,
        ..fim.border
    };
    fim.shadow = Shadow {
        color: cor(sombra),
        blur_radius: desfoque,
        ..fim.shadow
    };
    fim
}

type Estilo<'a> = Box<dyn Fn(&Theme, Status) -> Style + 'a>;

pub struct Botao<'a, M> {
    conteudo: Element<'a, M>,
    ao_clicar: Option<M>,
    largura: Length,
    altura: Length,
    folga: Padding,
    estilo: Estilo<'a>,
}

pub fn button<'a, M>(conteudo: impl Into<Element<'a, M>>) -> Botao<'a, M> {
    let conteudo = conteudo.into();
    let t = conteudo.as_widget().size_hint();
    Botao {
        conteudo,
        ao_clicar: None,
        largura: t.width.fluid(),
        altura: t.height.fluid(),
        folga: iced::widget::button::DEFAULT_PADDING,
        estilo: Box::new(iced::widget::button::primary),
    }
}

impl<'a, M> Botao<'a, M> {
    pub fn width(mut self, l: impl Into<Length>) -> Self {
        self.largura = l.into();
        self
    }

    pub fn height(mut self, a: impl Into<Length>) -> Self {
        self.altura = a.into();
        self
    }

    pub fn padding(mut self, p: impl Into<Padding>) -> Self {
        self.folga = p.into();
        self
    }

    pub fn style(mut self, e: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.estilo = Box::new(e);
        self
    }

    pub fn on_press(mut self, m: M) -> Self {
        self.ao_clicar = Some(m);
        self
    }

    pub fn on_press_maybe(mut self, m: Option<M>) -> Self {
        self.ao_clicar = m;
        self
    }
}

impl<M: Clone> Widget<M, Theme, iced::Renderer> for Botao<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Estado>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Estado {
            apertado: false,
            status: None,
            de: so(Status::Active),
            desde: Instant::now(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.conteudo)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.conteudo));
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.largura, self.altura)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::padded(limits, self.largura, self.altura, self.folga, |l| {
            self.conteudo
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, l)
        })
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        op: &mut dyn Operation,
    ) {
        op.container(None, layout.bounds());
        op.traverse(&mut |op| {
            if let Some(filho) = layout.children().next() {
                self.conteudo
                    .as_widget_mut()
                    .operate(&mut tree.children[0], filho, renderer, op);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Some(filho) = layout.children().next() {
            self.conteudo.as_widget_mut().update(
                &mut tree.children[0],
                event,
                filho,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
        if shell.is_event_captured() {
            return;
        }
        let em_cima = cursor.is_over(layout.bounds());
        let estado = tree.state.downcast_mut::<Estado>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if self.ao_clicar.is_some() && em_cima =>
            {
                estado.apertado = true;
                if let Some(p) = cursor.position() {
                    marca_ancora(layout.bounds(), p);
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if estado.apertado => {
                estado.apertado = false;
                if let Some(m) = self.ao_clicar.as_ref().filter(|_| em_cima) {
                    shell.publish(m.clone());
                }
                shell.capture_event();
            }
            _ => {}
        }
        let status = match (&self.ao_clicar, em_cima) {
            (None, _) => Status::Disabled,
            (_, false) => Status::Active,
            (_, true) if estado.apertado => Status::Pressed,
            _ => Status::Hovered,
        };
        let agora = Instant::now();
        if estado.status != Some(status) {
            // A button that has just appeared starts in its state, no fade.
            estado.de = if estado.status.is_some() {
                estado.pesos(agora)
            } else {
                so(status)
            };
            estado.status = Some(status);
            estado.desde = agora;
            shell.request_redraw();
        } else if matches!(event, Event::Window(window::Event::RedrawRequested(_)))
            && estado.de != so(status)
        {
            if agora.saturating_duration_since(estado.desde) < estado.duracao()
                && !crate::desempenho::reduz_animacoes()
            {
                shell.request_redraw();
            } else {
                estado.de = so(status);
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let estado = tree.state.downcast_ref::<Estado>();
        let e = mistura_estilos(
            |s| (self.estilo)(theme, s),
            estado.pesos(Instant::now()),
            estado.status.unwrap_or(Status::Active),
        );
        if e.background.is_some() || e.border.width > 0.0 || e.shadow.color.a > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: e.border,
                    shadow: e.shadow,
                    snap: e.snap,
                },
                e.background
                    .unwrap_or(Background::Color(Color::TRANSPARENT)),
            );
        }
        if let Some(filho) = layout.children().next() {
            self.conteudo.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                &renderer::Style {
                    text_color: e.text_color,
                },
                filho,
                cursor,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.ao_clicar.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, iced::Renderer>> {
        self.conteudo.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next()?,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: Clone + 'a> From<Botao<'a, M>> for Element<'a, M> {
    fn from(b: Botao<'a, M>) -> Self {
        Element::new(b)
    }
}

/// Three dots that breathe one after the other: somebody is typing.
struct Pontinhos {
    altura: f32,
    cor: Color,
}

pub fn pontinhos<'a, M: 'a>(altura: f32, cor: Color) -> Element<'a, M> {
    Element::new(Pontinhos { altura, cor })
}

/// How lit dot `i` is (0..1) `t` seconds into the loop.
fn brilho_do_ponto(t: f32, i: usize) -> f32 {
    let fase = (t / 1.2 - i as f32 * 0.17).rem_euclid(1.0);
    if fase < 0.5 {
        (fase * std::f32::consts::TAU).sin()
    } else {
        0.0
    }
}

impl<M> Widget<M, Theme, iced::Renderer> for Pontinhos {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &iced::Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.altura * 4.2, self.altura))
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(agora)) = event
            && !crate::desempenho::reduz_animacoes()
        {
            shell.request_redraw_at(*agora + std::time::Duration::from_millis(33));
        }
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut iced::Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        static INICIO: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
        let t = INICIO.elapsed().as_secs_f32();
        let b = layout.bounds();
        for i in 0..3 {
            let k = if crate::desempenho::reduz_animacoes() {
                1.0
            } else {
                brilho_do_ponto(t, i)
            };
            let d = self.altura * (0.75 + 0.25 * k);
            let x = b.x + self.altura * (0.5 + 1.6 * i as f32);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(
                        Point::new(x - d / 2.0, b.center_y() - d / 2.0),
                        Size::new(d, d),
                    ),
                    border: iced::border::rounded(d / 2.0),
                    ..Default::default()
                },
                Color {
                    a: 0.45 + 0.55 * k,
                    ..self.cor
                },
            );
        }
    }
}

/// The child glides to its new place when the layout moves it, instead of
/// jumping. Position and size are remembered by `id`, not by the tree, so it
/// may even change rows.
struct Viaja<'a, M> {
    conteudo: Element<'a, M>,
    id: String,
    modo: Modo,
}

#[derive(Clone, Copy, PartialEq)]
enum Modo {
    /// Only the place moves.
    Desliza,
    /// Also grows from the middle when it appears, and scales when resized.
    Cresce,
    /// Stays put but is pushed by what is added at its end.
    Empurra,
}

/// For rows of a list: only the place moves.
pub fn viaja<'a, M: 'a>(id: String, conteudo: impl Into<Element<'a, M>>) -> Element<'a, M> {
    anim::viaja(&id);
    Element::new(Viaja {
        conteudo: conteudo.into(),
        id,
        modo: Modo::Desliza,
    })
}

/// For the messages of a chat: when one arrives the others are pushed up.
pub fn empurra<'a, M: 'a>(id: String, conteudo: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Viaja {
        conteudo: conteudo.into(),
        id,
        modo: Modo::Empurra,
    })
}

/// For tiles: moves, scales and pops in.
pub fn viaja_e_cresce<'a, M: 'a>(
    id: String,
    conteudo: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    anim::viaja(&id);
    Element::new(Viaja {
        conteudo: conteudo.into(),
        id,
        modo: Modo::Cresce,
    })
}

impl<M> Widget<M, Theme, iced::Renderer> for Viaja<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.conteudo.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.conteudo.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.conteudo.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.conteudo.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.conteudo.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.conteudo.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.conteudo.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        op: &mut dyn widget::Operation,
    ) {
        self.conteudo
            .as_widget_mut()
            .operate(tree, layout, renderer, op);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(_)) = event
            && match self.modo {
                Modo::Empurra => anim::empurrao(&self.id, layout.bounds().height) > 0.0,
                _ => anim::viagem(&self.id, layout.bounds()).2,
            }
        {
            shell.request_redraw();
        }
        self.conteudo.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let b = layout.bounds();
        let desenha = |renderer: &mut iced::Renderer, viewport: &Rectangle| {
            self.conteudo
                .as_widget()
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        };
        if self.modo == Modo::Empurra {
            let y = anim::empurrao(&self.id, b.height);
            if y < 0.5 {
                return desenha(renderer, viewport);
            }
            let visivel = Rectangle {
                y: viewport.y - y,
                ..*viewport
            };
            return renderer
                .with_transformation(Transformation::translate(0.0, y), |r| desenha(r, &visivel));
        }
        let (aqui, nasceu, andando) = anim::viagem(&self.id, b);
        if !andando || b.width <= 0.0 {
            return desenha(renderer, viewport);
        }
        let k = if self.modo == Modo::Cresce {
            aqui.width / b.width * (0.7 + 0.3 * nasceu)
        } else {
            1.0
        };
        // Same middle as the place it is passing through (tiles), or same
        // corner (rows).
        let t = if self.modo == Modo::Cresce {
            Transformation::translate(aqui.center_x(), aqui.center_y())
                * Transformation::scale(k)
                * Transformation::translate(-b.center_x(), -b.center_y())
        } else {
            Transformation::translate(aqui.x - b.x, aqui.y - b.y)
        };
        // What shows, seen from inside the moved picture: without it the child
        // would be drawn over what is around the list.
        let origem = t.translation();
        let visivel = Rectangle {
            x: (viewport.x - origem.x) / k,
            y: (viewport.y - origem.y) / k,
            width: viewport.width / k,
            height: viewport.height / k,
        };
        renderer.with_transformation(t, |r| desenha(r, &visivel));
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.conteudo
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, iced::Renderer>> {
        self.conteudo
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

/// Draws the child scaled around a point of itself (0..1 on each axis) and
/// moved. The layout and the clicks stay put: only the picture changes.
struct Cresce<'a, M> {
    conteudo: Element<'a, M>,
    escala: f32,
    ancora: (f32, f32),
    desvio: Vector,
}

pub fn desloca<'a, M: 'a>(conteudo: impl Into<Element<'a, M>>, desvio: Vector) -> Element<'a, M> {
    Element::new(Cresce {
        conteudo: conteudo.into(),
        escala: 1.0,
        ancora: (0.0, 0.0),
        desvio,
    })
}

pub fn cresce<'a, M: 'a>(
    conteudo: impl Into<Element<'a, M>>,
    escala: f32,
    ancora: (f32, f32),
) -> Element<'a, M> {
    Element::new(Cresce {
        conteudo: conteudo.into(),
        escala,
        ancora,
        desvio: Vector::ZERO,
    })
}

impl<M> Widget<M, Theme, iced::Renderer> for Cresce<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.conteudo.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.conteudo.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.conteudo.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.conteudo.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.conteudo.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.conteudo.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.conteudo.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        op: &mut dyn widget::Operation,
    ) {
        self.conteudo
            .as_widget_mut()
            .operate(tree, layout, renderer, op);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.conteudo.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let filho = self.conteudo.as_widget();
        if (self.escala - 1.0).abs() < 0.001 && self.desvio == Vector::ZERO {
            filho.draw(tree, renderer, theme, style, layout, cursor, viewport);
            return;
        }
        let b = layout.bounds();
        let p = Point::new(
            b.x + b.width * self.ancora.0,
            b.y + b.height * self.ancora.1,
        );
        let em_volta =
            Transformation::translate(p.x * (1.0 - self.escala), p.y * (1.0 - self.escala))
                * Transformation::scale(self.escala);
        renderer.with_transformation(em_volta, |r| {
            filho.draw(tree, r, theme, style, layout, cursor, viewport);
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.conteudo
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, iced::Renderer>> {
        self.conteudo
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

/// On/off switch whose knob slides and whose track changes color on the way.
struct Interruptor<M> {
    ligado: bool,
    msg: M,
}

const TRILHO: Size = Size::new(40.0, 24.0);
const DESLIZE: Duration = Duration::from_millis(160);

struct EstadoInterruptor {
    ligado: bool,
    /// When it last changed; `None` before the first change.
    desde: Option<Instant>,
}

pub fn interruptor<'a, M: Clone + 'a>(ligado: bool, msg: M) -> Element<'a, M> {
    Element::new(Interruptor { ligado, msg })
}

impl EstadoInterruptor {
    /// 0 = off … 1 = on.
    fn posicao(&self, agora: Instant) -> f32 {
        let p = match self.desde {
            Some(t) if !crate::desempenho::reduz_animacoes() => {
                (agora.saturating_duration_since(t).as_secs_f32() / DESLIZE.as_secs_f32()).min(1.0)
            }
            _ => 1.0,
        };
        let p = 1.0 - (1.0 - p).powi(3);
        if self.ligado { p } else { 1.0 - p }
    }
}

impl<M: Clone> Widget<M, Theme, iced::Renderer> for Interruptor<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<EstadoInterruptor>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(EstadoInterruptor {
            ligado: self.ligado,
            desde: None,
        })
    }

    fn diff(&self, tree: &mut Tree) {
        let e = tree.state.downcast_mut::<EstadoInterruptor>();
        if e.ligado != self.ligado {
            e.ligado = self.ligado;
            e.desde = Some(Instant::now());
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &iced::Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(TRILHO)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(layout.bounds()) =>
            {
                shell.publish(self.msg.clone());
                shell.capture_event();
            }
            Event::Window(window::Event::RedrawRequested(agora)) => {
                let e = tree.state.downcast_ref::<EstadoInterruptor>();
                if e.desde
                    .is_some_and(|t| agora.saturating_duration_since(t) < DESLIZE)
                {
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let c = crate::tema::cores();
        let t = tree
            .state
            .downcast_ref::<EstadoInterruptor>()
            .posicao(Instant::now());
        let b = layout.bounds();
        renderer.fill_quad(
            renderer::Quad {
                bounds: b,
                border: iced::border::rounded(b.height / 2.0),
                ..Default::default()
            },
            Background::Color(crate::tema::mistura(
                crate::tema::mistura(c.forte, c.texto, 0.12),
                c.destaque,
                t,
            )),
        );
        let lado = b.height - 6.0;
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: b.x + 3.0 + (b.width - lado - 6.0) * t,
                    y: b.y + 3.0,
                    width: lado,
                    height: lado,
                },
                border: iced::border::rounded(lado / 2.0),
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.25),
                    offset: Vector::new(0.0, 1.0),
                    blur_radius: 3.0,
                },
                ..Default::default()
            },
            Background::Color(Color::WHITE),
        );
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

thread_local! {
    /// What was last pressed, relative to the mouse: inside a scrolled list the
    /// widget does not know where it is on the window, but the app knows where
    /// the mouse is.
    static ANCORA: std::cell::Cell<Option<(Instant, Rectangle)>> = const { std::cell::Cell::new(None) };
}

pub fn marca_ancora(alvo: Rectangle, mouse: Point) {
    ANCORA.set(Some((Instant::now(), alvo - (mouse - Point::ORIGIN))));
}

/// Where the widget just pressed is on the window; a small box around the mouse
/// when it was not a button.
pub fn ancora(mouse: Point) -> Rectangle {
    match ANCORA.take() {
        // Older than that, it was the press of something else.
        Some((quando, r)) if quando.elapsed().as_secs() < 2 => r + (mouse - Point::ORIGIN),
        _ => Rectangle::new(
            Point::new(mouse.x - 8.0, mouse.y - 20.0),
            Size::new(16.0, 40.0),
        ),
    }
}

/// Puts a popup beside `alvo`, tops aligned, measuring it first: it goes to the
/// left when there is no room on the right and never leaves the window.
struct AoLado<'a, M> {
    conteudo: Element<'a, M>,
    alvo: Rectangle,
}

const FOLGA: f32 = 12.0;

pub fn ao_lado<'a, M: 'a>(conteudo: impl Into<Element<'a, M>>, alvo: Rectangle) -> Element<'a, M> {
    Element::new(AoLado {
        conteudo: conteudo.into(),
        alvo,
    })
}

fn lugar(alvo: Rectangle, popup: Size, janela: Size) -> Point {
    let direita = alvo.x + alvo.width + FOLGA;
    let x = if direita + popup.width + FOLGA <= janela.width {
        direita
    } else {
        alvo.x - FOLGA - popup.width
    };
    Point::new(
        x.min(janela.width - popup.width - FOLGA).max(FOLGA),
        alvo.y.min(janela.height - popup.height - FOLGA).max(FOLGA),
    )
}

impl<M> Widget<M, Theme, iced::Renderer> for AoLado<'_, M> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.conteudo)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.conteudo));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let janela = limits.max();
        let dentro = layout::Limits::new(
            Size::ZERO,
            Size::new(janela.width - FOLGA * 2.0, janela.height - FOLGA * 2.0),
        );
        let filho = self
            .conteudo
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &dentro);
        let onde = lugar(self.alvo, filho.size(), janela);
        layout::Node::with_children(janela, vec![filho.move_to(onde)])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        op: &mut dyn widget::Operation,
    ) {
        if let Some(l) = layout.children().next() {
            self.conteudo
                .as_widget_mut()
                .operate(&mut tree.children[0], l, renderer, op);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Some(l) = layout.children().next() {
            self.conteudo.as_widget_mut().update(
                &mut tree.children[0],
                event,
                l,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(l) = layout.children().next() {
            self.conteudo.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                l,
                cursor,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        layout.children().next().map_or_else(Default::default, |l| {
            self.conteudo.as_widget().mouse_interaction(
                &tree.children[0],
                l,
                cursor,
                viewport,
                renderer,
            )
        })
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, iced::Renderer>> {
        self.conteudo.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next()?,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn halfway_between_no_background_and_a_color_is_half_transparent() {
        let estilo = |s: Status| Style {
            background: (s == Status::Hovered).then_some(Background::Color(Color::WHITE)),
            text_color: Color::WHITE,
            ..Default::default()
        };
        let e = mistura_estilos(estilo, [0.5, 0.5, 0.0, 0.0], Status::Hovered);
        // White at half alpha, never grey: the fade must not darken on the way.
        assert_eq!(
            e.background,
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.5)))
        );
        assert_eq!(e.text_color, Color::WHITE);
    }

    #[test]
    fn leaving_midway_starts_from_what_is_on_screen() {
        let mut e = Estado {
            apertado: false,
            status: Some(Status::Hovered),
            de: so(Status::Active),
            desde: Instant::now() - ENTRA / 2,
        };
        let meio = e.pesos(Instant::now());
        assert!(meio[1] > 0.5 && meio[1] < 1.0);
        e.de = meio;
        e.status = Some(Status::Active);
        e.desde = Instant::now();
        assert!((e.pesos(e.desde)[1] - meio[1]).abs() < 1e-3);
    }

    #[test]
    fn popup_flips_and_stays_inside_the_window() {
        let janela = Size::new(1280.0, 720.0);
        let popup = Size::new(300.0, 500.0);
        let alvo = |x, y| Rectangle::new(Point::new(x, y), Size::new(40.0, 40.0));
        assert_eq!(
            lugar(alvo(200.0, 100.0), popup, janela),
            Point::new(252.0, 100.0)
        );
        // No room on the right: goes to the left; too low: goes up.
        assert_eq!(
            lugar(alvo(1100.0, 600.0), popup, janela),
            Point::new(788.0, 208.0)
        );
        // Taller than the window: the top wins.
        assert_eq!(
            lugar(alvo(5.0, 5.0), Size::new(300.0, 900.0), janela).y,
            FOLGA
        );
    }
}
