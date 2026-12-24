//! The microphone as the settings see it: input level, the "test the
//! microphone" playback, and the sensitivity below which nothing is sent.
//!
//! The level comes from a `linchat-audio microfone` of its own, so it works the
//! same inside and outside a call.

use std::process::Stdio;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use iced::futures::SinkExt as _;
use iced::futures::channel::mpsc::Sender;
use tokio::io::AsyncReadExt as _;

use crate::estado::Msg;

/// 10 ms at 48 kHz.
const QUADRO: usize = 480;
/// Frames that still pass after the voice falls below the level (300 ms).
const SOBRA: u8 = 30;

/// Lowest level that is sent, 0 to 100 (same scale as the meter). 0: everything.
static LIMIAR: AtomicU8 = AtomicU8::new(0);

/// For the call (`MicGate`, inside libwebrtc) and for the test (`Porta`).
pub fn define_limiar(limiar: Option<u8>) {
    let limiar = limiar.unwrap_or(0);
    LIMIAR.store(limiar, Relaxed);
    libwebrtc::native::set_mic_gate(limiar.into());
}

/// Peak on the meter's scale: square root, 0 to 100.
pub fn nivel(quadro: &[i16]) -> f32 {
    let pico = quadro.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    (f32::from(pico) / 32768.0).sqrt() * 100.0
}

/// Silences what is below the chosen sensitivity. Twin of `MicGate`
/// (`vendor/webrtc-sys/src/adm_proxy.cpp`).
pub struct Porta {
    aberta_por: u8,
    ganho: f32,
}

impl Default for Porta {
    fn default() -> Self {
        Porta {
            aberta_por: 0,
            ganho: 1.0,
        }
    }
}

impl Porta {
    pub fn passa(&mut self, quadro: &mut [i16]) {
        self.corta(quadro, LIMIAR.load(Relaxed).into());
    }

    fn corta(&mut self, quadro: &mut [i16], limiar: f32) {
        if nivel(quadro) >= limiar {
            self.aberta_por = SOBRA;
        } else {
            self.aberta_por = self.aberta_por.saturating_sub(1);
        }
        let alvo = if self.aberta_por > 0 { 1.0 } else { 0.0 };
        if alvo == 1.0 && self.ganho == 1.0 {
            return;
        }
        // Across the frame, or opening and closing would click.
        let passo = (alvo - self.ganho) / quadro.len() as f32;
        for (i, s) in quadro.iter_mut().enumerate() {
            *s = (f32::from(*s) * (self.ganho + passo * i as f32)) as i16;
        }
        self.ganho = alvo;
    }
}

/// What to listen to; the subscription restarts when it changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Escuta {
    pub alvo: Option<String>,
    /// Noise suppression, as in the call.
    pub suprime: bool,
    /// Plays the voice back.
    pub tocar: bool,
}

pub fn eventos(e: &Escuta) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let e = e.clone();
    iced::stream::channel(4, |mut saida: Sender<Msg>| async move {
        if let Err(erro) = le(&e, &mut saida).await {
            log::warn!("[escuta] {erro:#}");
        }
        let _ = saida.send(Msg::NivelMic(0.0)).await;
        std::future::pending::<()>().await;
    })
}

type Microfone = (tokio::process::Child, tokio::process::ChildStdout);

/// `None` or "default": whatever the system uses.
fn abre(alvo: Option<&str>) -> anyhow::Result<Microfone> {
    use anyhow::Context as _;
    let bin = crate::portal_tela::acha_linchat_audio().context("sem linchat-audio")?;
    let mut cmd = tokio::process::Command::new(bin);
    cmd.arg("microfone");
    if let Some(a) = alvo.filter(|a| !a.starts_with("default")) {
        cmd.args(["--alvo", a]);
    }
    let mut filho = cmd.stdout(Stdio::piped()).kill_on_drop(true).spawn()?;
    let mic = filho.stdout.take().context("stdout")?;
    Ok((filho, mic))
}

/// The microphone of whoever is alone in a call, or muted: WebRTC only opens it
/// when it has something to send, and the green ring and "you are talking while
/// muted" need the level.
/// `ruido::nivel_do_mic` has the level. Never ends by itself.
pub async fn sozinho() {
    loop {
        let cfg = crate::dispositivos::carrega_config();
        let mut voz = crate::ruido::Voz::nova(cfg.supressao_ruido);
        match abre(cfg.entrada_nome.as_deref()) {
            Ok((_filho, mut mic)) => {
                let mut porta = Porta::default();
                let mut bytes = [0u8; QUADRO * 2];
                while mic.read_exact(&mut bytes).await.is_ok() {
                    let mut quadro = [0i16; QUADRO];
                    for (s, b) in quadro.iter_mut().zip(bytes.as_chunks::<2>().0) {
                        *s = i16::from_le_bytes(*b);
                    }
                    porta.passa(&mut quadro);
                    let mut q = quadro.map(f32::from);
                    voz.trata(&mut q);
                    crate::ruido::registra(&q);
                }
            }
            Err(e) => log::warn!("[escuta] {e:#}"),
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

async fn le(e: &Escuta, saida: &mut Sender<Msg>) -> anyhow::Result<()> {
    let (_filho, mut mic) = abre(e.alvo.as_deref())?;
    let mut volta = e.tocar.then(crate::som::Volta::abre).flatten();
    let mut bytes = [0u8; QUADRO * 2];
    let mut quadro = [0i16; QUADRO];
    let (mut porta, mut pico, mut n) = (Porta::default(), 0f32, 0);
    let mut voz = crate::ruido::Voz::nova(e.suprime);
    while mic.read_exact(&mut bytes).await.is_ok() {
        for (s, b) in quadro.iter_mut().zip(bytes.as_chunks::<2>().0) {
            *s = i16::from_le_bytes(*b);
        }
        // The level is what came in, not what the sensitivity lets through.
        pico = pico.max(nivel(&quadro));
        if let Some(v) = &mut volta {
            porta.passa(&mut quadro);
            let mut q = quadro.map(f32::from);
            voz.trata(&mut q);
            v.toca(&q.map(|s| s as i16));
        }
        n += 1;
        if n == 5 {
            saida.send(Msg::NivelMic(pico)).await?;
            (pico, n) = (0.0, 0);
        }
    }
    anyhow::bail!("o microfone parou")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_passa_acima_do_limiar() {
        let (alto, baixo) = ([8000i16; QUADRO], [300i16; QUADRO]);
        let mut p = Porta::default();
        let mut q = baixo;
        p.corta(&mut q, 0.0);
        assert_eq!(q, baixo, "automática: passa tudo");
        // Quiet from the start: fades out and then nothing.
        p = Porta::default();
        p.corta(&mut q, 30.0);
        p.corta(&mut q, 30.0);
        assert_eq!(q, [0; QUADRO]);
        // A voice opens it at once and the tail of the word still passes.
        q = alto;
        p.corta(&mut q, 30.0);
        assert!(q[QUADRO - 1] > 7900);
        for i in 0..SOBRA - 1 {
            q = baixo;
            p.corta(&mut q, 30.0);
            assert_eq!(q, baixo, "cortou o fim da palavra em {i}");
        }
        q = baixo;
        p.corta(&mut q, 30.0);
        q = baixo;
        p.corta(&mut q, 30.0);
        assert_eq!(q, [0; QUADRO]);
    }
}
