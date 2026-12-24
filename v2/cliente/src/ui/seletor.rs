//! The GIF and emoji picker: one popup with two tabs over the message field.

use std::collections::HashMap;
use std::sync::LazyLock;

use iced::widget::{Column, Row, column, container, image, row, space, svg, text};
use iced::{Alignment, Border, Color, ContentFit, Element, Length, Padding, Task};

use crate::api::{self, BlocoGif, ItemGif};
use crate::estado::{Msg, PainelFlutuante, SalaAberta};
use crate::tarefas::{baixa_previa_gif, em_segundo_plano};
use crate::ui::fluido::{button, scrollable};
use crate::{fraco, icones, negrito, tema, texto_perigo, ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbaSeletor {
    Gif,
    Emoji,
}

const LARGURA: f32 = 498.0;
/// The part under the tabs and the search.
const ALTURA: f32 = 374.0;
const RODAPE: f32 = 48.0;
const CELULA: f32 = 48.0;
const POR_LINHA: usize = 9;
const TITULO: f32 = 32.0;
const LARGURA_GIF: f32 = 230.0;
const VAO: f32 = 12.0;
/// How many GIFs of a search are shown (each one is a download).
const GIFS: usize = 24;
const ID_BUSCA: &str = "busca-seletor";
const ID_EMOJIS: &str = "emojis-do-seletor";

#[derive(Debug)]
pub struct Emoji {
    pub(super) emoji: &'static str,
    pub(super) nome: &'static str,
    /// Portuguese words to search for, without accents.
    palavras: &'static str,
}

type Categoria = (&'static str, Vec<Emoji>);

/// `#category` lines and, under each one, emoji, name and words.
static CATEGORIAS: LazyLock<Vec<Categoria>> = LazyLock::new(|| {
    let mut categorias: Vec<Categoria> = Vec::new();
    for linha in include_str!("../../assets/emoji/tabela.tsv").lines() {
        if let Some(nome) = linha.strip_prefix('#').filter(|_| !linha.contains('\t')) {
            categorias.push((nome, Vec::new()));
        } else if let Some((_, itens)) = categorias.last_mut() {
            let mut campos = linha.split('\t');
            let mut campo = || campos.next().unwrap_or("");
            itens.push(Emoji {
                emoji: campo(),
                nome: campo(),
                palavras: campo(),
            });
        }
    }
    categorias
});

fn icone_da_categoria(i: usize) -> svg::Handle {
    match i {
        0 => icones::smile(),
        1 => icones::folha(),
        2 => icones::talheres(),
        3 => icones::controle(),
        4 => icones::aviao(),
        5 => icones::lampada(),
        6 => icones::coracao(),
        _ => icones::bandeira(),
    }
}

#[derive(Debug, Clone)]
pub enum SeletorMsg {
    Aba(AbaSeletor),
    BuscaEmoji(String),
    EmCima(&'static Emoji),
    Rolou(f32),
    Categoria(usize),
    BuscaGif(String),
    Blocos(Result<Vec<BlocoGif>, String>),
    /// Shows the GIFs of a term ("" = trending).
    Abre(String),
    /// Back to the blocks.
    Volta,
    Gifs(String, Result<Vec<ItemGif>, String>),
    Previa {
        url: String,
        bytes: Vec<u8>,
    },
}

#[derive(Debug, Default)]
pub struct EstadoSeletor {
    busca_emoji: String,
    em_cima: Option<&'static Emoji>,
    rolagem: f32,
    busca_gif: String,
    blocos: Vec<BlocoGif>,
    /// The term whose GIFs are on the screen; nothing: the blocks.
    aberto: Option<String>,
    /// Nothing while they are on the way.
    gifs: Option<Vec<ItemGif>>,
    erro: Option<String>,
    previas: HashMap<String, image::Handle>,
}

/// Key of a preview among the animated GIFs.
fn chave(url: &str) -> String {
    format!("seletor:{url}")
}

impl SalaAberta {
    fn baixa_previas<'a>(&self, urls: impl Iterator<Item = &'a String>) -> Task<Msg> {
        Task::batch(
            urls.filter(|u| !self.seletor.previas.contains_key(*u))
                .map(|u| baixa_previa_gif(u.clone())),
        )
    }

    /// The blocks are asked for once, the first time the tab opens.
    pub(crate) fn prepara_gifs(&mut self) -> Task<Msg> {
        if !self.seletor.blocos.is_empty() {
            return Task::none();
        }
        let (srv, token) = (self.entrada.servidor.clone(), self.entrada.token.clone());
        em_segundo_plano(
            move || api::blocos_de_gif(&srv, &token).map_err(|e| format!("{e:#}")),
            |r| Msg::Seletor(SeletorMsg::Blocos(r)),
        )
    }

    pub(crate) fn aplica_seletor(&mut self, msg: SeletorMsg) -> Task<Msg> {
        use iced::widget::operation;
        use iced::widget::scrollable::AbsoluteOffset;
        let topo = |y| operation::scroll_to(ID_EMOJIS, AbsoluteOffset { x: 0.0, y });
        let e = &mut self.seletor;
        match msg {
            SeletorMsg::Aba(AbaSeletor::Gif) => {
                self.painel = Some(PainelFlutuante::Gif);
                return self.prepara_gifs();
            }
            SeletorMsg::Aba(AbaSeletor::Emoji) => {
                self.painel = Some(PainelFlutuante::Emoji);
                e.rolagem = 0.0;
            }
            SeletorMsg::BuscaEmoji(t) => {
                e.busca_emoji = t;
                e.rolagem = 0.0;
                return topo(0.0);
            }
            SeletorMsg::EmCima(emoji) => e.em_cima = Some(emoji),
            SeletorMsg::Rolou(y) => e.rolagem = y,
            SeletorMsg::Categoria(i) => {
                e.busca_emoji.clear();
                e.rolagem = topo_da_categoria(i);
                return topo(e.rolagem);
            }
            SeletorMsg::BuscaGif(t) => {
                e.busca_gif = t;
                if e.busca_gif.is_empty() {
                    e.aberto = None;
                }
            }
            SeletorMsg::Volta => {
                e.busca_gif.clear();
                e.aberto = None;
            }
            SeletorMsg::Blocos(Ok(blocos)) => {
                e.erro = None;
                e.blocos = blocos;
                return self.baixa_previas(self.seletor.blocos.iter().map(|b| &b.previa));
            }
            SeletorMsg::Blocos(Err(erro)) => e.erro = Some(erro),
            SeletorMsg::Abre(termo) => {
                let termo = termo.trim().to_string();
                e.busca_gif = termo.clone();
                e.aberto = Some(termo.clone());
                e.gifs = None;
                e.erro = None;
                let (srv, token) = (self.entrada.servidor.clone(), self.entrada.token.clone());
                let busca = termo.clone();
                return em_segundo_plano(
                    move || api::busca_gifs(&srv, &token, &busca).map_err(|e| format!("{e:#}")),
                    move |r| Msg::Seletor(SeletorMsg::Gifs(termo.clone(), r)),
                );
            }
            SeletorMsg::Gifs(termo, r) => {
                if e.aberto.as_ref() != Some(&termo) {
                    return Task::none();
                }
                match r {
                    Ok(mut lista) => {
                        lista.truncate(GIFS);
                        // Only what is on the screen stays in memory.
                        let blocos = &e.blocos;
                        let fica = |u: &str| {
                            blocos.iter().any(|b| b.previa == u)
                                || lista.iter().any(|g| g.previa == u)
                        };
                        e.previas.retain(|u, _| fica(u));
                        crate::gifanim::esquece(|c| {
                            c.strip_prefix("seletor:").is_some_and(|u| !fica(u))
                        });
                        e.gifs = Some(lista);
                        let urls = self.seletor.gifs.iter().flatten().map(|g| &g.previa);
                        return self.baixa_previas(urls);
                    }
                    Err(erro) => e.erro = Some(erro),
                }
            }
            SeletorMsg::Previa { url, bytes } => {
                crate::gifanim::prepara(&chave(&url), bytes.clone());
                e.previas.insert(url, image::Handle::from_bytes(bytes));
            }
        }
        Task::none()
    }
}

/// One line of the grid.
enum Linha {
    Titulo(usize),
    Emojis(Vec<&'static Emoji>),
}

impl Linha {
    fn altura(&self) -> f32 {
        match self {
            Self::Titulo(_) => TITULO,
            Self::Emojis(_) => CELULA,
        }
    }
}

/// Every word typed has to begin a word of the emoji, or be in its short name.
fn combina(e: &Emoji, termo: &str) -> bool {
    termo.split_whitespace().all(|t| {
        e.nome.contains(t) || e.palavras.split(' ').any(|p| p.starts_with(t)) || e.emoji == t
    })
}

/// The `:name` being typed at the end of the draft, from two letters on.
pub fn detecta(rascunho: &str) -> Option<&str> {
    let (antes, nome) = rascunho.rsplit_once(':')?;
    (nome.chars().count() >= 2
        && nome
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '+' | '-'))
        && !antes.ends_with(char::is_alphanumeric))
    .then_some(nome)
}

/// The best emoji for what was typed: first the names that begin with it.
pub fn sugere(nome: &str) -> Vec<&'static Emoji> {
    let termo = ui::loja::normaliza(nome);
    let mut v: Vec<&'static Emoji> = CATEGORIAS
        .iter()
        .flat_map(|(_, itens)| itens)
        .filter(|e| combina(e, &termo))
        .collect();
    // Among equals the shorter name is the plainer emoji: "heart", "fire".
    v.sort_by_key(|e| {
        let grau = match e.nome {
            n if n == termo => 0,
            n if n.starts_with(&termo) => 1,
            _ if e.palavras.split(' ').next() == Some(&termo) => 2,
            _ if e.palavras.split(' ').any(|p| p == termo) => 3,
            _ => 4,
        };
        (grau, e.nome.len(), e.palavras.len())
    });
    v.truncate(8);
    v
}

/// The draft with the `:name:` just closed at its end turned into the emoji.
pub fn troca_nome(rascunho: &str) -> Option<String> {
    let inicio = rascunho.strip_suffix(':')?;
    let nome = detecta(inicio)?;
    let e = CATEGORIAS
        .iter()
        .flat_map(|(_, itens)| itens)
        .find(|e| e.nome == nome)?;
    Some(format!(
        "{}{}",
        &inicio[..inicio.len() - nome.len() - 1],
        e.emoji
    ))
}

fn linhas(busca: &str) -> Vec<Linha> {
    let termo = ui::loja::normaliza(busca.trim().trim_matches(':'));
    let mut v = Vec::new();
    for (i, (_, itens)) in CATEGORIAS.iter().enumerate() {
        let achados: Vec<&'static Emoji> = itens.iter().filter(|e| combina(e, &termo)).collect();
        if !achados.is_empty() {
            v.push(Linha::Titulo(i));
            v.extend(achados.chunks(POR_LINHA).map(|c| Linha::Emojis(c.to_vec())));
        }
    }
    v
}

fn topo_da_categoria(categoria: usize) -> f32 {
    linhas("")
        .iter()
        .take_while(|l| !matches!(l, Linha::Titulo(i) if *i == categoria))
        .map(Linha::altura)
        .sum()
}

fn celula<'a>(e: &'static Emoji) -> Element<'a, Msg> {
    let c = tema::cores();
    let botao = button(
        container(text(e.emoji).size(33).font(tema::FONTE_EMOJI))
            .center(Length::Fill)
            .clip(false),
    )
    .width(CELULA)
    .height(CELULA)
    .padding(0)
    .style(move |_, st| button::Style {
        background: matches!(st, button::Status::Hovered | button::Status::Pressed)
            .then_some(c.forte.into()),
        border: iced::border::rounded(tema::RAIO),
        ..Default::default()
    })
    .on_press(Msg::InsereEmoji(e.emoji.to_string()));
    iced::widget::mouse_area(botao)
        .on_enter(Msg::Seletor(SeletorMsg::EmCima(e)))
        .into()
}

fn aviso<'a>(t: &str) -> Element<'a, Msg> {
    container(text(t.to_string()).size(14).style(fraco))
        .center(Length::Fill)
        .into()
}

fn emojis<'a>(est: &EstadoSeletor) -> Element<'a, Msg> {
    let c = tema::cores();
    let linhas = linhas(&est.busca_emoji);
    // Only the lines near the visible part are built: there are 1700 emoji.
    let vista = (est.rolagem - ALTURA)..(est.rolagem + 2.0 * ALTURA);
    let (mut y, mut antes, mut depois) = (0.0, 0.0, 0.0);
    let mut no_topo = 0;
    let mut visiveis = Column::new();
    for l in &linhas {
        if let Linha::Titulo(i) = l
            && y <= est.rolagem + 1.0
        {
            no_topo = *i;
        }
        let h = l.altura();
        if y + h < vista.start {
            antes += h;
        } else if y > vista.end {
            depois += h;
        } else {
            visiveis = visiveis.push(match l {
                Linha::Titulo(i) => Element::from(
                    container(
                        row![
                            ui::efeitos::ico(icone_da_categoria(*i), 16.0, c.texto_medio),
                            text(CATEGORIAS[*i].0).size(14).font(tema::media()),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .height(TITULO)
                    .align_y(Alignment::Center),
                ),
                Linha::Emojis(es) => Row::with_children(es.iter().map(|e| celula(e))).into(),
            });
        }
        y += h;
    }
    let grade: Element<'a, Msg> = if linhas.is_empty() {
        aviso("Nenhum emoji com esse nome.")
    } else {
        scrollable(
            column![space().height(antes), visiveis, space().height(depois)]
                .padding(Padding::ZERO.left(8)),
        )
        .id(ID_EMOJIS)
        .on_scroll(|v| Msg::Seletor(SeletorMsg::Rolou(v.absolute_offset().y)))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };
    let categorias = (0..CATEGORIAS.len()).map(|i| {
        let ativa = i == no_topo && est.busca_emoji.is_empty();
        ui::efeitos::com_dica(
            button(ui::efeitos::ico(
                icone_da_categoria(i),
                20.0,
                if ativa { c.texto } else { c.texto_medio },
            ))
            .padding(8)
            .style(tema::botao_icone(ativa, false))
            .on_press(Msg::Seletor(SeletorMsg::Categoria(i))),
            CATEGORIAS[i].0,
            iced::widget::tooltip::Position::Right,
        )
    });
    let mostra = est
        .em_cima
        .or_else(|| CATEGORIAS.first().and_then(|(_, e)| e.first()));
    let rodape = container(
        Row::new()
            .extend(mostra.into_iter().flat_map(|e| {
                [
                    text(e.emoji).size(24).font(tema::FONTE_EMOJI).into(),
                    text(format!(":{}:", e.nome))
                        .size(16)
                        .font(tema::media())
                        .into(),
                ]
            }))
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(RODAPE)
    .padding([0, 16])
    .align_y(Alignment::Center)
    .style(lateral);
    row![
        container(Column::with_children(categorias).spacing(4))
            .width(48)
            .height(Length::Fill)
            .padding(6)
            .style(lateral),
        column![grade, rodape],
    ]
    .into()
}

fn lateral(_: &iced::Theme) -> container::Style {
    container::Style {
        background: Some(tema::cores().fundo.into()),
        ..Default::default()
    }
}

/// A GIF to click, `altura` tall. With `rotulo`, it is a block: darker, with
/// the word over it.
fn quadro<'a>(
    est: &EstadoSeletor,
    previa: Option<&str>,
    altura: f32,
    rotulo: Option<Element<'a, Msg>>,
    msg: Msg,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let imagem = previa.and_then(|u| {
        let k = chave(u);
        crate::gifanim::quadro_atual(&k)
            .or_else(|| crate::gifanim::quadro_parado(&k))
            .or_else(|| est.previas.get(u).cloned())
    });
    let fundo: Element<'a, Msg> = match imagem {
        Some(h) => image(h)
            .width(LARGURA_GIF)
            .height(altura)
            .content_fit(ContentFit::Cover)
            .border_radius(4.0)
            .into(),
        None => container(space())
            .width(LARGURA_GIF)
            .height(altura)
            .style(move |_| container::Style {
                background: Some(c.forte.into()),
                border: iced::border::rounded(4),
                ..Default::default()
            })
            .into(),
    };
    let eh_bloco = rotulo.is_some();
    let por_cima = button(container(rotulo.unwrap_or_else(|| space().into())).center(Length::Fill))
        .width(LARGURA_GIF)
        .height(altura)
        .padding(0)
        .style(move |_, st| {
            let em_cima = matches!(st, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: eh_bloco.then(|| {
                    Color::from_rgba(0.0, 0.0, 0.0, if em_cima { 0.65 } else { 0.5 }).into()
                }),
                text_color: Color::WHITE,
                border: Border {
                    color: if em_cima {
                        c.destaque
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 2.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(msg);
    iced::widget::stack![fundo, por_cima].into()
}

fn blocos<'a>(est: &EstadoSeletor) -> Element<'a, Msg> {
    let abre = |termo: &str| Msg::Seletor(SeletorMsg::Abre(termo.to_string()));
    let em_alta = quadro(
        est,
        est.blocos.last().map(|b| b.previa.as_str()),
        110.0,
        Some(
            row![
                ui::efeitos::ico(icones::em_alta(), 18.0, Color::WHITE),
                text("GIFs em alta").size(16).font(negrito()),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        ),
        abre(""),
    );
    let outros = est.blocos.iter().map(|b| {
        let rotulo = text(b.nome.clone()).size(16).font(negrito()).into();
        quadro(est, Some(&b.previa), 110.0, Some(rotulo), abre(&b.nome))
    });
    em_colunas(
        std::iter::once(em_alta)
            .chain(outros)
            .map(|e| (110.0, e))
            .collect(),
    )
}

/// Two columns; each GIF goes to the shortest one, keeping its shape.
fn em_colunas<'a>(itens: Vec<(f32, Element<'a, Msg>)>) -> Element<'a, Msg> {
    let (mut a, mut b) = (Column::new().spacing(VAO), Column::new().spacing(VAO));
    let (mut altura_a, mut altura_b) = (0.0, 0.0);
    for (altura, e) in itens {
        if altura_b < altura_a {
            b = b.push(e);
            altura_b += altura + VAO;
        } else {
            a = a.push(e);
            altura_a += altura + VAO;
        }
    }
    scrollable(row![a, b].spacing(VAO).padding(VAO))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn gifs<'a>(est: &'a EstadoSeletor) -> Element<'a, Msg> {
    if let Some(e) = &est.erro {
        return container(text(e).size(14).style(texto_perigo).center())
            .center(Length::Fill)
            .padding(24)
            .into();
    }
    let Some(termo) = &est.aberto else {
        return blocos(est);
    };
    let c = tema::cores();
    let lista = match &est.gifs {
        None => aviso("Procurando GIFs…"),
        Some(g) if g.is_empty() => aviso("Nenhum GIF com isso."),
        Some(g) => em_colunas(
            g.iter()
                .map(|g| {
                    let altura = if g.w > 0 {
                        (LARGURA_GIF * g.h as f32 / g.w as f32).clamp(80.0, 320.0)
                    } else {
                        130.0
                    };
                    let msg = Msg::EnviaGif(g.url.clone());
                    (altura, quadro(est, Some(&g.previa), altura, None, msg))
                })
                .collect(),
        ),
    };
    column![
        container(
            row![
                button(ui::efeitos::ico(icones::voltar(), 18.0, c.texto_medio))
                    .padding(6)
                    .style(tema::botao_icone(false, false))
                    .on_press(Msg::Seletor(SeletorMsg::Volta)),
                text(if termo.is_empty() {
                    "GIFs em alta"
                } else {
                    termo
                })
                .size(16)
                .font(tema::media()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([8, 12]).bottom(0)),
        lista,
    ]
    .into()
}

/// The whole popup. Without `tem_gif` (no key on the server) only the emoji.
pub fn seletor<'a>(aba: AbaSeletor, est: &'a EstadoSeletor, tem_gif: bool) -> Element<'a, Msg> {
    let aba_botao = |rotulo: &'static str, a: AbaSeletor| {
        button(text(rotulo).size(14).font(tema::media()))
            .padding([6, 12])
            .style(tema::aba(aba == a))
            .on_press(Msg::Seletor(SeletorMsg::Aba(a)))
            .into()
    };
    let abas = Row::new()
        .extend(tem_gif.then(|| aba_botao("GIFs", AbaSeletor::Gif)))
        .push(aba_botao("Emoji", AbaSeletor::Emoji))
        .spacing(8);
    let dica = match est.em_cima {
        Some(e) => format!(":{}:", e.nome),
        None => "Buscar emoji".to_string(),
    };
    let (busca, lista) = match aba {
        AbaSeletor::Gif => (
            ui::efeitos::campo_de_busca(
                ID_BUSCA,
                "Buscar no Giphy",
                &est.busca_gif,
                |t| Msg::Seletor(SeletorMsg::BuscaGif(t)),
                (!est.busca_gif.trim().is_empty())
                    .then(|| Msg::Seletor(SeletorMsg::Abre(est.busca_gif.clone()))),
            ),
            gifs(est),
        ),
        AbaSeletor::Emoji => (
            ui::efeitos::campo_de_busca(
                ID_BUSCA,
                &dica,
                &est.busca_emoji,
                |t| Msg::Seletor(SeletorMsg::BuscaEmoji(t)),
                None,
            ),
            emojis(est),
        ),
    };
    container(
        column![
            container(column![abas, busca].spacing(12)).padding(Padding::from(16).bottom(12)),
            crate::linha_horizontal(),
            container(lista).height(ALTURA),
        ]
        .width(Length::Fill),
    )
    .clip(true)
    .width(LARGURA)
    .style(tema::flutuante)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acha(busca: &str) -> Vec<&'static str> {
        linhas(busca)
            .into_iter()
            .flat_map(|l| match l {
                Linha::Emojis(e) => e,
                Linha::Titulo(_) => Vec::new(),
            })
            .map(|e| e.emoji)
            .collect()
    }

    #[test]
    fn names_typed_in_the_draft() {
        assert_eq!(detecta("oi :sm"), Some("sm"));
        assert_eq!(detecta("oi :s"), None);
        assert_eq!(detecta("às 10:30"), None);
        assert_eq!(detecta("https://a.com"), None);
        assert_eq!(detecta(":sm ile"), None);
        assert_eq!(sugere("smile")[0].emoji, "😄");
        assert_eq!(sugere("coração")[0].emoji, "❤️");
        assert_eq!(sugere("fogo")[0].emoji, "🔥");
        assert_eq!(troca_nome("oi :smile:").as_deref(), Some("oi 😄"));
        assert_eq!(troca_nome("oi :naoexiste:"), None);
        assert_eq!(troca_nome("a:smile:"), None);
    }

    #[test]
    fn the_table_is_whole() {
        assert_eq!(CATEGORIAS.len(), 8);
        let mut vistos = std::collections::HashSet::new();
        for e in CATEGORIAS.iter().flat_map(|(_, itens)| itens) {
            assert!(!e.nome.is_empty(), "{} has no name", e.emoji);
            assert!(vistos.insert(e.emoji), "{} twice", e.emoji);
        }
        assert!(vistos.len() > 1500);
    }

    #[test]
    fn finds_by_portuguese_words_and_short_name() {
        assert!(acha("coração verm").contains(&"❤️"));
        assert!(acha("kkk").contains(&"😂"));
        assert_eq!(acha(":star_struck:"), ["🤩"]);
        assert!(acha("xyzabc").is_empty());
    }

    #[test]
    fn categories_are_reached_in_order() {
        assert_eq!(topo_da_categoria(0), 0.0);
        assert!(topo_da_categoria(1) > TITULO + CELULA);
        assert!(topo_da_categoria(7) > topo_da_categoria(6));
    }
}
