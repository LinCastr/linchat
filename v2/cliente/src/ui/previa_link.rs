//! Link previews: the card below a message that has a link.
//!
//! The server opens the page (`/api/previa`): the app never contacts the site
//! on its own. The cache is global, like the one for pictures, because drawing
//! only has `&self`.

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};
use std::time::Duration;

use iced::widget::{column, container, image, row, space, stack, text};
use iced::{Element, Length};

use super::fluido::button;
use crate::{Msg, anim, avatar, icones, sala, tarefas, tema};

/// More links than this in one message get no card.
const MAX_POR_MENSAGEM: usize = 4;
const LARGURA: f32 = 432.0;
const IMAGEM_MAX: (f32, f32) = (400.0, 300.0);

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Previa {
    pub url: String,
    #[serde(default)]
    pub site: String,
    #[serde(default)]
    pub autor: String,
    #[serde(default)]
    pub titulo: String,
    #[serde(default)]
    pub descricao: String,
    #[serde(default)]
    pub cor: Option<String>,
    #[serde(default)]
    pub imagem: Option<String>,
    #[serde(default)]
    pub largura: Option<f32>,
    #[serde(default)]
    pub altura: Option<f32>,
    #[serde(default)]
    pub grande: bool,
    #[serde(default)]
    pub video: bool,
}

enum Estado {
    Pedida,
    Pronta(Option<Previa>),
}

static CACHE: LazyLock<RwLock<HashMap<String, Estado>>> = LazyLock::new(Default::default);

/// The addresses in a message that get a card. `<https://...>` asks for none,
/// and code and spoilers get none.
fn links(texto: &str) -> Vec<String> {
    if !texto.contains("://") && !texto.contains("www.") {
        return Vec::new();
    }
    let mut achados: Vec<String> = Vec::new();
    for b in super::marcacao::blocos(texto) {
        let mut escondido = false;
        let mut ini = 0;
        for seg in super::chat::separa_links(&b.texto) {
            match seg {
                super::chat::SegmentoTexto::Texto(t) => {
                    escondido = t.ends_with('<');
                    ini += t.len();
                }
                super::chat::SegmentoTexto::Link(l) => {
                    let tamanho = l.len();
                    let l = if l.starts_with("www.") {
                        format!("https://{l}")
                    } else {
                        l.to_string()
                    };
                    escondido |= b.marcas.iter().any(|(r, e)| {
                        r.contains(&ini)
                            && e & (super::marcacao::CODIGO | super::marcacao::SPOILER) != 0
                    });
                    ini += tamanho;
                    if !escondido && !achados.contains(&l) {
                        achados.push(l);
                    }
                    escondido = false;
                }
            }
        }
    }
    achados.truncate(MAX_POR_MENSAGEM);
    achados
}

/// The previews of these messages that were not asked for yet.
pub fn pede<'a>(
    mensagens: impl Iterator<Item = &'a sala::Mensagem>,
    srv: &crate::api::Servidor,
    token: &str,
) -> Vec<iced::Task<Msg>> {
    let Ok(mut cache) = CACHE.write() else {
        return Vec::new();
    };
    let mut novas = Vec::new();
    for m in mensagens.filter(|m| m.sistema.is_none()) {
        for l in links(&m.texto) {
            if !cache.contains_key(&l) {
                cache.insert(l.clone(), Estado::Pedida);
                novas.push(l);
            }
        }
    }
    novas
        .into_iter()
        .map(|url| {
            let (srv, token) = (srv.clone(), token.to_string());
            tarefas::em_segundo_plano(
                move || {
                    let previa =
                        crate::api::previa_de_link(&srv, &token, &url).map_err(|e| e.to_string());
                    (url, previa)
                },
                |(url, previa)| Msg::PreviaDeLink { url, previa },
            )
        })
        .collect()
}

/// Keeps an answer and returns the picture it needs.
pub fn guarda(url: String, previa: Result<Option<Previa>, String>) -> Option<String> {
    let mut cache = CACHE.write().ok()?;
    let previa = match previa {
        Ok(p) => p,
        Err(e) => {
            log::info!("[previa] {e}");
            cache.remove(&url); // Asked again next time the message is loaded.
            return None;
        }
    };
    let imagem = previa.as_ref().and_then(|p| p.imagem.clone());
    if previa.is_some() {
        anim::dispara(&format!("previa-{url}"), Duration::from_millis(220));
    }
    cache.insert(url, Estado::Pronta(previa));
    imagem
}

/// Size of the picture inside the card, known before it arrives so nothing
/// moves when it does.
fn medida(p: &Previa) -> (f32, f32) {
    let (l, a) = match (p.largura, p.altura) {
        (Some(l), Some(a)) if l > 0.0 && a > 0.0 => (l, a),
        _ => (1.91, 1.0),
    };
    let escala = (IMAGEM_MAX.0 / l).min(IMAGEM_MAX.1 / a);
    ((l * escala).round(), (a * escala).round())
}

fn figura<'a>(url: &str, l: f32, a: f32) -> Element<'a, Msg> {
    let c = tema::cores();
    match avatar::handle_exibicao(url) {
        Some(h) => image(h)
            .width(l)
            .height(a)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(4)
            .into(),
        None => container(space())
            .width(l)
            .height(a)
            .style(move |_| container::Style {
                background: Some(c.forte.into()),
                border: iced::border::rounded(4),
                ..Default::default()
            })
            .into(),
    }
}

fn imagem_grande<'a>(p: &Previa, url: &str) -> Element<'a, Msg> {
    let (l, a) = medida(p);
    let mut camadas = stack![figura(url, l, a)];
    if p.video {
        let id = format!("previa-play-{}", p.url);
        let t = anim::t(&id);
        let bola = container(super::efeitos::ico(
            icones::play(),
            26.0,
            iced::Color::WHITE,
        ))
        .center(52)
        .style(move |_| container::Style {
            background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.6 + 0.2 * t).into()),
            border: iced::border::rounded(26),
            ..Default::default()
        });
        camadas = camadas.push(super::efeitos::com_hover(
            &id,
            container(super::fluido::cresce(bola, 1.0 + 0.08 * t, (0.5, 0.5)))
                .center_x(l)
                .center_y(a),
        ));
    }
    button(camadas)
        .padding(0)
        .style(tema::botao_transparente)
        .on_press(if p.video {
            Msg::AbreLink(p.url.clone())
        } else {
            Msg::AbreFoto {
                url: url.to_string(),
                titulo: p.titulo.clone(),
            }
        })
        .into()
}

fn cartao<'a>(p: &Previa) -> Element<'a, Msg> {
    let c = tema::cores();
    let imagem = p.imagem.clone().filter(|u| !avatar::falhou(u));
    if p.titulo.is_empty() && p.descricao.is_empty() {
        return imagem.map_or_else(|| space().into(), |u| imagem_grande(p, &u));
    }
    let mut textos = column![].spacing(6).width(Length::Fill);
    if !p.site.is_empty() {
        textos = textos.push(text(p.site.clone()).size(12).color(c.texto_medio));
    }
    if !p.autor.is_empty() {
        textos = textos.push(
            text(p.autor.clone())
                .size(14)
                .font(tema::media())
                .color(c.texto),
        );
    }
    if !p.titulo.is_empty() {
        let id = format!("previa-titulo-{}", p.url);
        let t = anim::t(&id);
        let cor = tema::mistura(tema::cor_link(), c.texto, 0.35 * t);
        textos = textos.push(super::efeitos::com_hover(
            &id,
            button(
                iced::widget::rich_text![
                    iced::widget::span::<(), _>(p.titulo.clone())
                        .underline(t > 0.5)
                        .color(cor)
                ]
                .size(16)
                .font(tema::media()),
            )
            .padding(0)
            .style(tema::botao_transparente)
            .on_press(Msg::AbreLink(p.url.clone())),
        ));
    }
    if !p.descricao.is_empty() {
        textos = textos.push(text(p.descricao.clone()).size(14).color(c.texto_medio));
    }
    let corpo: Element<'a, Msg> = match imagem {
        Some(u) if p.grande => column![textos, imagem_grande(p, &u)].spacing(12).into(),
        Some(u) => row![textos, figura(&u, 80.0, 80.0)].spacing(16).into(),
        None => textos.into(),
    };
    let faixa = p
        .cor
        .as_deref()
        .and_then(super::nome::cor_hex)
        .unwrap_or(c.forte);
    // The card in the site's colour shows as a strip: the inner one covers the rest.
    container(
        container(corpo)
            .padding(iced::Padding {
                top: 10.0,
                right: 16.0,
                bottom: 16.0,
                left: 12.0,
            })
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(c.elevado.into()),
                // Tighter than the outer corner, or the strip's colour leaks there.
                border: iced::border::rounded(iced::border::right(3)),
                ..Default::default()
            }),
    )
    .padding(iced::Padding::ZERO.left(4))
    .max_width(LARGURA)
    .style(move |_| container::Style {
        background: Some(faixa.into()),
        border: iced::border::rounded(4),
        ..Default::default()
    })
    .into()
}

/// The cards of one message, in the order of its links.
pub fn cartoes<'a>(texto: &str) -> Vec<Element<'a, Msg>> {
    let Ok(cache) = CACHE.read() else {
        return Vec::new();
    };
    links(texto)
        .iter()
        .filter_map(|l| match cache.get(l) {
            Some(Estado::Pronta(Some(p))) => {
                let t = anim::progresso(&format!("previa-{l}")).unwrap_or(1.0);
                let t = 1.0 - (1.0 - t).powi(3);
                Some(super::fluido::cresce(
                    cartao(p),
                    0.94 + 0.06 * t,
                    (0.0, 0.0),
                ))
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_os_links_que_ganham_cartao() {
        assert_eq!(
            links("veja https://a.com/x, http://b.com e www.c.com https://a.com/x"),
            ["https://a.com/x", "http://b.com", "https://www.c.com"]
        );
        assert!(links("sem cartão: <https://a.com>").is_empty());
        assert!(links("```\nhttps://a.com\n```").is_empty());
        assert!(links("oi `https://a.com` e ||veja https://b.com||").is_empty());
        assert_eq!(links("oi **https://a.com**"), ["https://a.com"]);
        assert_eq!(
            links(
                "https://a.com/1 https://a.com/2 https://a.com/3 https://a.com/4 https://a.com/5"
            )
            .len(),
            4
        );
    }

    #[test]
    fn a_imagem_cabe_no_cartao() {
        let mut p: Previa = serde_json::from_str(r#"{"url":"https://a.com"}"#).unwrap();
        assert_eq!(medida(&p), (400.0, 209.0));
        (p.largura, p.altura) = (Some(1000.0), Some(3000.0));
        assert_eq!(medida(&p), (100.0, 300.0));
    }
}
