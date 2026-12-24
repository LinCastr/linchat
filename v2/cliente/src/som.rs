//! Módulo de síntese de áudio e reprodução para o Soundboard (A2).
//!
//! Os sons são sintetizados diretamente em memória em formato WAV PCM (16-bit, 44.1kHz)
//! sem depender de arquivos externos pesados ou de bibliotecas C conflitantes com o libwebrtc.

use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::timbre::{ABAFADO, Filtro, GRAVE, MADEIRA, Mesa, Ruido, TAXA, VIDRO, serra};

/// Lista dos sons disponíveis no soundboard da sala.
pub const SONS: &[(&str, &str)] = &[
    ("buzina", "Buzina"),
    ("tambor", "Rufar"),
    ("rimshot", "Ba dum tss"),
    ("moeda", "Moeda"),
    ("erro", "Errou"),
    ("fanfarra", "Fanfarra"),
    ("laser", "Laser"),
    ("pop", "Pop"),
    ("apito", "Apito"),
    ("batida", "Batida"),
];

/// Volume padrão de quem solta o som (0–100).
pub const VOLUME_PADRAO: u8 = 40;
/// Ganho máximo (volume 100): os sons sintetizados chegavam a ~0,6 de pico,
/// altos demais perto de uma voz. Com isto o teto fica bem abaixo disso.
const GANHO_MAXIMO: f32 = 0.5;

/// Escala as amostras (i16 little-endian, depois do cabeçalho de 44 bytes) pelo
/// ganho que corresponde ao volume (0–100).
pub fn aplica_volume(wav: &mut [u8], volume: u8) {
    let ganho = f32::from(volume.min(100)) / 100.0 * GANHO_MAXIMO;
    let (pares, _) = wav.get_mut(44..).unwrap_or(&mut []).as_chunks_mut::<2>();
    for par in pares {
        let v = i16::from_le_bytes(*par);
        let novo = (f32::from(v) * ganho).round() as i16;
        *par = novo.to_le_bytes();
    }
}

/// Sintetiza um som específico pelo identificador, retornando os bytes WAV completos.
pub fn sintetiza_som(id: &str) -> Option<Vec<u8>> {
    let mut m;
    let sala = match id {
        // Stadium horn: three short blasts and a long one.
        "buzina" => {
            m = Mesa::nova(1.7);
            for (inicio, dur) in [(0.0, 0.11), (0.16, 0.11), (0.32, 0.11), (0.48, 0.75)] {
                let mut f = Filtro::default();
                m.soma(inicio, dur, 0.0, |t| {
                    let subida = 1.0 - 0.05 * (-t * 45.0).exp();
                    let corneta = serra(466.2 * subida, t) + 0.8 * serra(587.3 * subida, t);
                    f.grave((corneta * 1.8).tanh(), 3200.0)
                });
            }
            0.25
        }
        // Snare roll that swells into a crash.
        "tambor" => {
            m = Mesa::nova(2.4);
            let mut r = Ruido::novo(7);
            for i in 0..26 {
                let forca = 0.18 + 0.5 * (i as f32 / 25.0).powi(2);
                let lado = if i % 2 == 0 { -0.25 } else { 0.25 };
                caixa(&mut m, &mut r, i as f32 * 0.045, forca, lado);
            }
            bumbo(&mut m, 1.2, 1.0);
            prato(&mut m, &mut r, 1.2, 1.1, 0.6);
            0.18
        }
        // Ba dum tss.
        "rimshot" => {
            m = Mesa::nova(1.5);
            let mut r = Ruido::novo(11);
            tom(&mut m, 0.0, 190.0, -0.3);
            tom(&mut m, 0.17, 130.0, 0.3);
            bumbo(&mut m, 0.42, 0.7);
            prato(&mut m, &mut r, 0.42, 0.9, 0.55);
            0.15
        }
        "moeda" => {
            m = Mesa::nova(1.2);
            m.nota(VIDRO, 987.77, 0.0, 0.7, -0.1);
            m.nota(VIDRO, 1318.51, 0.085, 1.0, 0.1);
            m.nota(VIDRO, 2637.02, 0.085, 0.25, 0.3);
            0.18
        }
        // Two flat, low buzzes.
        "erro" => {
            m = Mesa::nova(0.9);
            for (inicio, dur, freq) in [(0.0, 0.16, 196.0), (0.21, 0.42, 147.0)] {
                let mut f = Filtro::default();
                m.soma(inicio, dur, 0.0, |t| {
                    f.grave(serra(freq, t) + serra(freq * 1.06, t), 1100.0)
                });
            }
            0.10
        }
        // Brass: ta-ta-ta-taaa, ending on the full chord.
        "fanfarra" => {
            m = Mesa::nova(2.3);
            let mut metal = |inicio: f32, dur: f32, freq: f32, lado: f32| {
                let mut f = Filtro::default();
                m.soma(inicio, dur, lado, |t| {
                    let brilho =
                        700.0 + 2600.0 * (t / 0.05).min(1.0) * (0.45 + 0.55 * (-t * 3.0).exp());
                    let vibrato =
                        1.0 + 0.004 * (std::f32::consts::TAU * 5.5 * t).sin() * (t * 2.0).min(1.0);
                    f.grave(serra(freq * vibrato, t), brilho) * (1.0 - 0.35 * t / dur)
                });
            };
            for inicio in [0.0, 0.14, 0.28] {
                metal(inicio, 0.11, 392.0, 0.0);
                metal(inicio, 0.11, 493.88, 0.3);
            }
            for (freq, lado) in [(392.0, -0.4), (523.25, 0.0), (659.25, 0.4), (783.99, 0.1)] {
                metal(0.44, 1.05, freq, lado);
            }
            0.32
        }
        "laser" => {
            m = Mesa::nova(0.9);
            for (inicio, lado) in [(0.0, -0.5), (0.17, 0.5)] {
                let mut fase = 0.0_f32;
                m.soma(inicio, 0.24, lado, |t| {
                    let freq = 180.0 + 2600.0 * (-t * 16.0).exp();
                    fase = (fase + freq / TAXA as f32).fract();
                    let onda = (std::f32::consts::TAU * fase).sin();
                    (onda * 2.5).tanh() * (-t * 9.0).exp()
                });
            }
            0.25
        }
        // A bubble: quick rise in pitch.
        "pop" => {
            m = Mesa::nova(0.45);
            let mut fase = 0.0_f32;
            m.soma(0.0, 0.12, 0.0, |t| {
                let freq = 320.0 + 900.0 * (t / 0.06).min(1.0).powi(2);
                fase += freq / TAXA as f32;
                (std::f32::consts::TAU * fase).sin() * (-t * 28.0).exp()
            });
            0.12
        }
        // Referee whistle: two close tones chopped by the pea.
        "apito" => {
            m = Mesa::nova(1.3);
            for (inicio, dur) in [(0.0, 0.14), (0.2, 0.62)] {
                let mut r = Ruido::novo(3);
                let mut f = Filtro::default();
                m.soma(inicio, dur, 0.0, |t| {
                    let tau = std::f32::consts::TAU;
                    let bolinha = 0.65 + 0.35 * (tau * 38.0 * t).sin();
                    let tom = (tau * 2350.0 * t).sin() + 0.7 * (tau * 2510.0 * t).sin();
                    tom * bolinha + f.agudo(r.proximo(), 2500.0) * 0.18
                });
            }
            0.20
        }
        // Heartbeat, twice.
        "batida" => {
            m = Mesa::nova(1.9);
            for inicio in [0.0, 0.85] {
                bumbo(&mut m, inicio, 1.0);
                bumbo(&mut m, inicio + 0.2, 0.7);
            }
            0.06
        }
        _ => return None,
    };
    m.sala(sala);
    // Sustained sounds are much louder than plucked ones at the same peak.
    Some(m.wav(match id {
        "buzina" | "apito" => 0.28,
        "laser" => 0.42,
        _ => 0.6,
    }))
}

fn bumbo(m: &mut Mesa, inicio: f32, forca: f32) {
    let mut fase = 0.0_f32;
    m.soma(inicio, 0.4, 0.0, |t| {
        fase += (52.0 + 110.0 * (-t * 38.0).exp()) / TAXA as f32;
        let corpo = (std::f32::consts::TAU * fase).sin();
        // A little saturation, so small speakers still hear it.
        (corpo * 1.6).tanh() * (-t * 9.0).exp() * forca
    });
}

fn tom(m: &mut Mesa, inicio: f32, freq: f32, lado: f32) {
    let mut fase = 0.0_f32;
    m.soma(inicio, 0.32, lado, |t| {
        fase += freq * (1.0 + 0.5 * (-t * 30.0).exp()) / TAXA as f32;
        (std::f32::consts::TAU * fase).sin() * (-t * 13.0).exp()
    });
}

fn caixa(m: &mut Mesa, r: &mut Ruido, inicio: f32, forca: f32, lado: f32) {
    let mut f = Filtro::default();
    m.soma(inicio, 0.12, lado, |t| {
        let esteira = f.agudo(r.proximo(), 1400.0) * (-t * 34.0).exp();
        let pele = (std::f32::consts::TAU * 195.0 * t).sin() * (-t * 45.0).exp();
        (esteira * 0.8 + pele * 0.6) * forca
    });
}

fn prato(m: &mut Mesa, r: &mut Ruido, inicio: f32, dur: f32, forca: f32) {
    let (mut fe, mut fd) = (Filtro::default(), Filtro::default());
    m.soma(inicio, dur, -0.4, |t| {
        fe.agudo(r.proximo(), 5200.0) * (-t * 4.5).exp() * forca
    });
    m.soma(inicio, dur, 0.4, |t| {
        fd.agudo(r.proximo(), 6000.0) * (-t * 5.0).exp() * forca
    });
}

/// My own voice back, in the microphone test: a WAV that never ends.
pub struct Volta(Child);

impl Volta {
    pub fn abre() -> Option<Volta> {
        let mut filho = abre_tocador()?;
        let mut cabeca = Vec::with_capacity(44);
        cabeca.extend(b"RIFF\xff\xff\xff\x7fWAVEfmt \x10\0\0\0\x01\0\x01\0");
        cabeca.extend(48_000u32.to_le_bytes());
        cabeca.extend(96_000u32.to_le_bytes());
        cabeca.extend(b"\x02\0\x10\0data\xdb\xff\xff\x7f");
        filho.stdin.as_mut()?.write_all(&cabeca).ok()?;
        Some(Volta(filho))
    }

    /// 48 kHz mono.
    pub fn toca(&mut self, quadro: &[i16]) {
        let bytes: Vec<u8> = quadro.iter().flat_map(|s| s.to_le_bytes()).collect();
        if let Some(e) = &mut self.0.stdin {
            let _ = e.write_all(&bytes);
        }
    }
}

impl Drop for Volta {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// O tocador de áudio do sistema, lendo um WAV da entrada padrão.
fn abre_tocador() -> Option<Child> {
    [
        ("pw-play", &["-"][..]),
        ("paplay", &["--client-name=linchat-som"][..]),
        ("aplay", &["-q", "-"][..]),
    ]
    .iter()
    .find_map(|(cmd, args)| {
        Command::new(cmd)
            .args(*args)
            // Marks the app's own sounds, so that sharing the whole PC's audio
            // leaves them out (`linchat-audio`, `SONS_DO_APP`).
            .env("PIPEWIRE_PROPS", "{ application.name = linchat-som }")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
    })
}

/// Envia o buffer WAV para o tocador de áudio do sistema.
pub fn reproduz_wav(wav: &[u8]) {
    if let Some(mut filho) = abre_tocador() {
        if let Some(mut entrada) = filho.stdin.take() {
            let _ = entrada.write_all(wav);
        }
        let _ = filho.wait();
    }
}

/// Which side of the call is hearing the ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toque {
    /// Somebody is calling me: a melody.
    Recebendo,
    /// I am calling and nobody answered yet: two soft notes and a pause.
    Chamando,
}

/// Melody of a received call, picked in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Melodia {
    #[default]
    Dedilhado,
    Marimba,
    Piano,
    Discreto,
}

impl Melodia {
    pub const TODAS: [Melodia; 4] = [
        Melodia::Dedilhado,
        Melodia::Marimba,
        Melodia::Piano,
        Melodia::Discreto,
    ];
}

impl std::fmt::Display for Melodia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Melodia::Dedilhado => "Dedilhado",
            Melodia::Marimba => "Marimba",
            Melodia::Piano => "Piano elétrico",
            Melodia::Discreto => "Discreto",
        })
    }
}

// Notes of the rings, in Hz. All of them sit below 600 Hz on purpose: the ear
// tires quickly of anything that repeats around 2-4 kHz.
const RE3: f32 = 146.83;
const SOL3: f32 = 196.0;
const LA3: f32 = 220.0;
const SI3: f32 = 246.94;
const DOS4: f32 = 277.18;
const RE4: f32 = 293.66;
const MI4: f32 = 329.63;
const FAS4: f32 = 369.99;
const SOL4: f32 = 392.0;
const LA4: f32 = 440.0;
const SI4: f32 = 493.88;

/// One lap of the ring, played in a loop: a phrase and then a pause.
pub fn sintetiza_toque(qual: Toque, melodia: Melodia) -> Vec<u8> {
    use crate::timbre::{CORDA, PIANO};
    let (voz, passo, volta, notas): (_, f32, f32, &[(f32, f32, f32)]) = match (qual, melodia) {
        // (step, note, strength)
        (Toque::Chamando, _) => (
            PIANO,
            0.42,
            4.0,
            &[
                (0.0, RE3, 0.35),
                (0.0, LA3, 0.7),
                (0.0, RE4, 0.6),
                (1.0, RE4, 0.45),
                (1.0, FAS4, 0.6),
            ],
        ),
        (_, Melodia::Dedilhado) => (
            CORDA,
            0.2,
            3.0,
            &[
                (0.0, RE3, 0.7),
                (0.0, RE4, 0.8),
                (1.0, LA4, 0.7),
                (2.0, FAS4, 0.8),
                (3.5, MI4, 0.75),
                (4.5, FAS4, 0.6),
            ],
        ),
        (_, Melodia::Marimba) => (
            MADEIRA,
            0.19,
            4.4,
            &[
                (0.0, RE4, 0.9),
                (1.0, FAS4, 0.7),
                (2.0, LA4, 0.85),
                (4.0, FAS4, 0.6),
                (5.0, SI4, 0.85),
                (7.0, LA4, 0.6),
                (8.0, SOL4, 0.85),
                (10.0, MI4, 0.7),
                (11.0, FAS4, 0.85),
                (13.0, RE4, 0.8),
            ],
        ),
        (_, Melodia::Piano) => (
            PIANO,
            0.24,
            5.2,
            &[
                (0.0, RE3, 0.7),
                (0.1, LA3, 0.5),
                (0.2, DOS4, 0.5),
                (0.3, FAS4, 0.6),
                (3.0, LA4, 0.5),
                (4.5, MI4, 0.5),
                (8.0, SOL3, 0.7),
                (8.1, SI3, 0.5),
                (8.2, RE4, 0.5),
                (8.3, FAS4, 0.6),
            ],
        ),
        (_, Melodia::Discreto) => (
            CORDA,
            0.26,
            3.8,
            &[
                (0.0, RE4, 0.8),
                (1.0, LA4, 0.6),
                (5.0, RE4, 0.7),
                (6.0, FAS4, 0.55),
            ],
        ),
    };
    let mut m = Mesa::nova(volta);
    for (i, &(quando, freq, forca)) in notas.iter().enumerate() {
        let lado = if i % 2 == 0 { -0.25 } else { 0.25 };
        m.nota(voz, freq, quando * passo, forca, lado);
    }
    m.sala(0.3);
    m.abafa(2600.0);
    m.wav(match (qual, melodia) {
        (Toque::Chamando, _) => 0.32,
        (_, Melodia::Discreto) => 0.36,
        _ => 0.5,
    })
}

/// Toca o toque em laço até ser largado (o `Drop` para).
pub struct ToqueSonoro {
    pub qual: Toque,
    parar: Arc<AtomicBool>,
    /// The player running now: answering has to cut it, not wait for the lap.
    tocador: Arc<Mutex<Option<Child>>>,
}

impl ToqueSonoro {
    /// `uma_vez` plays a single lap (listening to it in the settings).
    pub fn inicia(qual: Toque, melodia: Melodia, volume: u8, uma_vez: bool) -> Self {
        let parar = Arc::new(AtomicBool::new(false));
        let tocador = Arc::new(Mutex::new(None));
        let (flag, atual) = (parar.clone(), tocador.clone());
        std::thread::spawn(move || {
            let mut wav = sintetiza_toque(qual, melodia);
            aplica_volume(&mut wav, volume);
            while !flag.load(Ordering::Relaxed) {
                let Some(mut filho) = abre_tocador() else {
                    return;
                };
                let entrada = filho.stdin.take();
                *atual.lock().unwrap() = Some(filho);
                // Dropped between the check above and now: nobody else kills it.
                if flag.load(Ordering::Relaxed) {
                    mata(&atual);
                    return;
                }
                if let Some(mut e) = entrada {
                    let _ = e.write_all(&wav);
                }
                // Polling, not `wait`: that would hold the lock `Drop` needs.
                while atual
                    .lock()
                    .unwrap()
                    .as_mut()
                    .is_some_and(|f| matches!(f.try_wait(), Ok(None)))
                {
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
                if uma_vez {
                    return;
                }
            }
        });
        Self {
            qual,
            parar,
            tocador,
        }
    }
}

fn mata(tocador: &Mutex<Option<Child>>) {
    if let Some(mut f) = tocador.lock().unwrap().take() {
        let _ = f.kill();
        let _ = f.wait();
    }
}

impl Drop for ToqueSonoro {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        mata(&self.tocador);
    }
}

/// Sons de retorno da interface: só quem fez a ação (ou recebeu o aviso)
/// ouve, nunca vão para a chamada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retorno {
    MicMudo,
    MicAberto,
    FoneDesligado,
    FoneLigado,
    EntrouNaChamada,
    SaiuDaChamada,
    TelaIniciada,
    TelaParada,
    OutroTransmite,
    OutroFechouTransmissao,
    AlguemAssiste,
    AlguemParouDeAssistir,
    OutroEntrou,
    OutroSaiu,
    /// A message arrived in a conversation that is not on screen.
    Mensagem,
    /// Chess: a piece on the board, a capture, a check, the end of the game.
    XadrezLance,
    XadrezCaptura,
    XadrezXeque,
    XadrezFim,
    /// A brilliant move in the review of a game.
    XadrezBrilhante,
}

/// (instrument, frequency, start, strength).
type Nota = (&'static [(f32, f32, f32)], f32, f32, f32);

/// My own actions sound wooden and warm; other people's, like glass. Turning on
/// goes up, turning off comes back down.
fn notas_do_retorno(r: Retorno) -> &'static [Nota] {
    match r {
        Retorno::MicMudo => &[(ABAFADO, 587.33, 0.0, 0.8), (ABAFADO, 392.0, 0.075, 1.0)],
        Retorno::MicAberto => &[(ABAFADO, 392.0, 0.0, 0.8), (ABAFADO, 587.33, 0.075, 1.0)],
        Retorno::FoneDesligado => &[
            (ABAFADO, 493.88, 0.0, 0.8),
            (ABAFADO, 369.99, 0.07, 0.9),
            (ABAFADO, 246.94, 0.14, 1.0),
        ],
        Retorno::FoneLigado => &[
            (ABAFADO, 246.94, 0.0, 0.8),
            (ABAFADO, 369.99, 0.07, 0.9),
            (ABAFADO, 493.88, 0.14, 1.0),
        ],
        Retorno::EntrouNaChamada => &[
            (GRAVE, 146.83, 0.0, 0.35),
            (MADEIRA, 587.33, 0.0, 0.8),
            (MADEIRA, 739.99, 0.08, 0.8),
            (MADEIRA, 1174.66, 0.16, 1.0),
        ],
        Retorno::SaiuDaChamada => &[
            (MADEIRA, 880.0, 0.0, 0.8),
            (MADEIRA, 587.33, 0.09, 0.8),
            (MADEIRA, 440.0, 0.18, 0.9),
            (GRAVE, 146.83, 0.18, 0.3),
        ],
        Retorno::TelaIniciada => &[
            (MADEIRA, 440.0, 0.0, 0.7),
            (MADEIRA, 659.25, 0.07, 0.8),
            (MADEIRA, 880.0, 0.14, 0.9),
            (VIDRO, 1318.51, 0.21, 0.6),
        ],
        Retorno::TelaParada => &[
            (MADEIRA, 880.0, 0.0, 0.8),
            (MADEIRA, 659.25, 0.07, 0.8),
            (MADEIRA, 440.0, 0.14, 0.9),
        ],
        Retorno::OutroTransmite => &[
            (VIDRO, 880.0, 0.0, 0.8),
            (VIDRO, 1108.73, 0.09, 0.8),
            (VIDRO, 1318.51, 0.18, 1.0),
        ],
        Retorno::OutroFechouTransmissao => &[(VIDRO, 1318.51, 0.0, 0.8), (VIDRO, 880.0, 0.11, 0.9)],
        Retorno::AlguemAssiste => &[(VIDRO, 1174.66, 0.0, 0.7), (VIDRO, 1760.0, 0.06, 0.8)],
        Retorno::AlguemParouDeAssistir => &[(VIDRO, 1760.0, 0.0, 0.6), (VIDRO, 1174.66, 0.06, 0.8)],
        Retorno::OutroEntrou => &[(MADEIRA, 587.33, 0.0, 0.8), (VIDRO, 880.0, 0.09, 0.9)],
        Retorno::OutroSaiu => &[(MADEIRA, 880.0, 0.0, 0.7), (MADEIRA, 587.33, 0.09, 0.9)],
        Retorno::Mensagem => &[(VIDRO, 1174.66, 0.0, 0.8), (VIDRO, 1567.98, 0.07, 0.7)],
        Retorno::XadrezLance => &[(ABAFADO, 207.65, 0.0, 1.0), (ABAFADO, 622.25, 0.0, 0.3)],
        Retorno::XadrezCaptura => &[
            (ABAFADO, 311.13, 0.0, 0.9),
            (ABAFADO, 932.33, 0.0, 0.35),
            (ABAFADO, 174.61, 0.045, 1.0),
        ],
        Retorno::XadrezXeque => &[
            (ABAFADO, 207.65, 0.0, 1.0),
            (MADEIRA, 880.0, 0.05, 0.6),
            (MADEIRA, 1174.66, 0.12, 0.6),
        ],
        Retorno::XadrezFim => &[
            (ABAFADO, 207.65, 0.0, 0.8),
            (MADEIRA, 523.25, 0.14, 0.7),
            (MADEIRA, 659.25, 0.24, 0.7),
            (MADEIRA, 783.99, 0.34, 0.8),
            (GRAVE, 130.81, 0.34, 0.35),
        ],
        Retorno::XadrezBrilhante => &[
            (ABAFADO, 207.65, 0.0, 1.0),
            (VIDRO, 1046.5, 0.16, 0.6),
            (VIDRO, 1318.51, 0.23, 0.6),
            (VIDRO, 1567.98, 0.30, 0.65),
            (VIDRO, 2093.0, 0.37, 0.7),
        ],
    }
}

pub fn sintetiza_retorno(r: Retorno) -> Vec<u8> {
    let mut m = Mesa::nova(1.1);
    for &(timbre, freq, inicio, forca) in notas_do_retorno(r) {
        m.nota(timbre, freq, inicio, forca, 0.0);
    }
    m.sala(0.16);
    m.wav(0.5)
}

/// Estado da minha chamada, para decidir qual retorno tocar numa mudança.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EstadoPropio {
    pub na_chamada: bool,
    pub mudo: bool,
    pub surdo: bool,
    pub apresentando: bool,
}

/// Retornos devidos pela mudança `antes` → `depois`. Surdo também muta o
/// microfone, então a mudança de fone vale pelas duas.
pub fn retornos_da_mudanca(antes: EstadoPropio, depois: EstadoPropio) -> Vec<Retorno> {
    let mut v = Vec::new();
    if antes.na_chamada != depois.na_chamada {
        v.push(if depois.na_chamada {
            Retorno::EntrouNaChamada
        } else {
            Retorno::SaiuDaChamada
        });
        return v;
    }
    if antes.surdo != depois.surdo {
        v.push(if depois.surdo {
            Retorno::FoneDesligado
        } else {
            Retorno::FoneLigado
        });
    } else if antes.mudo != depois.mudo {
        v.push(if depois.mudo {
            Retorno::MicMudo
        } else {
            Retorno::MicAberto
        });
    }
    if antes.apresentando != depois.apresentando {
        v.push(if depois.apresentando {
            Retorno::TelaIniciada
        } else {
            Retorno::TelaParada
        });
    }
    v
}

/// Retorno devido à mudança de quem transmite a tela (fora eu) entre duas
/// listas de pessoas: começou, ou parou sem sair da chamada.
pub fn retorno_de_transmissao_alheia(
    antes: &[crate::sala::Pessoa],
    depois: &[crate::sala::Pessoa],
) -> Option<Retorno> {
    let mudou = |quer: bool| {
        depois.iter().any(|n| {
            !n.eu
                && n.apresentando == quer
                && antes.iter().any(|a| a.id == n.id && a.apresentando != quer)
        })
    };
    if mudou(true) {
        Some(Retorno::OutroTransmite)
    } else if mudou(false) {
        Some(Retorno::OutroFechouTransmissao)
    } else {
        None
    }
}

/// Alguém (fora eu) entrou ou saiu da chamada entre duas listas de pessoas.
/// Só conta quem está na chamada, não quem só olha a conversa (espectador).
pub fn retorno_de_chegada(
    antes: &[crate::sala::Pessoa],
    depois: &[crate::sala::Pessoa],
) -> Option<Retorno> {
    let na_chamada =
        |l: &[crate::sala::Pessoa], id: &str| l.iter().any(|p| p.id == id && !p.espectador);
    if depois
        .iter()
        .any(|p| !p.eu && !p.espectador && !na_chamada(antes, &p.id))
    {
        Some(Retorno::OutroEntrou)
    } else if antes
        .iter()
        .any(|p| !p.eu && !p.espectador && !na_chamada(depois, &p.id))
    {
        Some(Retorno::OutroSaiu)
    } else {
        None
    }
}

/// Toca um som de retorno em segundo plano, no volume dos efeitos.
pub fn toca_retorno(r: Retorno, volume: u8) {
    std::thread::spawn(move || {
        let mut wav = sintetiza_retorno(r);
        aplica_volume(&mut wav, volume);
        reproduz_wav(&wav);
    });
}

/// Reproduz um som do soundboard em segundo plano.
pub fn toca_som(id: &str, volume: u8) {
    let id_str = id.to_string();
    std::thread::spawn(move || {
        if let Some(mut wav) = sintetiza_som(&id_str) {
            aplica_volume(&mut wav, volume);
            reproduz_wav(&wav);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav_de(amostras: [i16; 3]) -> Vec<u8> {
        let mut w = vec![0; 44];
        w.extend(amostras.iter().flat_map(|a| a.to_le_bytes()));
        w
    }

    /// Length in the header matches the data, and it is neither silent nor clipped.
    fn confere(w: &[u8]) {
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[36..40], b"data");
        let dados = u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize;
        assert_eq!(dados, w.len() - 44);
        let pico = w[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i32::from(i16::from_le_bytes(*c)).abs())
            .max();
        assert!((8000..21000).contains(&pico.unwrap()), "pico {pico:?}");
    }

    #[test]
    fn os_dois_toques_sao_wavs_validos_e_diferentes() {
        let (a, b) = (
            sintetiza_toque(Toque::Recebendo, Melodia::default()),
            sintetiza_toque(Toque::Chamando, Melodia::default()),
        );
        confere(&a);
        confere(&b);
        assert_ne!(a, b);
        for m in Melodia::TODAS {
            let w = sintetiza_toque(Toque::Recebendo, m);
            confere(&w);
            // The lap ends in near silence, so the loop has no click.
            let fim = w[w.len() - 400..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|x| i16::from_le_bytes(*x).unsigned_abs())
                .max();
            assert!(fim < Some(200), "{m}: {fim:?}");
        }
    }

    /// Writes every sound to `$SONS_EM`, to listen to or measure them.
    #[test]
    #[ignore]
    fn grava_todos() {
        let pasta = std::path::PathBuf::from(std::env::var("SONS_EM").unwrap());
        let grava = |nome: &str, w: Vec<u8>| std::fs::write(pasta.join(nome), w).unwrap();
        for m in Melodia::TODAS {
            let w = sintetiza_toque(Toque::Recebendo, m);
            grava(&format!("toque-{m:?}.wav").to_lowercase(), w);
        }
        grava(
            "toque-chamando.wav",
            sintetiza_toque(Toque::Chamando, Melodia::default()),
        );
        for (id, _) in SONS {
            grava(&format!("sb-{id}.wav"), sintetiza_som(id).unwrap());
        }
        use Retorno::*;
        for r in [
            MicMudo,
            MicAberto,
            FoneDesligado,
            FoneLigado,
            EntrouNaChamada,
            SaiuDaChamada,
            TelaIniciada,
            TelaParada,
            OutroTransmite,
            OutroEntrou,
            OutroSaiu,
            AlguemAssiste,
            Mensagem,
            XadrezBrilhante,
        ] {
            grava(&format!("r-{r:?}.wav"), sintetiza_retorno(r));
        }
    }

    /// Answering has to silence the ring right away, not at the end of the lap.
    #[test]
    #[ignore]
    fn largar_o_toque_corta_o_som() {
        let t = ToqueSonoro::inicia(Toque::Recebendo, Melodia::default(), 1, false);
        std::thread::sleep(std::time::Duration::from_millis(900));
        assert!(t.tocador.lock().unwrap().is_some());
        let inicio = std::time::Instant::now();
        let tocador = t.tocador.clone();
        drop(t);
        assert!(inicio.elapsed().as_millis() < 100);
        assert!(tocador.lock().unwrap().is_none());
    }

    #[test]
    fn testa_sintese_de_todos_os_sons_gera_wav_valido() {
        for &(id, _) in SONS {
            let wav_opt = sintetiza_som(id);
            assert!(wav_opt.is_some(), "Som {id} deve sintetizar com sucesso");
            let wav = wav_opt.unwrap();
            assert!(wav.len() > 44, "WAV deve ter mais que o cabeçalho");
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
        }
    }

    #[test]
    fn volume_escala_as_amostras_e_zero_silencia() {
        let mut w = wav_de([16383, -16383, 32767]);
        let original = w.clone();
        aplica_volume(&mut w, 0);
        assert!(w[44..].iter().all(|&b| b == 0));
        let mut w2 = original.clone();
        aplica_volume(&mut w2, 100);
        let amostra = |b: &[u8], i: usize| i16::from_le_bytes([b[44 + 2 * i], b[45 + 2 * i]]);
        // 100% = GANHO_MAXIMO (0,5) do original.
        let esperado = (f32::from(amostra(&original, 2)) * GANHO_MAXIMO).round() as i16;
        assert_eq!(amostra(&w2, 2), esperado);
        // 50% é metade de 100%.
        let mut w3 = original;
        aplica_volume(&mut w3, 50);
        assert!((i32::from(amostra(&w3, 2)) * 2 - i32::from(esperado)).abs() <= 1);
    }

    #[test]
    fn retornos_sao_wav_validos_e_distintos() {
        use Retorno::*;
        let todos = [
            MicMudo,
            MicAberto,
            FoneDesligado,
            FoneLigado,
            EntrouNaChamada,
            SaiuDaChamada,
            TelaIniciada,
            TelaParada,
            OutroTransmite,
            OutroFechouTransmissao,
            AlguemAssiste,
            AlguemParouDeAssistir,
            OutroEntrou,
            OutroSaiu,
            Mensagem,
            XadrezBrilhante,
        ];
        let wavs: Vec<_> = todos.iter().map(|r| sintetiza_retorno(*r)).collect();
        for (i, w) in wavs.iter().enumerate() {
            assert_eq!(&w[0..4], b"RIFF");
            assert!(w[44..].iter().any(|&b| b != 0));
            for outro in &wavs[i + 1..] {
                assert_ne!(w, outro);
            }
        }
    }

    #[test]
    fn retornos_da_mudanca_escolhe_o_som_certo() {
        let base = EstadoPropio {
            na_chamada: true,
            mudo: false,
            surdo: false,
            apresentando: false,
        };
        let surdo = EstadoPropio {
            surdo: true,
            mudo: true,
            ..base
        };
        assert_eq!(
            retornos_da_mudanca(base, surdo),
            vec![Retorno::FoneDesligado]
        );
        assert_eq!(retornos_da_mudanca(surdo, base), vec![Retorno::FoneLigado]);
        let mudo = EstadoPropio { mudo: true, ..base };
        assert_eq!(retornos_da_mudanca(base, mudo), vec![Retorno::MicMudo]);
        let tela = EstadoPropio {
            apresentando: true,
            ..base
        };
        assert_eq!(retornos_da_mudanca(base, tela), vec![Retorno::TelaIniciada]);
        let fora = EstadoPropio {
            na_chamada: false,
            ..base
        };
        assert_eq!(
            retornos_da_mudanca(base, fora),
            vec![Retorno::SaiuDaChamada]
        );
        assert!(retornos_da_mudanca(base, base).is_empty());
    }

    fn pessoa(id: &str, eu: bool, espectador: bool, apresentando: bool) -> crate::sala::Pessoa {
        crate::sala::Pessoa {
            id: id.into(),
            uid: None,
            nome: id.into(),
            eu,
            espectador,
            mudo: false,
            surdo: false,
            apresentando,
            com_camera: false,
            no_wordle: false,
            no_xadrez: false,
            conexao: None,
            volume: 1.0,
            volume_tela: 1.0,
            volume_anterior: None,
            volume_tela_anterior: None,
            falando: false,
            mudo_forcado: false,
            dono: false,
            qualidade: None,
            avatar: None,
            cor: None,
            cor_nome: None,
            efeito_nome: None,
            bio: None,
            status: None,
            arroba: None,
            atividade: None,
        }
    }

    #[test]
    fn retornos_de_pessoas_alheias() {
        let eu = pessoa("eu", true, false, false);
        let so_eu = vec![eu.clone()];
        let com_a = vec![eu.clone(), pessoa("a", false, false, false)];
        assert_eq!(
            retorno_de_chegada(&so_eu, &com_a),
            Some(Retorno::OutroEntrou)
        );
        assert_eq!(retorno_de_chegada(&com_a, &so_eu), Some(Retorno::OutroSaiu));
        // Espectador (só olhando a conversa) não conta como chegada.
        let espec = vec![eu.clone(), pessoa("a", false, true, false)];
        assert_eq!(retorno_de_chegada(&so_eu, &espec), None);
        // Passar de espectador para a chamada conta.
        assert_eq!(
            retorno_de_chegada(&espec, &com_a),
            Some(Retorno::OutroEntrou)
        );
        let transmite = vec![eu.clone(), pessoa("a", false, false, true)];
        assert_eq!(
            retorno_de_transmissao_alheia(&com_a, &transmite),
            Some(Retorno::OutroTransmite)
        );
        assert_eq!(
            retorno_de_transmissao_alheia(&transmite, &com_a),
            Some(Retorno::OutroFechouTransmissao)
        );
        // Minha própria transmissão não toca o som de "outro".
        let eu_tela = vec![pessoa("eu", true, false, true)];
        assert_eq!(retorno_de_transmissao_alheia(&so_eu, &eu_tela), None);
    }

    #[test]
    fn testa_som_desconhecido_retorna_none() {
        assert!(sintetiza_som("som_que_nao_existe").is_none());
    }
}
