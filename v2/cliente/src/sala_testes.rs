//! End-to-end scenarios of the call: real actors (`sala::roda`) against a local
//! server, through a TCP bridge that can drop or freeze the connection.
//!
//! All ignored: they need a local server and an isolated PipeWire whose default
//! source carries a voice with pauses (3 s on, 2 s off: "speaking" is an edge
//! event). Env: `SERVIDOR`, `TOKEN_A`, `TOKEN_B`, `CONVERSA`.
//! `cargo test -p linchat sala_testes::<name> -- --ignored --nocapture`

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout_at};

use crate::api::Servidor;
use crate::captura_tela::PerfilTela;
use crate::sala::{Comando, Entrada, Evento, roda};

const PASSA: u8 = 0;
/// Drops every connection and refuses new ones.
const CORTA: u8 = 1;
/// Open connections stay open but deliver nothing (Wi-Fi gone, suspend).
const CONGELA: u8 = 2;

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("falta {k}"))
}

async fn leva(
    mut de: impl AsyncRead + Unpin,
    mut para: impl AsyncWrite + Unpin,
    modo: Arc<AtomicU8>,
    morta: Arc<AtomicBool>,
) {
    let mut b = vec![0u8; 16384];
    loop {
        let r = tokio::time::timeout(Duration::from_millis(100), de.read(&mut b)).await;
        match modo.load(Relaxed) {
            CORTA => return,
            CONGELA => morta.store(true, Relaxed),
            _ => {}
        }
        let morta = morta.load(Relaxed);
        match r {
            Err(_) => {}
            Ok(Ok(n)) if n > 0 => {
                if !morta && para.write_all(&b[..n]).await.is_err() {
                    return;
                }
            }
            // The other end closed; a dead link would not deliver that either.
            _ if morta => tokio::time::sleep(Duration::from_secs(1)).await,
            _ => return,
        }
    }
}

/// Bridge to the local server: its base URL and its mode.
async fn ponte(inicial: u8) -> (String, Arc<AtomicU8>) {
    let alvo = env("SERVIDOR").trim_start_matches("http://").to_string();
    let escuta = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", escuta.local_addr().unwrap());
    let modo = Arc::new(AtomicU8::new(inicial));
    let m = modo.clone();
    tokio::spawn(async move {
        loop {
            let (cliente, _) = escuta.accept().await.unwrap();
            if m.load(Relaxed) == CORTA {
                continue;
            }
            let Ok(servidor) = tokio::net::TcpStream::connect(&alvo).await else {
                continue;
            };
            let (cl, ce) = cliente.into_split();
            let (sl, se) = servidor.into_split();
            let morta = Arc::new(AtomicBool::new(false));
            tokio::spawn(leva(cl, se, m.clone(), morta.clone()));
            tokio::spawn(leva(sl, ce, m.clone(), morta));
        }
    });
    (base, modo)
}

struct Pessoa {
    nome: &'static str,
    id: String,
    ui: mpsc::UnboundedSender<Comando>,
    eventos: mpsc::UnboundedReceiver<Evento>,
}

impl Pessoa {
    /// Opens the conversation (does not wait to be in).
    async fn abre(nome: &'static str, base: String) -> Pessoa {
        let token = env(if nome == "A" { "TOKEN_A" } else { "TOKEN_B" });
        Self::abre_com(nome, base, token).await
    }

    async fn abre_com(nome: &'static str, base: String, token: String) -> Pessoa {
        use futures_util::StreamExt as _;
        let _ = env_logger::builder().is_test(false).try_init();
        let (saida, mut chegam) = iced::futures::channel::mpsc::channel(64);
        tokio::spawn(roda(
            Entrada {
                servidor: Servidor { base },
                token,
                sala: env("CONVERSA"),
                nome: nome.into(),
                usuario: None,
            },
            saida,
        ));
        let (tx, mut eventos) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(e) = chegam.next().await {
                let _ = tx.send(e);
            }
        });
        let ui = loop {
            match eventos.recv().await {
                Some(Evento::Pronta(ui)) => break ui,
                Some(_) => {}
                None => panic!("{nome}: o ator terminou"),
            }
        };
        Pessoa {
            nome,
            id: String::new(),
            ui,
            eventos,
        }
    }

    /// Waits up to `s` seconds for an event `f` accepts.
    async fn espera<T>(&mut self, s: u64, mut f: impl FnMut(&Evento) -> Option<T>) -> Option<T> {
        let ate = Instant::now() + Duration::from_secs(s);
        while let Ok(Some(e)) = timeout_at(ate, self.eventos.recv()).await {
            match &e {
                Evento::Entrou { meu_id } => self.id = meu_id.clone(),
                Evento::Aviso(a) => println!("{}: aviso: {a}", self.nome),
                Evento::Caiu(m) => println!("{}: CAIU: {m}", self.nome),
                _ => {}
            }
            if let Some(t) = f(&e) {
                return Some(t);
            }
        }
        None
    }

    async fn entra(&mut self, s: u64) -> bool {
        self.espera(s, |e| matches!(e, Evento::Entrou { .. }).then_some(()))
            .await
            .is_some()
    }

    async fn liga(&mut self) {
        self.ui.send(Comando::EntrarNaChamada).unwrap();
        self.espera(5, |e| {
            matches!(
                e,
                Evento::MeuEstado {
                    na_chamada: true,
                    ..
                }
            )
            .then_some(())
        })
        .await
        .expect("não entrou na chamada");
    }

    /// Did `id` speak within `s` seconds?
    async fn ouve(&mut self, id: &str, s: u64) -> bool {
        self.espera(s, |e| {
            matches!(e, Evento::Falando { id: i, falando: true } if i == id).then_some(())
        })
        .await
        .is_some()
    }
}

async fn dois_na_chamada(base_a: String) -> (Pessoa, Pessoa) {
    let mut a = Pessoa::abre("A", base_a).await;
    assert!(a.entra(10).await, "A não entrou");
    a.liga().await;
    let mut b = Pessoa::abre("B", env("SERVIDOR")).await;
    assert!(b.entra(10).await, "B não entrou");
    b.liga().await;
    // Both share the machine's only microphone: hearing B, A's echo canceller
    // would take A's own voice out.
    b.ui.send(Comando::Mudo(true)).unwrap();
    let id = a.id.clone();
    assert!(b.ouve(&id, 15).await, "B não ouviu A no começo");
    println!("B ouve A");
    (a, b)
}

/// Noise suppression turned off (`RN=1`) or on mid-call: the voice must keep
/// going out through the other microphone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn troca_rnnoise_na_chamada() {
    let (mut a, mut b) = dois_na_chamada(env("SERVIDOR")).await;
    let id = a.id.clone();
    for ligada in [false, true, false] {
        a.ui.send(Comando::DefineSupressaoRuido(ligada)).unwrap();
        a.espera(2, |_| None::<()>).await;
        b.espera(1, |_| None::<()>).await; // drains what was said before
        let ouviu = b.ouve(&id, 8).await;
        let nivel = a.ouve(&id, 1).await;
        println!("RNNoise {ligada}: B ouve A = {ouviu}; A mede a própria voz = {nivel}");
        assert!(ouviu, "A ficou mudo com RNNoise = {ligada}");
    }
}

/// The system's screen picker is open (fake portal that never answers): the
/// rest of the call has to keep working.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn seletor_aberto_nao_trava() {
    let mut a = Pessoa::abre("A", env("SERVIDOR")).await;
    assert!(a.entra(10).await);
    a.liga().await;
    a.ui.send(Comando::CompartilharTela {
        apps: vec![],
        perfil: PerfilTela::PADRAO,
        auto_bitrate: true,
    })
    .unwrap();
    a.espera(2, |_| None::<()>).await;
    a.ui.send(Comando::Mudo(true)).unwrap();
    let ok = a
        .espera(5, |e| {
            matches!(e, Evento::MeuEstado { mudo: true, .. }).then_some(())
        })
        .await;
    assert!(ok.is_some(), "a chamada travou com o seletor aberto");
}

/// The server is unreachable when the conversation opens.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn servidor_fora_na_abertura() {
    let (base, modo) = ponte(CORTA).await;
    let mut a = Pessoa::abre("A", base).await;
    assert!(!a.entra(3).await);
    modo.store(PASSA, Relaxed);
    assert!(a.entra(15).await, "não tentou de novo");
}

/// The connection goes silent without closing. The server pings every 25 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn conexao_congelada_reconecta() {
    let (base, modo) = ponte(PASSA).await;
    let mut a = Pessoa::abre("A", base).await;
    assert!(a.entra(10).await);
    let antes = a.id.clone();
    modo.store(CONGELA, Relaxed);
    a.espera(2, |_| None::<()>).await;
    modo.store(PASSA, Relaxed);
    let t = Instant::now();
    assert!(a.entra(90).await, "nunca percebeu a queda");
    println!("reconectou em {:?}: {antes} -> {}", t.elapsed(), a.id);
}

/// The server connection drops while sharing the screen: the own preview has
/// to follow the new id, and the box of the old one has to close.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn reconecta_transmitindo() {
    let (base, modo) = ponte(PASSA).await;
    let mut a = Pessoa::abre("A", base).await;
    assert!(a.entra(10).await);
    a.liga().await;
    a.ui.send(Comando::CompartilharTela {
        apps: vec![],
        perfil: PerfilTela::PADRAO,
        auto_bitrate: true,
    })
    .unwrap();
    a.espera(10, |e| {
        matches!(e, Evento::Quadro(q) if q.de_tela).then_some(())
    })
    .await
    .expect("a transmissão não começou");
    let velho = a.id.clone();
    modo.store(CORTA, Relaxed);
    a.espera(1, |_| None::<()>).await;
    modo.store(PASSA, Relaxed);
    let mut fechou = false;
    let mut novo = String::new();
    let v = velho.clone();
    let quadro = a
        .espera(12, |e| match e {
            Evento::VideoFechou { dono, de_tela } if *dono == v && *de_tela => {
                fechou = true;
                None
            }
            Evento::Entrou { meu_id } => {
                novo = meu_id.clone();
                None
            }
            Evento::Quadro(q) if !novo.is_empty() && q.dono == novo => Some(()),
            _ => None,
        })
        .await;
    println!(
        "{velho} -> {novo}; caixa velha fechou: {fechou}; prévia com o id novo: {}",
        quadro.is_some()
    );
    assert!(quadro.is_some() && fechou);
}

/// One side of a call, for two processes on networks that a script cuts or
/// changes in between: `LADO=A` speaks, `LADO=B` (muted) says when it hears A.
/// `SEM_RNNOISE=1` records straight from the device. `OS_DOIS=1`: both speak and
/// both say what they hear (each needs a microphone of its own). `PARADO`: seconds with the conversation
/// open before entering the call. `ENTRADAS`: leaves and enters again this many
/// times.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn um_lado() {
    let fala = env("LADO") == "A";
    let segundos: u64 = env("SEGUNDOS").parse().unwrap();
    let mut p = Pessoa::abre(if fala { "A" } else { "B" }, env("SERVIDOR")).await;
    let numero = |k| std::env::var(k).map_or(0, |v| v.parse::<u64>().unwrap());
    assert!(p.entra(15).await, "não entrou");
    p.espera(numero("PARADO"), |_| None::<()>).await;
    p.liga().await;
    for _ in 0..numero("ENTRADAS") {
        p.espera(8, |_| None::<()>).await;
        p.ui.send(Comando::SairDaChamada).unwrap();
        p.espera(2, |_| None::<()>).await;
        p.liga().await;
    }
    if std::env::var("SEM_RNNOISE").is_ok() {
        p.ui.send(Comando::DefineSupressaoRuido(false)).unwrap();
    }
    let os_dois = std::env::var("OS_DOIS").is_ok();
    if !fala && !os_dois {
        p.ui.send(Comando::Mudo(true)).unwrap();
    }
    let inicio = Instant::now();
    let (nome, eu) = (p.nome, p.id.clone());
    p.espera(segundos, |e| {
        let t = inicio.elapsed().as_secs_f32();
        match e {
            Evento::Falando { id, falando } if (os_dois || !fala) && *id != eu => {
                println!(
                    "{nome} {t:.1}s: {}",
                    if *falando { "ouve" } else { "não ouve" }
                );
            }
            Evento::Entrou { .. } => println!("{nome} {t:.1}s: reconectou ao servidor"),
            _ => {}
        }
        None::<()>
    })
    .await;
}

/// Sent while the network is gone but nobody knows it yet: the message has to
/// arrive after the reconnection, once, and in order.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn mensagem_na_queda() {
    let (base, modo) = ponte(PASSA).await;
    let mut a = Pessoa::abre("A", base).await;
    assert!(a.entra(10).await);
    let mut b = Pessoa::abre("B", env("SERVIDOR")).await;
    assert!(b.entra(10).await);
    let marca = format!("{:x}", crate::sala::agora_ms());
    let manda = |a: &Pessoa, n: u8| a.ui.send(texto(&format!("{marca}-{n}"))).unwrap();
    manda(&a, 1);
    a.espera(1, |_| None::<()>).await;
    modo.store(CONGELA, Relaxed);
    a.espera(1, |_| None::<()>).await;
    manda(&a, 2);
    manda(&a, 3);
    a.espera(1, |_| None::<()>).await;
    modo.store(PASSA, Relaxed);
    assert!(a.entra(90).await, "nunca percebeu a queda");
    manda(&a, 4);
    let mut chegou = Vec::new();
    b.espera(4, |e| {
        if let Evento::Chat(m) = e
            && let Some(n) = m.texto.strip_prefix(&format!("{marca}-"))
        {
            chegou.push(n.to_string());
        }
        None::<()>
    })
    .await;
    println!("B recebeu {chegou:?}");
    assert_eq!(chegou, ["1", "2", "3", "4"]);
}

fn texto(t: &str) -> Comando {
    Comando::Chat {
        nonce: crate::sala::novo_nonce(),
        texto: t.into(),
        imagem: None,
        gif: None,
        resposta_a: None,
        para: None,
        enquete: None,
    }
}

/// A group call: everybody (`TOKENS`, by space) comes in within a second and
/// has to be connected to everybody else, and again after half of them leave and
/// come back together.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn grupo_entrando_junto() {
    let tokens = env("TOKENS");
    let mut todos = Vec::new();
    for (i, t) in tokens.split(' ').enumerate() {
        let nome: &'static str = Box::leak(format!("P{i}").into_boxed_str());
        todos.push(Pessoa::abre_com(nome, env("SERVIDOR"), t.into()).await);
    }
    for (i, p) in todos.iter_mut().enumerate() {
        assert!(p.entra(15).await, "{} não entrou", p.nome);
        p.ui.send(Comando::Mudo(i > 0)).unwrap();
    }
    let n = todos.len();
    let espera: u64 = num_env("ESPERA", 15);
    for volta in 0..num_env("VOLTAS", 3) {
        for p in todos.iter().skip(if volta == 0 { 0 } else { n / 2 }) {
            p.ui.send(Comando::EntrarNaChamada).unwrap();
            tokio::time::sleep(Duration::from_millis(crate::sala::agora_ms() as u64 % 150)).await;
        }
        let mut faltas = 0;
        for p in &mut todos {
            // Old samples do not count.
            while p.eventos.try_recv().is_ok() {}
        }
        let fim = Instant::now() + Duration::from_secs(espera);
        for p in &mut todos {
            let mut vistos = std::collections::BTreeMap::new();
            while let Ok(Some(e)) = timeout_at(fim, p.eventos.recv()).await {
                if let Evento::QualidadeConexao { id, qualidade } = e {
                    vistos.insert(id, format!("{:?}", qualidade.nivel));
                }
            }
            println!(
                "volta {volta} {}: {} ligados {vistos:?}",
                p.nome,
                vistos.len()
            );
            faltas += (vistos.len() != n - 1) as u32;
        }
        assert_eq!(faltas, 0, "alguém ficou sem conexão");
        for p in todos.iter().skip(n / 2) {
            p.ui.send(Comando::SairDaChamada).unwrap();
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

fn num_env(nome: &str, padrao: u64) -> u64 {
    std::env::var(nome)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(padrao)
}
