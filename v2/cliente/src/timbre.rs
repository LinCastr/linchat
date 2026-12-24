//! Small stereo synthesizer behind every sound of the app: plucked notes with
//! decaying partials, filtered noise and a room, instead of bare waveforms.

use std::f32::consts::TAU;

pub const TAXA: u32 = 44_100;
const T: f32 = TAXA as f32;

/// A plucked or struck note: (frequency ratio, level, decay per second).
type Parciais = &'static [(f32, f32, f32)];

/// Warm wooden bar: the main voice of the app.
pub const MADEIRA: Parciais = &[
    (1.0, 1.0, 6.0),
    (2.0, 0.22, 9.0),
    (3.93, 0.20, 22.0),
    (9.1, 0.05, 50.0),
];
/// Glass bell: news coming from other people.
pub const VIDRO: Parciais = &[
    (1.0, 1.0, 7.0),
    (2.0, 0.35, 8.0),
    (2.76, 0.18, 14.0),
    (5.4, 0.08, 26.0),
];
/// Short and muffled: switches (microphone, headphones).
pub const ABAFADO: Parciais = &[(1.0, 1.0, 20.0), (2.0, 0.30, 32.0), (3.0, 0.08, 60.0)];
/// Low and long, to sit under a melody.
pub const GRAVE: Parciais = &[(1.0, 1.0, 2.6), (2.0, 0.30, 4.0), (3.0, 0.08, 8.0)];

/// Nylon string: rounder than the wooden bar, almost nothing above 2 kHz.
pub const CORDA: Parciais = &[
    (1.0, 1.0, 3.6),
    (2.0, 0.30, 5.5),
    (3.0, 0.10, 9.0),
    (4.0, 0.03, 14.0),
];
/// Electric piano: long, soft, with a faint bell at the start.
pub const PIANO: Parciais = &[
    (1.0, 1.0, 2.2),
    (2.0, 0.16, 3.2),
    (3.0, 0.05, 6.0),
    (7.0, 0.03, 26.0),
];

/// Cheap deterministic noise in [-1, 1].
pub struct Ruido(u32);

impl Ruido {
    pub fn novo(semente: u32) -> Self {
        Self(semente | 1)
    }

    pub fn proximo(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// One-pole low-pass; what it removes is the high-pass.
#[derive(Default)]
pub struct Filtro(f32);

impl Filtro {
    pub fn grave(&mut self, x: f32, corte: f32) -> f32 {
        self.0 += (1.0 - (-TAU * corte / T).exp()) * (x - self.0);
        self.0
    }

    pub fn agudo(&mut self, x: f32, corte: f32) -> f32 {
        x - self.grave(x, corte)
    }
}

/// Saw wave with a few slightly detuned copies, for brass and horns.
pub fn serra(freq: f32, t: f32) -> f32 {
    [0.994, 1.0, 1.007]
        .iter()
        .map(|d| (t * freq * d).fract() * 2.0 - 1.0)
        .sum::<f32>()
        / 3.0
}

/// Both channels of a sound being built.
pub struct Mesa {
    esq: Vec<f32>,
    dir: Vec<f32>,
}

impl Mesa {
    pub fn nova(segundos: f32) -> Self {
        let n = (segundos * T) as usize;
        Self {
            esq: vec![0.0; n],
            dir: vec![0.0; n],
        }
    }

    /// Mixes `f(t)` in for `dur` seconds from `inicio`. `lado` goes from -1
    /// (left) to 1 (right). The edges are always eased, so nothing clicks.
    pub fn soma(&mut self, inicio: f32, dur: f32, lado: f32, mut f: impl FnMut(f32) -> f32) {
        let i0 = (inicio * T) as usize;
        let (ge, gd) = ((1.0 - lado).min(1.0), (1.0 + lado).min(1.0));
        for k in 0..(dur * T) as usize {
            let t = k as f32 / T;
            let v = f(t) * (t / 0.002).min(1.0) * ((dur - t) / 0.008).min(1.0);
            if let (Some(e), Some(d)) = (self.esq.get_mut(i0 + k), self.dir.get_mut(i0 + k)) {
                *e += v * ge;
                *d += v * gd;
            }
        }
    }

    /// Everything above `corte` (Hz) gets gradually quieter.
    pub fn abafa(&mut self, corte: f32) {
        for canal in [&mut self.esq, &mut self.dir] {
            let mut filtro = Filtro::default();
            for x in canal.iter_mut() {
                *x = filtro.grave(*x, corte);
            }
        }
    }

    pub fn nota(&mut self, timbre: Parciais, freq: f32, inicio: f32, forca: f32, lado: f32) {
        // Until the slowest partial is 60 dB down.
        let lento = timbre.iter().map(|p| p.2).fold(f32::MAX, f32::min);
        self.soma(inicio, 6.9 / lento, lado, |t| {
            forca
                * timbre
                    .iter()
                    .map(|&(r, nivel, queda)| {
                        nivel * (TAU * freq * r * t).sin() * (-queda * t).exp()
                    })
                    .sum::<f32>()
        });
    }

    /// A small room (comb filters with damping, then all-passes).
    pub fn sala(&mut self, quanto: f32) {
        for (canal, desvio) in [(&mut self.esq, 0), (&mut self.dir, 23)] {
            let mut molhado = vec![0.0_f32; canal.len()];
            for atraso in [1557, 1617, 1491, 1422] {
                let n = atraso + desvio;
                let mut fila = vec![0.0_f32; n];
                let mut filtro = Filtro::default();
                for (i, (m, x)) in molhado.iter_mut().zip(canal.iter()).enumerate() {
                    let saida = fila[i % n];
                    *m += saida * 0.25;
                    fila[i % n] = x + filtro.grave(saida, 3800.0) * 0.72;
                }
            }
            for atraso in [225, 556] {
                let n = atraso + desvio;
                let mut fila = vec![0.0_f32; n];
                for (i, m) in molhado.iter_mut().enumerate() {
                    let guardado = fila[i % n];
                    let entra = *m + guardado * 0.5;
                    fila[i % n] = entra;
                    *m = guardado - entra * 0.5;
                }
            }
            for (x, m) in canal.iter_mut().zip(molhado) {
                *x += m * quanto;
            }
        }
    }

    /// 16-bit stereo WAV with the loudest sample at `pico`.
    pub fn wav(self, pico: f32) -> Vec<u8> {
        let maior = self
            .esq
            .iter()
            .chain(&self.dir)
            .fold(1e-6_f32, |m, x| m.max(x.abs()));
        let ganho = pico / maior;
        let dados = (self.esq.len() * 4) as u32;
        let mut w = Vec::with_capacity(44 + dados as usize);
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + dados).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&2u16.to_le_bytes()); // channels
        w.extend_from_slice(&TAXA.to_le_bytes());
        w.extend_from_slice(&(TAXA * 4).to_le_bytes());
        w.extend_from_slice(&4u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&dados.to_le_bytes());
        for (e, d) in self.esq.iter().zip(&self.dir) {
            for x in [e, d] {
                w.extend_from_slice(&((x * ganho * 32767.0) as i16).to_le_bytes());
            }
        }
        w
    }
}
