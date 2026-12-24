//! Stockfish, for the review of a finished game. It is a separate program
//! (GPL), fetched from its own release page the first time and talked to
//! through its standard input and output.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use iced::futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use sha2::{Digest, Sha256};

use super::regras::Jogo;
use super::revisao;

const PACOTE: &str = "https://github.com/official-stockfish/Stockfish/releases/download/sf_19/stockfish-linux-x86-64-universal.tar.gz";
const SHA256: &str = "9defc0d4e55d49c65a6d042f3e571a39fcea499ade6dbe741b53b8c65e03611f";
const TAMANHO: u64 = 81_388_977;
const DENTRO: &str = "stockfish/stockfish-linux-x86-64-universal";

/// Positions searched for every move, and again where a rare label is at stake.
const NOS: u32 = 350_000;
const NOS_DE_NOVO: u32 = 2_000_000;

/// One of the best lines of a position, for whoever has the move.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Linha {
    pub cp: i32,
    /// Moves until mate; negative when it is against whoever has the move.
    pub mate: Option<i32>,
    pub lances: Vec<String>,
}

/// The two best lines; empty when the game is over there.
pub type Avaliacao = Vec<Linha>;

#[derive(Debug, Clone)]
pub enum Andamento {
    Baixando(f32),
    Analisando(f32),
    Pronta(Arc<revisao::Revisao>),
    Falhou(String),
}

/// Dropping it stops the work.
#[derive(Debug, Clone)]
pub struct Trabalho {
    _parada: Arc<Parada>,
}

#[derive(Debug)]
struct Parada(Arc<AtomicBool>);

impl Drop for Parada {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn pasta() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "linchat").map(|d| d.data_dir().to_path_buf())
}

fn instalado() -> Option<PathBuf> {
    let meu = pasta().map(|p| p.join("stockfish")).filter(|p| p.is_file());
    meu.or_else(|| {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|p| p.join("stockfish"))
            .find(|p| p.is_file())
    })
}

fn baixa(avisa: &dyn Fn(Andamento), parar: &AtomicBool) -> Result<PathBuf, String> {
    if !cfg!(target_arch = "x86_64") {
        return Err("Instale o Stockfish neste computador para revisar partidas.".into());
    }
    let destino = pasta().ok_or("Não achei a pasta de dados.")?;
    std::fs::create_dir_all(&destino).map_err(|e| e.to_string())?;
    // Beside its final place: /tmp may be small and on another disk.
    let tmp = destino.join(format!("baixando-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let r = (|| {
        let sem_rede = |e: String| {
            log::warn!("[revisão] {e}");
            "Não consegui baixar o Stockfish. Tente de novo.".to_string()
        };
        let agente: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(1800)))
            .build()
            .into();
        let mut resposta = agente
            .get(PACOTE)
            .header("User-Agent", "linchat")
            .call()
            .map_err(|e| sem_rede(e.to_string()))?;
        let mut leitor = resposta
            .body_mut()
            .with_config()
            .limit(TAMANHO + 1)
            .reader();
        let tgz = tmp.join("pacote.tar.gz");
        let mut arquivo = std::fs::File::create(&tgz).map_err(|e| e.to_string())?;
        let (mut conta, mut soma, mut buf) = (0_u64, Sha256::new(), vec![0; 256 * 1024]);
        loop {
            if parar.load(Ordering::Relaxed) {
                return Err("Cancelado.".into());
            }
            let n = leitor.read(&mut buf).map_err(|e| sem_rede(e.to_string()))?;
            if n == 0 {
                break;
            }
            arquivo.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            soma.update(&buf[..n]);
            conta += n as u64;
            avisa(Andamento::Baixando(conta as f32 / TAMANHO as f32));
        }
        let hash: String = soma.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if hash != SHA256 {
            return Err(sem_rede(format!("o pacote veio diferente ({hash})")));
        }
        let abriu = Command::new("tar")
            .arg("xzf")
            .arg(&tgz)
            .arg("-C")
            .arg(&tmp)
            .arg(DENTRO)
            .status();
        if !abriu.is_ok_and(|s| s.success()) {
            return Err("Não consegui abrir o pacote do Stockfish.".into());
        }
        let fim = destino.join("stockfish");
        std::fs::rename(tmp.join(DENTRO), &fim).map_err(|e| e.to_string())?;
        Ok(fim)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

struct Motor {
    processo: Child,
    entrada: ChildStdin,
    saida: BufReader<ChildStdout>,
}

impl Motor {
    fn abre(caminho: &Path) -> std::io::Result<Self> {
        // Last in line for the processor: there may be a call going on.
        let mut processo = Command::new("nice")
            .args(["-n", "15"])
            .arg(caminho)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let sem = || std::io::Error::other("sem entrada ou saída");
        let entrada = processo.stdin.take().ok_or_else(sem)?;
        let saida = BufReader::new(processo.stdout.take().ok_or_else(sem)?);
        let mut m = Self {
            processo,
            entrada,
            saida,
        };
        m.manda("setoption name Hash value 32\nsetoption name MultiPV value 2\nisready")?;
        m.ate("readyok", |_| {})?;
        Ok(m)
    }

    fn manda(&mut self, s: &str) -> std::io::Result<()> {
        writeln!(self.entrada, "{s}")?;
        self.entrada.flush()
    }

    fn ate(&mut self, fim: &str, mut linha: impl FnMut(&str)) -> std::io::Result<()> {
        let mut s = String::new();
        loop {
            s.clear();
            if self.saida.read_line(&mut s)? == 0 {
                return Err(std::io::Error::other("o Stockfish fechou"));
            }
            linha(s.trim());
            if s.starts_with(fim) {
                return Ok(());
            }
        }
    }

    /// `lances` from the initial position: the repetitions count too.
    fn avalia(&mut self, lances: &[String], nos: u32) -> std::io::Result<Avaliacao> {
        self.busca(&format!("startpos moves {}", lances.join(" ")), nos)
    }

    fn busca(&mut self, posicao: &str, nos: u32) -> std::io::Result<Avaliacao> {
        self.manda(&format!("position {posicao}\ngo nodes {nos}"))?;
        let mut melhores: [Option<Linha>; 2] = [None, None];
        self.ate("bestmove", |s| {
            if let Some((qual, l)) = le_linha(s)
                && let Some(m) = melhores.get_mut(qual)
            {
                *m = Some(l);
            }
        })?;
        Ok(melhores.into_iter().flatten().collect())
    }
}

impl Drop for Motor {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
    }
}

/// `info depth 20 ... multipv 1 score cp 31 ... pv e2e4 e7e5`
fn le_linha(s: &str) -> Option<(usize, Linha)> {
    let p: Vec<&str> = s.strip_prefix("info ")?.split_whitespace().collect();
    let depois = |nome: &str| {
        let i = p.iter().position(|x| *x == nome)?;
        p.get(i + 1).copied()
    };
    // A bound is not an evaluation yet.
    if p.contains(&"lowerbound") || p.contains(&"upperbound") {
        return None;
    }
    let qual: usize = depois("multipv")?.parse().ok()?;
    let pv = p.iter().position(|x| *x == "pv")?;
    let mate = depois("mate").and_then(|v| v.parse::<i32>().ok());
    let cp = match mate {
        Some(m) if m > 0 => revisao::MATE - m,
        Some(m) => -revisao::MATE - m,
        None => depois("cp")?.parse().ok()?,
    };
    Some((
        qual.checked_sub(1)?,
        Linha {
            cp,
            mate,
            lances: p[pv + 1..]
                .iter()
                .take(8)
                .map(ToString::to_string)
                .collect(),
        },
    ))
}

/// Searches the positions `quais` with a few engines at once.
fn procura(
    caminho: &Path,
    lances: &[String],
    quais: &[usize],
    nos: u32,
    parar: &AtomicBool,
    andou: &(dyn Fn() + Sync),
) -> Result<Vec<(usize, Avaliacao)>, String> {
    let nucleos = std::thread::available_parallelism().map_or(2, usize::from);
    let fila: Mutex<VecDeque<usize>> = Mutex::new(quais.iter().copied().collect());
    let trabalha = || -> std::io::Result<Vec<(usize, Avaliacao)>> {
        let mut m = Motor::abre(caminho)?;
        let mut feitas = Vec::new();
        while !parar.load(Ordering::Relaxed)
            && let Some(i) = fila.lock().ok().and_then(|mut f| f.pop_front())
        {
            feitas.push((i, m.avalia(&lances[..i], nos)?));
            andou();
        }
        Ok(feitas)
    };
    let partes: Vec<std::io::Result<Vec<(usize, Avaliacao)>>> = std::thread::scope(|s| {
        let fios: Vec<_> = (0..(nucleos / 2).clamp(1, 6).min(quais.len()))
            .map(|_| s.spawn(trabalha))
            .collect();
        fios.into_iter()
            .map(|f| {
                f.join()
                    .unwrap_or_else(|_| Err(std::io::Error::other("pane")))
            })
            .collect()
    });
    let mut tudo = Vec::new();
    for p in partes {
        tudo.extend(p.map_err(|e| {
            log::warn!("[revisão] {e}");
            "O Stockfish não respondeu.".to_string()
        })?);
    }
    Ok(tudo)
}

pub(super) fn analisa(
    caminho: &Path,
    lances: &[String],
    parar: &AtomicBool,
    avisa: &(dyn Fn(Andamento) + Sync),
) -> Result<Vec<Avaliacao>, String> {
    let jogo = Jogo::de(lances);
    let abertas: Vec<usize> = (0..=lances.len())
        .filter(|i| jogo.posicao(*i).status() == cozy_chess::GameStatus::Ongoing)
        .collect();
    let feitas = AtomicUsize::new(0);
    let andou = || {
        let n = feitas.fetch_add(1, Ordering::Relaxed) + 1;
        avisa(Andamento::Analisando(0.6 * n as f32 / abertas.len() as f32));
    };
    let mut notas = vec![Vec::new(); lances.len() + 1];
    for (i, a) in procura(caminho, lances, &abertas, NOS, parar, &andou)? {
        notas[i] = a;
    }
    // A sacrifice or a trap deserves a second, deeper look.
    let de_novo: Vec<usize> = revisao::duvidosas(&jogo, &notas)
        .into_iter()
        .filter(|i| !notas[*i].is_empty())
        .collect();
    let feitas = AtomicUsize::new(0);
    let andou = || {
        let n = feitas.fetch_add(1, Ordering::Relaxed) + 1;
        avisa(Andamento::Analisando(
            0.6 + 0.4 * n as f32 / de_novo.len() as f32,
        ));
    };
    for (i, a) in procura(caminho, lances, &de_novo, NOS_DE_NOVO, parar, &andou)? {
        notas[i] = a;
    }
    if parar.load(Ordering::Relaxed) {
        return Err("Cancelado.".into());
    }
    Ok(notas)
}

/// Every answer to one position, for calibrating the labels.
#[cfg(test)]
pub(super) fn avalia_posicao(
    caminho: &Path,
    fen: &str,
    lances: &[String],
) -> std::io::Result<(Avaliacao, Vec<Avaliacao>)> {
    let mut m = Motor::abre(caminho)?;
    let antes = m.busca(&format!("fen {fen}"), NOS_DE_NOVO)?;
    let depois = lances
        .iter()
        .map(|l| m.busca(&format!("fen {fen} moves {l}"), NOS))
        .collect::<Result<_, _>>()?;
    Ok((antes, depois))
}

fn guardada(id: &str) -> Option<PathBuf> {
    // It comes from the server and becomes a file name.
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let dirs = directories::ProjectDirs::from("", "", "linchat")?;
    Some(dirs.cache_dir().join("xadrez").join(format!("{id}.json")))
}

/// Reviews a game in the background; the news come through the channel.
pub fn comeca(id: String, lances: Vec<String>) -> (Trabalho, UnboundedReceiver<Andamento>) {
    let parar = Arc::new(AtomicBool::new(false));
    let (tx, rx): (UnboundedSender<Andamento>, _) = unbounded();
    let trabalho = Trabalho {
        _parada: Arc::new(Parada(parar.clone())),
    };
    std::thread::spawn(move || {
        let avisa = |a| {
            let _ = tx.unbounded_send(a);
        };
        let pronta_de =
            |n: &[Avaliacao]| Andamento::Pronta(Arc::new(revisao::revisa(&Jogo::de(&lances), n)));
        let arquivo = guardada(&id);
        let pronta = arquivo
            .as_ref()
            .and_then(|a| std::fs::read(a).ok())
            .and_then(|t| serde_json::from_slice::<Vec<Avaliacao>>(&t).ok())
            .filter(|n| n.len() == lances.len() + 1);
        if let Some(n) = pronta {
            avisa(pronta_de(&n));
            return;
        }
        let r = instalado()
            .map_or_else(|| baixa(&avisa, &parar), Ok)
            .and_then(|c| analisa(&c, &lances, &parar, &avisa));
        match r {
            Ok(n) => {
                if let Some(a) = arquivo
                    && let Ok(t) = serde_json::to_vec(&n)
                {
                    let _ = a.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(a, t);
                }
                avisa(pronta_de(&n));
            }
            Err(e) => avisa(Andamento::Falhou(e)),
        }
    });
    (trabalho, rx)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reads_what_the_engine_says() {
        let s = "info depth 20 seldepth 26 multipv 2 score cp -31 nodes 9 nps 1 pv e7e5 g1f3";
        let (qual, l) = le_linha(s).unwrap();
        assert_eq!((qual, l.cp, l.mate), (1, -31, None));
        assert_eq!(l.lances, ["e7e5", "g1f3"]);
        let (_, l) = le_linha("info depth 9 multipv 1 score mate -3 pv e8f8").unwrap();
        assert_eq!((l.cp, l.mate), (3 - revisao::MATE, Some(-3)));
        assert!(le_linha("info depth 9 multipv 1 score cp 9 lowerbound pv e2e4").is_none());
        assert!(le_linha("info string NNUE evaluation").is_none());
    }
}
