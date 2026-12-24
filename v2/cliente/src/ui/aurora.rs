//! Backdrop of the login and loading screens: soft lights in the colors of the
//! theme, drawn once per theme and stretched over the window.

use std::sync::Mutex;

use iced::widget::{container, image, stack};
use iced::{Color, ContentFit, Element, Length};

use crate::{Msg, tema};

const LARG: u32 = 480;
const ALT: u32 = 300;

/// Center and radius (in window heights) and strength of each light.
const LUZES: [(f32, f32, f32, f32); 4] = [
    (0.12, 0.10, 0.75, 0.85),
    (0.95, 0.22, 0.60, 0.55),
    (0.78, 1.02, 0.80, 0.80),
    (0.20, 0.98, 0.50, 0.40),
];

fn pinta(fundo: Color, destaque: Color) -> Vec<u8> {
    // Neighbors of the theme's accent: enough variety without leaving it.
    let violeta = tema::mistura(destaque, Color::from_rgb8(0xb0, 0x4c, 0xff), 0.55);
    let ciano = tema::mistura(destaque, Color::from_rgb8(0x1f, 0xc8, 0xe0), 0.60);
    let cores = [destaque, violeta, ciano, violeta];
    let claro = tema::luminancia(fundo) > 0.5;
    let mut px = Vec::with_capacity((LARG * ALT * 4) as usize);
    let proporcao = LARG as f32 / ALT as f32;
    // Fixed seed: the noise only hides the bands of a dark gradient.
    let mut ruido = fastrand::Rng::with_seed(7);
    for y in 0..ALT {
        for x in 0..LARG {
            let (u, v) = (x as f32 / LARG as f32, y as f32 / ALT as f32);
            let mut c = [fundo.r, fundo.g, fundo.b];
            for ((cx, cy, raio, forca), luz) in LUZES.iter().zip(cores) {
                let d = ((u - cx) * proporcao).hypot(v - cy) / raio;
                let k = (-d * d * 2.2).exp() * forca * if claro { 0.38 } else { 0.62 };
                for (canal, l) in c.iter_mut().zip([luz.r, luz.g, luz.b]) {
                    *canal += (l - *canal) * k;
                }
            }
            let grao = (ruido.f32() - 0.5) / 255.0 * 1.6;
            px.extend(c.map(|canal| ((canal + grao).clamp(0.0, 1.0) * 255.0).round() as u8));
            px.push(255);
        }
    }
    px
}

fn imagem() -> image::Handle {
    static PRONTA: Mutex<Option<([u8; 8], image::Handle)>> = Mutex::new(None);
    let c = tema::cores();
    let chave = {
        let (a, b) = (c.fundo.into_rgba8(), c.destaque.into_rgba8());
        [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]]
    };
    let mut p = PRONTA.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, h)) = p.as_ref()
        && *k == chave
    {
        return h.clone();
    }
    let h = image::Handle::from_rgba(LARG, ALT, pinta(c.fundo, c.destaque));
    *p = Some((chave, h.clone()));
    h
}

/// `conteudo` in the middle of the backdrop.
pub fn sobre<'a>(conteudo: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    stack![
        image(imagem())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Fill),
        container(conteudo).center(Length::Fill),
    ]
    .into()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fills_the_whole_picture_and_stays_dark_on_a_dark_theme() {
        let px = pinta(Color::from_rgb8(26, 26, 30), Color::from_rgb8(88, 101, 242));
        assert_eq!(px.len(), (LARG * ALT * 4) as usize);
        let media: f32 = px.chunks(4).map(|p| p[0] as f32).sum::<f32>() / (LARG * ALT) as f32;
        assert!(media < 110.0, "{media}");
    }
}
