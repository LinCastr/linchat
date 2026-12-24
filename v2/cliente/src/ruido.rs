//! What the call does to the microphone besides WebRTC's own processing: noise
//! suppression (RNNoise) and automatic gain. It runs after the echo is
//! cancelled: a filter before that (or a capture of our own, as it was up to
//! 0.3.1) means no echo cancelling, and whoever used speakers sent everybody's
//! voice back.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use nnnoiseless::DenoiseState;

const FRAME_SIZE: usize = DenoiseState::FRAME_SIZE;

pub struct Voz {
    rnnoise: Box<DenoiseState<'static>>,
    limpo: [f32; FRAME_SIZE],
    ganho: GanhoAutomatico,
    suprime: bool,
}

impl Voz {
    pub fn nova(suprime: bool) -> Voz {
        Voz {
            rnnoise: DenoiseState::new(),
            limpo: [0.0; FRAME_SIZE],
            ganho: GanhoAutomatico::default(),
            suprime,
        }
    }

    /// 10 ms at 48 kHz, on the scale of an `i16`. Without suppression RNNoise
    /// still says what is voice, for the gain.
    pub fn trata(&mut self, quadro: &mut [f32]) {
        let voz = self.rnnoise.process_frame(&mut self.limpo, quadro);
        if self.suprime {
            quadro.copy_from_slice(&self.limpo);
        }
        self.ganho.processa(quadro, voz);
    }
}

/// For the microphone of every call, from now on.
pub fn define_supressao(ligada: bool) {
    let mut voz = Voz::nova(ligada);
    libwebrtc::native::set_mic_filter(Some(Box::new(move |quadro, taxa| {
        // The only rate RNNoise knows, and the one the platform records at.
        if taxa == 48_000 && quadro.len() == FRAME_SIZE {
            voz.trata(quadro);
        }
        registra(quadro);
    })));
}

static PICO: AtomicU32 = AtomicU32::new(0);

pub fn registra(quadro: &[f32]) {
    let pico = quadro.iter().fold(0f32, |p, s| p.max(s.abs()));
    // Plus one: zero is "nothing came in".
    PICO.fetch_max(pico.min(32768.0) as u32 + 1, Relaxed);
}

/// Loudest moment of the call's microphone since the last time somebody asked
/// (0 to 100, the meter's scale), also while muted. `None`: nothing came in.
pub fn nivel_do_mic() -> Option<f32> {
    let pico = PICO.swap(0, Relaxed).checked_sub(1)?;
    Some((pico as f32 / 32768.0).sqrt() * 100.0)
}

/// Automatic gain: WebRTC's own only lifts a quiet microphone by a few dB.
/// The gain only moves on frames RNNoise flags as voice; a soft limiter keeps
/// loud peaks from clipping.
struct GanhoAutomatico {
    ganho: f32,
}

impl Default for GanhoAutomatico {
    fn default() -> Self {
        Self { ganho: 2.0 }
    }
}

impl GanhoAutomatico {
    /// Speech RMS target, on the i16 scale (about -18 dBFS).
    const ALVO: f32 = 4000.0;
    const MAXIMO: f32 = 10.0;

    fn processa(&mut self, quadro: &mut [f32], voz: f32) {
        let rms = (quadro.iter().map(|s| s * s).sum::<f32>() / quadro.len() as f32).sqrt();
        if voz > 0.6 && rms > 50.0 {
            let desejado = (Self::ALVO / rms).clamp(1.0, Self::MAXIMO);
            // Fast to go down (a shout), slow to go up (about 1 s).
            let passo = if desejado < self.ganho { 0.3 } else { 0.01 };
            self.ganho += (desejado - self.ganho) * passo;
        }
        for s in quadro.iter_mut() {
            *s = limita(*s * self.ganho);
        }
    }
}

/// Linear up to 24000, then bends smoothly towards 32767 without clipping.
fn limita(x: f32) -> f32 {
    const JOELHO: f32 = 24000.0;
    const FOLGA: f32 = 32767.0 - JOELHO;
    let a = x.abs();
    if a <= JOELHO {
        return x;
    }
    let y = JOELHO + FOLGA * ((a - JOELHO) / FOLGA).tanh();
    y.copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seno(amplitude: f32) -> Vec<f32> {
        (0..FRAME_SIZE)
            .map(|i| amplitude * (i as f32 * 0.1).sin())
            .collect()
    }

    fn rms(q: &[f32]) -> f32 {
        (q.iter().map(|s| s * s).sum::<f32>() / q.len() as f32).sqrt()
    }

    #[test]
    fn voz_baixa_sobe_para_o_alvo() {
        let mut g = GanhoAutomatico::default();
        let mut q = seno(700.0);
        for _ in 0..500 {
            q = seno(700.0);
            g.processa(&mut q, 0.9);
        }
        let r = rms(&q);
        assert!((3500.0..4500.0).contains(&r), "rms {r}");
    }

    #[test]
    fn ruido_sem_voz_nao_mexe_no_ganho() {
        let mut g = GanhoAutomatico::default();
        for _ in 0..500 {
            g.processa(&mut seno(300.0), 0.1);
        }
        assert_eq!(g.ganho, 2.0);
    }

    #[test]
    fn grito_nao_estoura() {
        let mut g = GanhoAutomatico { ganho: 8.0 };
        let mut q = seno(20000.0);
        g.processa(&mut q, 0.9);
        assert!(q.iter().all(|s| s.abs() <= 32767.0));
        for _ in 0..20 {
            q = seno(20000.0);
            g.processa(&mut q, 0.9);
        }
        assert!(g.ganho < 1.5, "ganho {}", g.ganho);
    }
}
