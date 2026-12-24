//! Texto de mensagem que dá para selecionar e copiar (Ctrl+C), como no
//! Discord. O iced não tem texto selecionável: é um `text_editor` só de
//! leitura (as ações de edição são descartadas em `SalaAberta`), com links e
//! emoji realçados por um `Highlighter` próprio e sem roubar a roda do mouse
//! da rolagem do chat (`SemRolagem`).

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self as atext, Paragraph as _, Renderer as _};
use iced::advanced::widget::{self, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay};
use iced::widget::text_editor::{self, Content};
use iced::{Color, Element, Event, Font, Length, Rectangle, Size, Theme, Vector};

use crate::ui::chat::{SegmentoTexto, separa_links};
use crate::ui::marcacao::{self, Estilo, Marcas};
use crate::ui::mencao::{Nomes, mencoes};
use crate::{Msg, tema};

/// Um trecho de texto de mensagem já pronto para seleção.
pub struct TextoSelecionavel {
    pub texto: String,
    pub conteudo: Content,
    marcas: Arc<Marcas>,
    /// Spoilers already opened, by where they start.
    pub revelados: HashSet<usize>,
}

impl TextoSelecionavel {
    pub fn novo(bloco: &marcacao::Bloco) -> Self {
        Self {
            texto: bloco.texto.clone(),
            conteudo: Content::with_text(&bloco.texto),
            marcas: Arc::new(bloco.marcas.clone()),
            revelados: HashSet::new(),
        }
    }

    /// Link sob o cursor (depois de um clique sem seleção).
    pub fn link_no_cursor(&self) -> Option<String> {
        let c = self.conteudo.cursor();
        if c.selection.is_some_and(|s| s != c.position) {
            return None;
        }
        let linha = self.conteudo.line(c.position.line)?;
        links_da_linha(&linha.text)
            .into_iter()
            .find(|(r, _)| r.contains(&c.position.column))
            .map(|(_, url)| url)
    }
}

fn links_da_linha(linha: &str) -> Vec<(Range<usize>, String)> {
    trechos(linha, &Nomes::default())
        .into_iter()
        .filter(|(_, t)| *t == Realce::Link)
        .map(|(r, _)| (r.clone(), linha[r].to_string()))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Realce {
    Nada,
    Link,
    Emoji,
    /// Index in the list of names.
    Mencao(usize),
}

/// The text cut in links, mentions, emoji and the rest, in order. The painted
/// colors and the copy used to find what is under the mouse both come from it.
fn trechos(texto: &str, nomes: &Nomes) -> Vec<(Range<usize>, Realce)> {
    let base = texto.as_ptr() as usize;
    let onde = |s: &str| {
        let ini = s.as_ptr() as usize - base;
        ini..ini + s.len()
    };
    let mut v = Vec::new();
    let com_emoji = |v: &mut Vec<_>, t: &str| {
        for (e, pedaco) in tema::trechos_de_emoji(t) {
            v.push((onde(pedaco), if e { Realce::Emoji } else { Realce::Nada }));
        }
    };
    for seg in separa_links(texto) {
        match seg {
            SegmentoTexto::Link(u) => v.push((onde(u), Realce::Link)),
            SegmentoTexto::Texto(t) => {
                let mut fim = 0;
                for (r, k) in mencoes(t, nomes) {
                    com_emoji(&mut v, &t[fim..r.start]);
                    v.push((onde(&t[r.clone()]), Realce::Mencao(k)));
                    fim = r.end;
                }
                com_emoji(&mut v, &t[fim..]);
            }
        }
    }
    v
}

/// `trechos`, cut again where a style of the message starts or ends. Inside
/// `code` nothing is a link or a mention.
fn pedacos(
    texto: &str,
    nomes: &Nomes,
    marcas: &[(Range<usize>, Estilo)],
) -> Vec<(Range<usize>, Realce, Estilo)> {
    let mut v = Vec::new();
    let mut m = marcas.iter().peekable();
    for (r, realce) in trechos(texto, nomes) {
        let mut ini = r.start;
        while ini < r.end {
            while m.next_if(|(q, _)| q.end <= ini).is_some() {}
            let (fim, estilo) = match m.peek() {
                Some((q, e)) if q.start <= ini => (q.end, *e),
                Some((q, _)) => (q.start, 0),
                None => (r.end, 0),
            };
            let fim = fim.min(r.end);
            let realce = match realce {
                Realce::Link | Realce::Mencao(_) if estilo & marcacao::CODIGO != 0 => Realce::Nada,
                x => x,
            };
            v.push((ini..fim, realce, estilo));
            ini = fim;
        }
    }
    v
}

/// What the painter of the text needs to know.
#[derive(Clone, PartialEq, Default)]
pub struct Realces {
    nomes: Nomes,
    marcas: Arc<Marcas>,
    /// Where each line starts.
    linhas: Arc<Vec<usize>>,
}

impl Realces {
    fn novo(texto: &str, nomes: &Nomes, marcas: Arc<Marcas>) -> Self {
        let linhas = if marcas.is_empty() {
            Vec::new()
        } else {
            std::iter::once(0)
                .chain(texto.match_indices('\n').map(|(i, _)| i + 1))
                .collect()
        };
        Self {
            nomes: nomes.clone(),
            marcas,
            linhas: Arc::new(linhas),
        }
    }

    /// The styles of line `n`, counted from its start.
    fn da_linha(&self, n: usize, tamanho: usize) -> Marcas {
        let Some(&ini) = self.linhas.get(n) else {
            return Vec::new();
        };
        let fim = ini + tamanho;
        self.marcas
            .iter()
            .filter(|(r, _)| r.start < fim && r.end > ini)
            .map(|(r, e)| (r.start.max(ini) - ini..r.end.min(fim) - ini, *e))
            .collect()
    }
}

/// Pinta links e menções e põe emoji na fonte colorida.
pub struct RealceChat {
    linha: usize,
    realces: Realces,
}

impl iced::advanced::text::Highlighter for RealceChat {
    type Settings = Realces;
    type Highlight = (Realce, Estilo);
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, (Realce, Estilo))>;

    fn new(realces: &Realces) -> Self {
        Self {
            linha: 0,
            realces: realces.clone(),
        }
    }

    fn update(&mut self, realces: &Realces) {
        self.realces = realces.clone();
        self.linha = 0;
    }

    fn change_line(&mut self, linha: usize) {
        self.linha = linha;
    }

    fn highlight_line(&mut self, linha: &str) -> Self::Iterator<'_> {
        let marcas = self.realces.da_linha(self.linha, linha.len());
        self.linha += 1;
        pedacos(linha, &self.realces.nomes, &marcas)
            .into_iter()
            .filter(|(_, t, e)| *t != Realce::Nada || *e != 0)
            .map(|(r, t, e)| (r, (t, e)))
            .collect::<Vec<_>>()
            .into_iter()
    }

    fn current_line(&self) -> usize {
        self.linha
    }
}

/// The font of a style; `None` for the normal one.
fn fonte(realce: Realce, estilo: Estilo) -> Option<Font> {
    if realce == Realce::Emoji {
        return Some(tema::FONTE_EMOJI);
    }
    if estilo & marcacao::CODIGO != 0 {
        return Some(Font::MONOSPACE);
    }
    (estilo & (marcacao::NEGRITO | marcacao::ITALICO) != 0).then_some(Font {
        weight: if estilo & marcacao::NEGRITO != 0 {
            iced::font::Weight::Bold
        } else {
            iced::font::Weight::Normal
        },
        style: if estilo & marcacao::ITALICO != 0 {
            iced::font::Style::Italic
        } else {
            iced::font::Style::Normal
        },
        ..tema::FONTE
    })
}

fn formato(
    (realce, estilo): &(Realce, Estilo),
    _: &Theme,
) -> iced::advanced::text::highlighter::Format<Font> {
    iced::advanced::text::highlighter::Format {
        color: match realce {
            Realce::Link => Some(tema::cor_link()),
            Realce::Mencao(_) => Some(tema::cor_mencao()),
            Realce::Emoji | Realce::Nada => None,
        },
        font: fonte(*realce, *estilo),
    }
}

fn estilo_do_texto(cor: Color) -> text_editor::Style {
    let c = tema::cores();
    text_editor::Style {
        background: iced::Background::Color(Color::TRANSPARENT),
        border: iced::Border::default(),
        placeholder: c.texto_fraco,
        value: cor,
        selection: Color {
            a: 0.35,
            ..c.destaque
        },
    }
}

/// O texto selecionável da chave `chave` (mensagem + trecho).
pub fn vista<'a>(
    chave: &str,
    sel: &'a TextoSelecionavel,
    tamanho: f32,
    cor: Color,
    nomes: &Nomes,
) -> Element<'a, Msg> {
    let chave = chave.to_string();
    let dona = chave.clone();
    let realces = Realces::novo(&sel.texto, nomes, sel.marcas.clone());
    let editor = iced::widget::text_editor(&sel.conteudo)
        .on_action(move |a| Msg::SelecaoTexto(chave.clone(), a))
        .highlight_with::<RealceChat>(realces.clone(), formato)
        .size(tamanho)
        .line_height(ALTURA_DA_LINHA)
        .padding(0)
        .height(Length::Shrink)
        .style(move |_, _| estilo_do_texto(cor));
    Element::new(SemRolagem {
        conteudo: editor.into(),
        texto: &sel.texto,
        tamanho,
        realces,
        campo: false,
        spoilers: Some((dona, &sel.revelados)),
    })
}

/// As tall as the message field gets before it scrolls.
const CAMPO_MAX: f32 = 220.0;

/// The message field: grows with the text and shows mentions in blue.
/// `tecla` decides what each key does.
pub fn campo<'a>(
    id: &'static str,
    dica: &str,
    conteudo: &'a Content,
    texto: &'a str,
    nomes: &Nomes,
    tecla: impl Fn(text_editor::KeyPress) -> Option<text_editor::Binding<Msg>> + 'a,
) -> Element<'a, Msg> {
    let realces = Realces {
        nomes: nomes.clone(),
        ..Default::default()
    };
    let editor = iced::widget::text_editor(conteudo)
        .id(id)
        .placeholder(dica.to_string())
        .on_action(Msg::CampoAcao)
        .key_binding(tecla)
        .highlight_with::<RealceChat>(realces.clone(), formato)
        .size(tema::TEXTO_CHAT)
        .line_height(ALTURA_DA_LINHA)
        .padding(0)
        .height(Length::Shrink)
        .max_height(CAMPO_MAX)
        .style(|_, _| estilo_do_texto(tema::cores().texto));
    Element::new(SemRolagem {
        conteudo: editor.into(),
        texto,
        tamanho: tema::TEXTO_CHAT,
        realces,
        campo: true,
        spoilers: None,
    })
}

/// 22 px for the 16 px of the chat.
const ALTURA_DA_LINHA: atext::LineHeight = atext::LineHeight::Relative(1.375);

type Paragrafo = <iced::Renderer as atext::Renderer>::Paragraph;

/// A copy of the text laid out like the editor, split in spans, only to know
/// what is under the mouse and where the mentions are (the editor cannot tell).
#[derive(Default)]
struct Estado {
    paragrafo: Option<Paragrafo>,
    largura: f32,
    texto: String,
    realces: Realces,
    tipos: Vec<(Realce, Estilo)>,
    /// Where each piece starts in the text.
    inicios: Vec<usize>,
    hover: Option<usize>,
}

impl Estado {
    /// The link, mention or closed spoiler under the mouse.
    fn em(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        abertos: &HashSet<usize>,
    ) -> Option<usize> {
        let p = cursor.position_in(layout.bounds())?;
        let i = self.paragrafo.as_ref()?.hit_span(p)?;
        (self.fechado(i, abertos)
            || matches!(self.tipos.get(i)?.0, Realce::Link | Realce::Mencao(_)))
        .then_some(i)
    }

    /// Where the spoiler of piece `i` starts, if it has one: it may be made of
    /// several pieces side by side.
    fn spoiler(&self, i: usize) -> Option<usize> {
        let tem = |i: usize| {
            self.tipos
                .get(i)
                .is_some_and(|(_, e)| e & marcacao::SPOILER != 0)
        };
        tem(i).then(|| {
            let primeiro = (0..i).rev().take_while(|k| tem(*k)).last().unwrap_or(i);
            self.inicios[primeiro]
        })
    }

    fn fechado(&self, i: usize, abertos: &HashSet<usize>) -> bool {
        self.spoiler(i).is_some_and(|s| !abertos.contains(&s))
    }
}

/// Repassa tudo ao filho, menos a roda do mouse: assim a rolagem do chat
/// continua funcionando com o mouse em cima do texto. Também dá ao link sob o
/// mouse o cursor de mão, fundo e sublinhado, e às menções o fundo azul.
struct SemRolagem<'a> {
    conteudo: Element<'a, Msg>,
    texto: &'a str,
    tamanho: f32,
    realces: Realces,
    /// The message field: it scrolls and its mentions are not buttons.
    campo: bool,
    /// Key of the text and the spoilers already open.
    spoilers: Option<(String, &'a HashSet<usize>)>,
}

static NENHUM: std::sync::LazyLock<HashSet<usize>> = std::sync::LazyLock::new(HashSet::new);

impl SemRolagem<'_> {
    fn abertos(&self) -> &HashSet<usize> {
        self.spoilers.as_ref().map_or(&NENHUM, |(_, a)| a)
    }
}

impl Widget<Msg, Theme, iced::Renderer> for SemRolagem<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Estado>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Estado::default())
    }

    fn size(&self) -> Size<Length> {
        self.conteudo.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.conteudo.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.conteudo)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.conteudo));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let no = self
            .conteudo
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let largura = no.size().width;
        let est = tree.state.downcast_mut::<Estado>();
        if est.paragrafo.is_none()
            || est.largura != largura
            || est.texto != self.texto
            || est.realces != self.realces
        {
            let partes = pedacos(self.texto, &self.realces.nomes, &self.realces.marcas);
            let sp: Vec<atext::Span<'_, (), Font>> = partes
                .iter()
                .map(|(r, t, e)| {
                    let mut sp = atext::Span::new(&self.texto[r.clone()]);
                    sp.font = fonte(*t, *e);
                    sp
                })
                .collect();
            est.paragrafo = Some(Paragrafo::with_spans(atext::Text {
                content: sp.as_slice(),
                bounds: Size::new(largura, f32::INFINITY),
                size: self.tamanho.into(),
                line_height: ALTURA_DA_LINHA,
                font: renderer.default_font(),
                align_x: atext::Alignment::Default,
                align_y: iced::alignment::Vertical::Top,
                shaping: atext::Shaping::Advanced,
                wrapping: atext::Wrapping::WordOrGlyph,
            }));
            est.largura = largura;
            est.texto = self.texto.to_string();
            est.realces = self.realces.clone();
            est.inicios = partes.iter().map(|(r, ..)| r.start).collect();
            est.tipos = partes.into_iter().map(|(_, t, e)| (t, e)).collect();
        }
        no
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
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
        if !self.campo && matches!(event, Event::Mouse(mouse::Event::WheelScrolled { .. })) {
            return;
        }
        if !self.campo
            && matches!(
                event,
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            )
        {
            let est = tree.state.downcast_ref::<Estado>();
            let sob = est.em(layout, cursor, self.abertos());
            if let Some(i) = sob
                && est.fechado(i, self.abertos())
                && let (Some(ini), Some((chave, _))) = (est.spoiler(i), &self.spoilers)
            {
                shell.publish(Msg::AbreSpoiler(chave.clone(), ini));
                shell.capture_event();
                return;
            }
            if let Some(i) = sob
                && let Realce::Mencao(k) = est.tipos[i].0
                && let Some((_, uid, nome)) = self.realces.nomes.get(k)
                && let Some(p) = cursor.position()
            {
                if let Some(r) = est
                    .paragrafo
                    .as_ref()
                    .and_then(|p| p.span_bounds(i).into_iter().next())
                {
                    super::fluido::marca_ancora(r + (layout.position() - iced::Point::ORIGIN), p);
                }
                shell.publish(Msg::AbrePrevia {
                    uid: Some(uid.clone()),
                    nome: nome.clone(),
                    app: false,
                });
                shell.capture_event();
                return;
            }
        }
        if let Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) = event {
            let est = tree.state.downcast_mut::<Estado>();
            let hover = est.em(layout, cursor, self.abertos());
            if hover != est.hover {
                est.hover = hover;
                shell.request_redraw();
            }
        }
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
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if !self.campo
            && tree
                .state
                .downcast_ref::<Estado>()
                .em(layout, cursor, self.abertos())
                .is_some()
        {
            return mouse::Interaction::Pointer;
        }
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
        let est = tree.state.downcast_ref::<Estado>();
        let origem = layout.bounds().position();
        // Computed here from the cursor: the stored `hover` is lost whenever the
        // message row changes shape (its hover bar appears) and the tree is rebuilt.
        let sob = est
            .em(layout, cursor, self.abertos())
            .filter(|_| !self.campo);
        let partes = |i: usize| {
            est.paragrafo
                .as_ref()
                .map(|p| p.span_bounds(i))
                .unwrap_or_default()
        };
        let mut pinta = |r: &Rectangle, cor: Color| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: origem.x + r.x - 1.0,
                        y: origem.y + r.y,
                        width: r.width + 2.0,
                        height: r.height,
                    },
                    border: iced::Border::default().rounded(3),
                    ..Default::default()
                },
                cor,
            );
        };
        // The scrolled field: its text is no longer where the copy says.
        let rolado = self.campo && layout.bounds().height >= CAMPO_MAX;
        let c = tema::cores();
        for (i, (t, e)) in est.tipos.iter().enumerate() {
            let fundo = if matches!(t, Realce::Mencao(_)) {
                tema::fundo_mencao(sob == Some(i))
            } else if e & marcacao::CODIGO != 0 {
                c.lateral
            } else if e & marcacao::SPOILER != 0 {
                tema::veu(c.texto, 0.08)
            } else {
                continue;
            };
            if !rolado {
                for r in partes(i) {
                    pinta(&r, fundo);
                }
            }
        }
        let hover = match sob {
            Some(i) if est.tipos[i].0 == Realce::Link && !est.fechado(i, self.abertos()) => {
                partes(i)
            }
            _ => Vec::new(),
        };
        let cor = tema::cor_link();
        for r in &hover {
            pinta(r, Color { a: 0.15, ..cor });
        }
        self.conteudo.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        for (i, (t, e)) in est.tipos.iter().enumerate() {
            let cor = match t {
                Realce::Link => cor,
                _ => c.texto,
            };
            for (marca, y) in [(marcacao::SUBLINHADO, 0.82), (marcacao::RISCADO, 0.52)] {
                if e & marca == 0 {
                    continue;
                }
                for r in partes(i) {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: Rectangle {
                                x: origem.x + r.x,
                                y: (origem.y + r.y + r.height * y).round(),
                                width: r.width,
                                height: 1.0,
                            },
                            ..Default::default()
                        },
                        cor,
                    );
                }
            }
        }
        let alvo = sob.and_then(|i| est.spoiler(i));
        // On a layer of its own, or the text would still show over it.
        if (0..est.tipos.len()).any(|i| est.fechado(i, self.abertos())) {
            renderer.with_layer(*viewport, |renderer| {
                for i in 0..est.tipos.len() {
                    if !est.fechado(i, self.abertos()) {
                        continue;
                    }
                    let cor = tema::mistura(
                        c.forte,
                        c.texto,
                        if alvo == est.spoiler(i) { 0.12 } else { 0.0 },
                    );
                    for r in partes(i) {
                        renderer.fill_quad(
                            renderer::Quad {
                                bounds: Rectangle {
                                    x: origem.x + r.x - 1.0,
                                    y: origem.y + r.y,
                                    width: r.width + 2.0,
                                    height: r.height,
                                },
                                border: iced::Border::default().rounded(3),
                                ..Default::default()
                            },
                            cor,
                        );
                    }
                }
            });
        }
        for r in &hover {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: origem.x + r.x,
                        y: origem.y + r.y + r.height - 2.0,
                        width: r.width,
                        height: 1.0,
                    },
                    ..Default::default()
                },
                cor,
            );
        }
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
mod testes {
    use super::*;

    #[test]
    fn acha_link_pela_posicao_na_linha() {
        let l = links_da_linha("veja https://x.com/a agora");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].0, 5..20);
        assert_eq!(l[0].1, "https://x.com/a");
        assert!(trechos("", &Nomes::default()).is_empty());
    }

    #[test]
    fn styles_cut_the_pieces_and_follow_the_lines() {
        let b = &marcacao::blocos("a **b https://x.com/a** `https://y.com`\n~~c~~")[0];
        let v: Vec<_> = pedacos(&b.texto, &Nomes::default(), &b.marcas)
            .into_iter()
            .map(|(r, t, e)| (&b.texto[r], t, e))
            .collect();
        assert_eq!(
            v,
            [
                ("a ", Realce::Nada, 0),
                ("b ", Realce::Nada, marcacao::NEGRITO),
                ("https://x.com/a", Realce::Link, marcacao::NEGRITO),
                (" ", Realce::Nada, 0),
                ("https://y.com", Realce::Nada, marcacao::CODIGO),
                ("\n", Realce::Nada, 0),
                ("c", Realce::Nada, marcacao::RISCADO),
            ]
        );
        let r = Realces::novo(&b.texto, &Nomes::default(), Arc::new(b.marcas.clone()));
        assert_eq!(r.da_linha(1, 1), [(0..1, marcacao::RISCADO)]);
        assert_eq!(r.da_linha(0, 33).len(), 2);
        assert!(r.da_linha(2, 0).is_empty());
    }
}
