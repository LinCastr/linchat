//! Relógio de animação. O iced não anima hover, então guardamos aqui, por id,
//! quando o mouse entrou/saiu, e as telas leem o progresso ao desenhar.
//! O `tick` (16 ms) só roda enquanto `ativo()` — com tudo parado a interface
//! não redesenha sozinha (bateria, ver Z1 no RESUMO).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use iced::Rectangle;

const FADE: Duration = Duration::from_millis(140);
const BALANCO: Duration = Duration::from_millis(560);
const GIRO: Duration = Duration::from_millis(700);
const ABERTURA: Duration = Duration::from_millis(180);
/// Closing is quicker than opening: nobody waits for something to go away.
pub const SAIDA: Duration = Duration::from_millis(110);

/// Emojis sorteados no botão de emoji a cada hover.
pub const EMOJIS_HOVER: &[&str] = &[
    "😀", "😂", "😎", "🥳", "😍", "🤩", "😜", "🤔", "😴", "🤠", "👻", "🔥", "✨", "🎉", "🍀", "🌈",
];

#[derive(Clone)]
struct Item {
    dentro: bool,
    desde: Instant,
    de: f32,
    emoji: usize,
}

#[derive(Default)]
struct Estado {
    itens: HashMap<String, Item>,
    /// Janelas: quando foram vistas pela primeira vez (e em que quadro por último).
    janelas: HashMap<String, (Instant, u64)>,
    /// Items that glide to their new place (`viagem`).
    viagens: HashMap<String, Viagem>,
    /// Chats whose content grew: height, how far down it still is, since when.
    alturas: HashMap<String, (f32, f32, Instant)>,
    janela_mudou: Option<Instant>,
    quadro: u64,
    /// Window on its way out; it is really closed when `SAIDA` ends.
    saindo: Option<(String, Instant)>,
    /// Animações de duração fixa disparadas por um acontecimento (`dispara`).
    eventos: HashMap<String, (Instant, Duration)>,
}

struct Viagem {
    de: Rectangle,
    alvo: Option<Rectangle>,
    desde: Option<Instant>,
    nasceu: Instant,
    visto: u64,
}

impl Viagem {
    fn agora(&self, agora: Instant) -> Option<Rectangle> {
        let alvo = self.alvo?;
        let Some(desde) = self.desde else {
            return Some(alvo);
        };
        let p =
            (agora.saturating_duration_since(desde).as_secs_f32() / VIAGEM.as_secs_f32()).min(1.0);
        let k = 1.0 - (1.0 - p).powi(3);
        let entre = |a: f32, b: f32| a + (b - a) * k;
        Some(Rectangle {
            x: entre(self.de.x, alvo.x),
            y: entre(self.de.y, alvo.y),
            width: entre(self.de.width, alvo.width),
            height: entre(self.de.height, alvo.height),
        })
    }
}

/// How long an item takes to reach its new place.
const VIAGEM: Duration = Duration::from_millis(240);

#[cfg(not(test))]
static ESTADO: Mutex<Option<Estado>> = Mutex::new(None);

#[cfg(not(test))]
fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    let mut g = ESTADO.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Estado::default))
}

/// Each test has its own: one drawing a window disturbed the others.
#[cfg(test)]
fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    thread_local!(static ESTADO: std::cell::RefCell<Estado> = Default::default());
    ESTADO.with_borrow_mut(f)
}

fn suave(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn valor(i: &Item, agora: Instant) -> f32 {
    let alvo = if i.dentro { 1.0 } else { 0.0 };
    if crate::desempenho::reduz_animacoes() {
        return alvo;
    }
    let p = agora.saturating_duration_since(i.desde).as_secs_f32() / FADE.as_secs_f32();
    i.de + (alvo - i.de) * suave(p)
}

/// O mouse entrou (`dentro`) ou saiu do elemento `id`.
pub fn hover(id: &str, dentro: bool) {
    let agora = Instant::now();
    com(|e| {
        // Mouse moving inside the same element: nothing restarts.
        if e.itens.get(id).map_or(!dentro, |i| i.dentro == dentro) {
            return;
        }
        // One message at a time: when the chat scrolls or changes under a still
        // mouse, the one that moved away never says that the mouse left.
        if dentro && id.starts_with("msg-") {
            for (_, i) in e
                .itens
                .iter_mut()
                .filter(|(k, i)| i.dentro && k.starts_with("msg-"))
            {
                i.de = valor(i, agora);
                i.dentro = false;
                i.desde = agora;
            }
        }
        let atual = e.itens.get(id).map(|i| valor(i, agora)).unwrap_or(0.0);
        let emoji = if dentro {
            fastrand::usize(..EMOJIS_HOVER.len())
        } else {
            e.itens.get(id).map(|i| i.emoji).unwrap_or(0)
        };
        e.itens.insert(
            id.to_string(),
            Item {
                dentro,
                desde: agora,
                de: atual,
                emoji,
            },
        );
    });
}

/// Desde quando o mouse está em cima (`None` fora).
pub fn dentro_desde(id: &str) -> Option<Instant> {
    com(|e| e.itens.get(id).filter(|i| i.dentro).map(|i| i.desde))
}

/// 0.0 (fora) … 1.0 (mouse em cima), com transição suave.
pub fn t(id: &str) -> f32 {
    let agora = Instant::now();
    com(|e| e.itens.get(id).map(|i| valor(i, agora)).unwrap_or(0.0))
}

/// Mouse em cima agora (sem transição).
pub fn dentro(id: &str) -> bool {
    com(|e| e.itens.get(id).is_some_and(|i| i.dentro))
}

/// Ângulo (rad) de um balanço amortecido iniciado no último hover.
pub fn balanco(id: &str) -> f32 {
    if crate::desempenho::reduz_animacoes() {
        return 0.0;
    }
    let agora = Instant::now();
    com(|e| match e.itens.get(id) {
        Some(i) if i.dentro => {
            let s = agora.saturating_duration_since(i.desde);
            if s >= BALANCO {
                0.0
            } else {
                let x = s.as_secs_f32();
                0.38 * (x * std::f32::consts::TAU * 3.5).sin() * (-x * 5.0).exp()
            }
        }
        _ => 0.0,
    })
}

/// Ângulo (rad) de uma volta completa iniciada no último hover.
pub fn giro(id: &str) -> f32 {
    if crate::desempenho::reduz_animacoes() {
        return 0.0;
    }
    let agora = Instant::now();
    com(|e| match e.itens.get(id) {
        Some(i) if i.dentro => {
            let p = agora.saturating_duration_since(i.desde).as_secs_f32() / GIRO.as_secs_f32();
            if p >= 1.0 {
                0.0
            } else {
                let inv = 1.0 - p;
                std::f32::consts::TAU * (1.0 - inv * inv * inv)
            }
        }
        _ => 0.0,
    })
}

/// O emoji sorteado no último hover de `id`.
pub fn emoji(id: &str) -> &'static str {
    com(|e| EMOJIS_HOVER[e.itens.get(id).map(|i| i.emoji).unwrap_or(0) % EMOJIS_HOVER.len()])
}

/// Progresso (0..1) da entrada de uma janela. A primeira chamada marca o
/// início; a janela some do mapa quando deixa de ser pedida.
pub fn abertura(id: &str) -> f32 {
    if crate::desempenho::reduz_animacoes() {
        return 1.0;
    }
    let agora = Instant::now();
    com(|e| {
        let q = e.quadro;
        let (inicio, visto) = e.janelas.entry(id.to_string()).or_insert((agora, q));
        *visto = q;
        if let Some((_, desde)) = e.saindo.as_ref().filter(|(s, _)| s == id) {
            let p = agora.saturating_duration_since(*desde).as_secs_f32() / SAIDA.as_secs_f32();
            return 1.0 - (p * p).min(1.0);
        }
        suave(agora.saturating_duration_since(*inicio).as_secs_f32() / ABERTURA.as_secs_f32())
    })
}

/// Starts closing the newest window on screen. `false` when there is none, or
/// one is already closing: the caller then closes it right away.
pub fn comeca_saida() -> bool {
    if crate::desempenho::reduz_animacoes() {
        return false;
    }
    com(|e| {
        if e.saindo.is_some() {
            return false;
        }
        let q = e.quadro;
        e.saindo = e
            .janelas
            .iter()
            .filter(|(_, (_, visto))| *visto == q)
            .max_by_key(|(_, (inicio, _))| *inicio)
            .map(|(id, _)| (id.clone(), Instant::now()));
        e.saindo.is_some()
    })
}

/// Is there a window or popup on the screen?
pub fn ha_janela() -> bool {
    com(|e| e.janelas.values().any(|(_, visto)| *visto == e.quadro))
}

/// The window is gone (or stayed: then it is shown in full again).
pub fn fim_saida() {
    com(|e| e.saindo = None);
}

/// How much a window shrinks: a hint when it opens, more when it leaves
/// (iced cannot fade an element, so size carries the whole effect).
pub fn escala(id: &str) -> f32 {
    let p = abertura(id);
    let saindo = com(|e| e.saindo.as_ref().is_some_and(|(s, _)| s == id));
    let menor = if saindo { 0.72 } else { 0.90 };
    menor + (1.0 - menor) * p
}

/// Começa (ou recomeça) a animação `id`, que dura `duracao`: peça do Wordle
/// virando, linha tremendo. Ler com `progresso`.
pub fn dispara(id: &str, duracao: Duration) {
    if crate::desempenho::reduz_animacoes() {
        return;
    }
    com(|e| {
        e.eventos.insert(id.to_string(), (Instant::now(), duracao));
    });
}

/// 0.0 … 1.0 enquanto a animação `id` roda; `None` antes e depois.
pub fn progresso(id: &str) -> Option<f32> {
    let agora = Instant::now();
    com(|e| {
        let (ini, dur) = e.eventos.get(id)?;
        let p = agora.saturating_duration_since(*ini).as_secs_f32() / dur.as_secs_f32();
        (p < 1.0).then_some(p)
    })
}

/// The item `id` is in this frame. Called while building the interface, so an
/// item that went away starts over when it comes back.
pub fn viaja(id: &str) {
    com(|e| {
        let q = e.quadro;
        e.viagens
            .entry(id.to_string())
            .or_insert_with(|| Viagem {
                de: Rectangle::default(),
                alvo: None,
                desde: None,
                nasceu: Instant::now(),
                visto: q,
            })
            .visto = q;
    });
}

/// The layout put `id` at `alvo`: where to draw it now and how grown it is
/// (0..1, items that just appeared). The flag tells it is still moving.
pub fn viagem(id: &str, alvo: Rectangle) -> (Rectangle, f32, bool) {
    if crate::desempenho::reduz_animacoes() {
        return (alvo, 1.0, false);
    }
    let agora = Instant::now();
    com(|e| {
        // While the window is resized everything follows the mouse at once.
        let parado = e
            .janela_mudou
            .is_some_and(|t| agora.saturating_duration_since(t) < VIAGEM);
        let Some(v) = e.viagens.get_mut(id) else {
            return (alvo, 1.0, false);
        };
        if v.alvo != Some(alvo) {
            if let Some(aqui) = v.agora(agora).filter(|_| !parado) {
                v.de = aqui;
                v.desde = Some(agora);
            } else {
                v.desde = None;
            }
            v.alvo = Some(alvo);
        }
        let idade = agora.saturating_duration_since(v.nasceu).as_secs_f32();
        let nasceu = (idade / ABERTURA.as_secs_f32()).min(1.0);
        let andando = v
            .desde
            .is_some_and(|t| agora.saturating_duration_since(t) < VIAGEM);
        (
            v.agora(agora).unwrap_or(alvo),
            1.0 - (1.0 - nasceu).powi(3),
            andando || nasceu < 1.0,
        )
    })
}

/// Event: a message has just been added to a chat.
pub const CHEGOU: &str = "chegou-mensagem";
pub const EMPURRA: Duration = Duration::from_millis(220);

/// How tall the content `id` was when last drawn.
pub fn altura(id: &str) -> Option<f32> {
    com(|e| e.alturas.get(id).map(|v| v.0))
}

/// How far below its place the content `id` is drawn, so that a new message
/// pushes the others up instead of making them jump.
pub fn empurrao(id: &str, altura: f32) -> f32 {
    let chegou = progresso(CHEGOU).is_some();
    let agora = Instant::now();
    com(|e| {
        let resta = |(_, de, desde): &(f32, f32, Instant)| {
            let p = agora.saturating_duration_since(*desde).as_secs_f32() / EMPURRA.as_secs_f32();
            de * (1.0 - p.min(1.0)).powi(3)
        };
        let Some(v) = e.alturas.get_mut(id) else {
            e.alturas.insert(id.to_string(), (altura, 0.0, agora));
            return 0.0;
        };
        if v.0 != altura {
            let cresceu = altura - v.0;
            let de = if chegou && cresceu > 0.0 {
                resta(v) + cresceu
            } else {
                0.0
            };
            *v = (altura, de.min(400.0), agora);
        }
        resta(v)
    })
}

pub fn janela_mudou() {
    com(|e| e.janela_mudou = Some(Instant::now()));
}

/// Chamado a cada `view`: esquece as janelas que não foram desenhadas no
/// quadro anterior (fecharam), para a próxima abertura animar de novo.
pub fn inicio_quadro() {
    com(|e| {
        e.quadro += 1;
        let q = e.quadro;
        e.janelas.retain(|_, (_, visto)| *visto + 1 >= q);
        e.viagens.retain(|_, v| v.visto + 1 >= q);
    });
}

/// Há algo animando? (decide se o relógio de 16 ms fica ligado)
pub fn ativo() -> bool {
    if crate::desempenho::reduz_animacoes() {
        return false;
    }
    let agora = Instant::now();
    com(|e| {
        let limite = BALANCO.max(GIRO);
        e.itens
            .values()
            .any(|i| agora.saturating_duration_since(i.desde) < limite)
            || e.janelas
                .values()
                .any(|(ini, _)| agora.saturating_duration_since(*ini) < ABERTURA)
            || e.saindo.is_some()
            || e.eventos
                .values()
                .any(|(ini, dur)| agora.saturating_duration_since(*ini) < *dur)
    })
}

/// Joga fora o que já terminou e não tem o mouse em cima.
pub fn limpa() {
    let agora = Instant::now();
    com(|e| {
        e.itens.retain(|_, i| {
            i.dentro || agora.saturating_duration_since(i.desde) < Duration::from_secs(2)
        });
        e.eventos
            .retain(|_, (ini, dur)| agora.saturating_duration_since(*ini) < *dur);
    });
}

/// Com `LINCHAT_MEDE_VIEW=1`, registra a cada 5 s quantas vezes o `view` rodou
/// e quanto tempo levou em média (para achar travadas de animação).
pub struct MedeView(Option<Instant>);

static MEDE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("LINCHAT_MEDE_VIEW").is_some());
static MEDIDAS: Mutex<(u32, Duration, Option<Instant>)> = Mutex::new((0, Duration::ZERO, None));

impl MedeView {
    pub fn agora() -> Self {
        Self(MEDE.then(Instant::now))
    }
}

impl Drop for MedeView {
    fn drop(&mut self) {
        let Some(t0) = self.0 else { return };
        let Ok(mut m) = MEDIDAS.lock() else { return };
        m.0 += 1;
        m.1 += t0.elapsed();
        let inicio = *m.2.get_or_insert(t0);
        if inicio.elapsed() >= Duration::from_secs(5) {
            log::info!(
                "[desempenho] view: {} vezes em 5 s, média {:.2} ms (anim {}, cosméticos {}, gif {})",
                m.0,
                m.1.as_secs_f64() * 1000.0 / f64::from(m.0.max(1)),
                ativo(),
                crate::cosmeticos::animando(),
                crate::gifanim::animando(),
            );
            *m = (0, Duration::ZERO, Some(Instant::now()));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn hover_sobe_e_desce() {
        hover("teste-a", true);
        assert!(dentro("teste-a"));
        assert!(t("teste-a") < 0.5);
        std::thread::sleep(Duration::from_millis(200));
        assert!((t("teste-a") - 1.0).abs() < 1e-3);
        hover("teste-a", false);
        std::thread::sleep(Duration::from_millis(200));
        assert!(t("teste-a") < 1e-3);
    }

    #[test]
    fn balanco_amortece_e_acaba() {
        hover("teste-b", true);
        std::thread::sleep(Duration::from_millis(750));
        assert_eq!(balanco("teste-b"), 0.0);
        assert_eq!(giro("teste-b"), 0.0);
    }

    #[test]
    fn janela_reinicia_depois_de_fechar() {
        inicio_quadro();
        let _ = abertura("teste-j");
        std::thread::sleep(Duration::from_millis(220));
        assert!((abertura("teste-j") - 1.0).abs() < 1e-3);
        // Dois quadros sem pedir: a janela fechou.
        inicio_quadro();
        inicio_quadro();
        inicio_quadro();
        assert!(abertura("teste-j") < 0.2);
    }

    #[test]
    fn item_glides_to_its_new_place() {
        let em = |x: f32| Rectangle::new(iced::Point::new(x, 0.0), iced::Size::new(10.0, 10.0));
        inicio_quadro();
        viaja("item");
        // First place: no trip, only grows.
        assert_eq!(viagem("item", em(0.0)).0, em(0.0));
        let (aqui, _, andando) = viagem("item", em(100.0));
        assert!(aqui.x < 5.0 && andando, "{aqui:?}");
        std::thread::sleep(VIAGEM);
        let (aqui, nasceu, andando) = viagem("item", em(100.0));
        assert_eq!((aqui, nasceu, andando), (em(100.0), 1.0, false));
        // Gone for a frame: starts over where it comes back.
        inicio_quadro();
        inicio_quadro();
        viaja("item");
        assert_eq!(viagem("item", em(7.0)).0, em(7.0));
    }

    #[test]
    fn a_janela_mais_nova_encolhe_ao_sair() {
        inicio_quadro();
        let _ = abertura("saida-velha");
        std::thread::sleep(Duration::from_millis(5));
        let _ = abertura("saida-nova");
        std::thread::sleep(ABERTURA);
        assert!(comeca_saida());
        // A second request closes at once instead of waiting again.
        assert!(!comeca_saida());
        std::thread::sleep(SAIDA);
        assert!(escala("saida-nova") < 0.75);
        assert!(escala("saida-velha") > 0.99);
        fim_saida();
        assert!(escala("saida-nova") > 0.99);
    }

    #[test]
    fn emoji_sempre_da_lista() {
        hover("teste-e", true);
        assert!(EMOJIS_HOVER.contains(&emoji("teste-e")));
    }
}
