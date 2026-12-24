//! Painel de vídeos: grade, foco em quem fala e tela cheia (M9).

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iced::widget::{canvas, image, stack};
use iced::{Element, Length};

use super::superficie::{Imagem, superficie};
use crate::{Msg, Pessoa, Video};

/// iced fell back to its software renderer, which has no custom shaders.
static SEM_GPU: AtomicBool = AtomicBool::new(false);

/// The current frame of a stream.
pub fn quadro_de_video<'a>(v: &Video, largura: Length, altura: Length) -> Element<'a, Msg> {
    let quadro: Element<'a, Msg> = match &v.copia {
        Some(copia) => image(copia.clone())
            .width(largura)
            .height(altura)
            .content_fit(iced::ContentFit::Contain)
            .into(),
        None => superficie(v.imagem.clone(), largura, altura),
    };
    stack![quadro, marca_desenho(&v.desenhado)].into()
}

/// Puts a received frame in its box, creating the box on the first one.
pub fn recebe_quadro(videos: &mut Vec<Video>, q: crate::sala::Quadro) {
    let copia = |q: &crate::sala::Quadro| {
        SEM_GPU
            .load(Ordering::Relaxed)
            .then(|| image::Handle::from_rgba(q.largura, q.altura, q.rgba.clone()))
    };
    match videos
        .iter_mut()
        .find(|v| v.dono == q.dono && v.de_tela == q.de_tela)
    {
        Some(v) => {
            // Only the software path piles frames up while hidden (see below).
            if SEM_GPU.load(Ordering::Relaxed) && !aceita_quadro(&v.desenhado) {
                return;
            }
            v.copia = copia(&q);
            (v.largura, v.altura) = (q.largura, q.altura);
            v.imagem = Imagem::nova(q);
        }
        None => videos.push(Video {
            dono: q.dono.clone(),
            de_tela: q.de_tela,
            largura: q.largura,
            altura: q.altura,
            copia: copia(&q),
            imagem: Imagem::nova(q),
            desenhado: Default::default(),
        }),
    }
}

/// Set when the video is actually drawn. While the window is not drawn
/// (minimized, or on another workspace behind a fullscreen game) iced still
/// lays the view out on every message, and each new image handle measured
/// there stays in the renderer's image cache, which is only trimmed when the
/// window draws: one 1080p stream filled gigabytes in minutes. A new frame
/// only replaces the image once the previous one reached the screen.
pub fn marca_desenho<'a>(desenhado: &Arc<AtomicBool>) -> Element<'a, Msg> {
    canvas(MarcaDesenho(desenhado.clone()))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Whether a new frame may replace the current one (see [`marca_desenho`]).
pub fn aceita_quadro(desenhado: &AtomicBool) -> bool {
    desenhado.swap(false, Ordering::Relaxed)
}

/// Frames that replaced an image on screen, all videos together (for the log).
static EXIBIDOS: AtomicU64 = AtomicU64::new(0);

/// Longest wait between two frames on screen: the stutter an average fps hides.
static MAIOR_PAUSA: std::sync::Mutex<(Option<Instant>, Duration)> =
    std::sync::Mutex::new((None, Duration::ZERO));

pub fn conta_exibido() {
    EXIBIDOS.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut p) = MAIOR_PAUSA.lock() {
        let agora = Instant::now();
        if let Some(antes) = p.0.replace(agora) {
            p.1 = p.1.max(agora - antes);
        }
    }
}

pub fn maior_pausa_desde_ultima_leitura() -> Duration {
    MAIOR_PAUSA
        .lock()
        .map(|mut p| std::mem::take(&mut *p).1)
        .unwrap_or_default()
}

pub fn exibidos_desde_ultima_leitura() -> u64 {
    EXIBIDOS.swap(0, Ordering::Relaxed)
}

struct MarcaDesenho(Arc<AtomicBool>);

impl<M> canvas::Program<M> for MarcaDesenho {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        _: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        self.0.store(true, Ordering::Relaxed);
        SEM_GPU.store(
            matches!(renderer, iced::Renderer::Secondary(_)),
            Ordering::Relaxed,
        );
        Vec::new()
    }
}

/// O que decide se cada vídeo aparece e para quem.
#[derive(Clone, Copy)]
pub struct EstadoTransmissao<'a> {
    pub pessoas: &'a [Pessoa],
    pub meu_id: &'a str,
    pub assistindo: &'a HashSet<(String, bool)>,
    /// O vídeo em foco ocupa a janela inteira.
    pub tela_cheia: bool,
    /// A pessoa escondeu a prévia da própria tela.
    pub ocultar_propria: bool,
    /// Quantas pessoas assistem a minha transmissão.
    pub espectadores: usize,
    /// The video that is in a window of its own.
    pub solto: Option<&'a (String, bool)>,
    /// This stage is that window; `true` when it covers the monitor.
    pub na_janela: Option<bool>,
}

impl EstadoTransmissao<'_> {
    /// Shown in the other window, not here.
    pub fn em_outra_janela(&self, v: &Video) -> bool {
        self.na_janela.is_none()
            && self
                .solto
                .is_some_and(|(dono, tela)| v.dono == *dono && v.de_tela == *tela)
    }

    /// A transmissão de tela dos outros só toca depois do clique; a própria
    /// aparece sempre.
    pub fn assiste(&self, v: &Video) -> bool {
        if v.de_tela && v.dono == self.meu_id {
            return !self.ocultar_propria;
        }
        !v.de_tela || self.assistindo.contains(&(v.dono.clone(), v.de_tela))
    }
}
