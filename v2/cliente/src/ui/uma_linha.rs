//! Text in a single line, cut with "…" when it does not fit (iced 0.14 only
//! clips it). Drop-in for `text(..).wrapping(Wrapping::None)`.

use iced::advanced::text::{Paragraph as _, Renderer as _, Text};
use iced::advanced::widget::{self, Tree};
use iced::advanced::{Layout, Widget, layout, mouse, renderer, text};
use iced::widget::text::Style;
use iced::{Color, Element, Font, Length, Rectangle, Size, Theme};

type Paragrafo = <iced::Renderer as text::Renderer>::Paragraph;

pub struct UmaLinha<'a> {
    texto: String,
    tamanho: f32,
    fonte: Option<Font>,
    largura: Length,
    estilo: Box<dyn Fn(&Theme) -> Style + 'a>,
}

pub fn uma_linha<'a>(texto: impl Into<String>) -> UmaLinha<'a> {
    let mut texto = texto.into();
    if texto.contains(['\n', '\r']) {
        texto = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    UmaLinha {
        texto,
        tamanho: 16.0,
        fonte: None,
        largura: Length::Shrink,
        estilo: Box::new(|_| Style::default()),
    }
}

impl<'a> UmaLinha<'a> {
    pub fn size(mut self, t: impl Into<iced::Pixels>) -> Self {
        self.tamanho = t.into().0;
        self
    }

    pub fn font(mut self, f: Font) -> Self {
        self.fonte = Some(f);
        self
    }

    pub fn width(mut self, l: impl Into<Length>) -> Self {
        self.largura = l.into();
        self
    }

    pub fn style(mut self, e: impl Fn(&Theme) -> Style + 'a) -> Self {
        self.estilo = Box::new(e);
        self
    }

    pub fn color(self, c: Color) -> Self {
        self.style(move |_| Style { color: Some(c) })
    }
}

#[derive(Default)]
struct Estado {
    /// What `linha` was made from: text, size, font and room.
    chave: Option<(String, f32, Font, f32)>,
    linha: Paragrafo,
}

/// The longest start of `texto` that fits in `cabe` with "…" after it.
/// `mede` gives the width of a text.
fn corta(texto: &str, cabe: f32, mede: impl Fn(&str) -> f32) -> String {
    if mede(texto) <= cabe {
        return texto.to_string();
    }
    let cortes: Vec<usize> = texto.char_indices().map(|(i, _)| i).collect();
    let com_pontos = |i: usize| format!("{}…", texto[..cortes[i]].trim_end());
    // `cortes[0]` is 0: nothing but the dots is always accepted.
    let (mut bom, mut ruim) = (0, cortes.len());
    while ruim - bom > 1 {
        let meio = (bom + ruim) / 2;
        if mede(&com_pontos(meio)) <= cabe {
            bom = meio;
        } else {
            ruim = meio;
        }
    }
    com_pontos(bom)
}

impl Widget<crate::Msg, Theme, iced::Renderer> for UmaLinha<'_> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<Estado>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(Estado::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.largura, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let est = tree.state.downcast_mut::<Estado>();
        let fonte = self.fonte.unwrap_or_else(|| renderer.default_font());
        let cabe = limits.width(self.largura).max().width;
        let chave = (self.texto.clone(), self.tamanho, fonte, cabe);
        if est.chave.as_ref() != Some(&chave) {
            let monta = |t: &str| {
                Paragrafo::with_text(Text {
                    content: t,
                    bounds: Size::INFINITE,
                    size: self.tamanho.into(),
                    line_height: Default::default(),
                    font: fonte,
                    align_x: Default::default(),
                    align_y: iced::alignment::Vertical::Top,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                })
            };
            // Half a pixel of slack: the room often is this very width, rounded.
            est.linha = monta(&corta(&self.texto, cabe + 0.5, |t| monta(t).min_width()));
            est.chave = Some(chave);
        }
        layout::Node::new(limits.width(self.largura).resolve(
            self.largura,
            Length::Shrink,
            est.linha.min_bounds(),
        ))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        renderer.fill_paragraph(
            &tree.state.downcast_ref::<Estado>().linha,
            layout.bounds().position(),
            (self.estilo)(theme).color.unwrap_or(style.text_color),
            *viewport,
        );
    }
}

impl<'a> From<UmaLinha<'a>> for Element<'a, crate::Msg> {
    fn from(l: UmaLinha<'a>) -> Self {
        Element::new(l)
    }
}

#[cfg(test)]
mod tests {
    use super::corta;

    #[test]
    fn corta_no_que_cabe() {
        // One unit per character.
        let mede = |t: &str| t.chars().count() as f32;
        assert_eq!(corta("abcdef", 6.0, mede), "abcdef");
        assert_eq!(corta("abcdef", 5.0, mede), "abcd…");
        assert_eq!(corta("ação é", 5.0, mede), "ação…");
        assert_eq!(corta("abcdef", 0.0, mede), "…");
        assert_eq!(corta("", 0.0, mede), "");
    }
}
