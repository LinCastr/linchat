//! Hover of an element, kept in `anim` under an id. `mouse_area` keeps "the
//! mouse is over me" in the widget tree: when a window opens the tree is
//! rebuilt, the exit is never sent and the element stays lit. Here a rebuilt
//! widget compares itself with `anim` once and puts it right.

use crate::{Msg, anim};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Theme, Vector};

struct Paira<'a> {
    id: String,
    conteudo: Element<'a, Msg>,
}

/// Is the mouse over it? `None` until the first event.
struct Estado(Option<bool>);

pub fn paira<'a>(id: impl Into<String>, conteudo: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    Element::new(Paira {
        id: id.into(),
        conteudo: conteudo.into(),
    })
}

/// What to tell `anim`, if anything.
fn muda(antes: Option<bool>, agora: bool, no_anim: impl Fn() -> bool) -> bool {
    agora != antes.unwrap_or_else(no_anim)
}

impl Widget<Msg, Theme, iced::Renderer> for Paira<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Estado>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Estado(None))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.conteudo)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.conteudo));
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
        self.conteudo
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.conteudo
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        self.conteudo.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let est = tree.state.downcast_mut::<Estado>();
        let agora = cursor.is_over(layout.bounds());
        if muda(est.0, agora, || anim::dentro(&self.id)) {
            shell.publish(Msg::Hover(self.id.clone(), agora));
        }
        est.0 = Some(agora);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.conteudo.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        self.conteudo.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Msg, Theme, iced::Renderer>> {
        self.conteudo.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::muda;

    #[test]
    fn rebuilt_widget_puts_a_stuck_hover_right() {
        // Rebuilt with the mouse elsewhere, `anim` still says it is over.
        assert!(muda(None, false, || true));
        assert!(!muda(None, false, || false));
        assert!(muda(None, true, || false));
        assert!(muda(Some(true), false, || true));
        assert!(!muda(Some(true), true, || false));
    }
}
