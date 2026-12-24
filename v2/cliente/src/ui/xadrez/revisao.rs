//! What each move of a finished game was worth, and why. Works on the lines
//! that `motor` brings; nothing here talks to the engine.
//!
//! The cuts are the ones chess.com publishes (points of winning chance lost)
//! and the rare labels follow its descriptions:
//! <https://support.chess.com/en/articles/8572705>. They were checked against
//! its review of a real game (see the tests).

use std::collections::HashMap;
use std::sync::LazyLock;

use cozy_chess::{BitBoard, Board, Color as Lado, Move, Piece, Square, util};
use iced::Color;

use super::motor::Avaliacao;
use super::regras::{self, Jogo, Passo};
use crate::tema;

/// Mate in `n` is this many centipawns minus `n`.
pub const MATE: i32 = 30_000;
/// From here on the game was won without the sacrifice too.
const DECIDIDA: i32 = 950;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rotulo {
    Brilhante,
    Excelente,
    Traicoeiro,
    Livro,
    Melhor,
    Otimo,
    Bom,
    Imprecisao,
    Erro,
    Perdida,
    Capivarada,
}

impl Rotulo {
    pub const TODOS: [Self; 11] = [
        Self::Brilhante,
        Self::Excelente,
        Self::Traicoeiro,
        Self::Livro,
        Self::Melhor,
        Self::Otimo,
        Self::Bom,
        Self::Imprecisao,
        Self::Erro,
        Self::Perdida,
        Self::Capivarada,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Brilhante => "Brilhante",
            Self::Excelente => "Excelente",
            Self::Traicoeiro => "Traiçoeiro",
            Self::Livro => "Livro",
            Self::Melhor => "Melhor",
            Self::Otimo => "Ótimo",
            Self::Bom => "Bom",
            Self::Imprecisao => "Imprecisão",
            Self::Erro => "Erro",
            Self::Perdida => "Chance perdida",
            Self::Capivarada => "Capivarada",
        }
    }

    /// "Cf5 ___".
    pub fn frase(self) -> &'static str {
        match self {
            Self::Brilhante => "é brilhante",
            Self::Excelente => "é excelente",
            Self::Traicoeiro => "é traiçoeiro",
            Self::Livro => "é de livro",
            Self::Melhor => "é o melhor lance",
            Self::Otimo => "é ótimo",
            Self::Bom => "é bom",
            Self::Imprecisao => "é uma imprecisão",
            Self::Erro => "é um erro",
            Self::Perdida => "é uma chance perdida",
            Self::Capivarada => "é uma capivarada",
        }
    }

    pub fn cor(self) -> Color {
        tema::rgb(match self {
            Self::Brilhante => 0x26c2a3,
            Self::Excelente => 0x749bbf,
            Self::Traicoeiro => 0x7b61d9,
            Self::Livro => 0xd5a47d,
            Self::Melhor => 0x81b64c,
            Self::Otimo => 0x81b64c,
            Self::Bom => 0x95b776,
            Self::Imprecisao => 0xf7c631,
            Self::Erro => 0xffa459,
            Self::Perdida => 0xff7769,
            Self::Capivarada => 0xfa412d,
        })
    }

    pub fn ruim(self) -> bool {
        matches!(
            self,
            Self::Imprecisao | Self::Erro | Self::Perdida | Self::Capivarada
        )
    }

    /// Worth a mark in the list of moves and in the graph.
    pub fn chama_atencao(self) -> bool {
        self.ruim() || matches!(self, Self::Brilhante | Self::Excelente | Self::Traicoeiro)
    }
}

#[derive(Debug, Clone)]
pub struct Nota {
    pub rotulo: Rotulo,
    /// After the move, for white.
    pub cp: i32,
    pub mate: Option<i32>,
    pub por_que: String,
    /// What the engine would have played instead.
    pub melhor: Option<Passo>,
    precisao: f32,
}

#[derive(Debug, Clone)]
pub struct Revisao {
    pub notas: Vec<Nota>,
    /// Of white and of black, from 0 to 100.
    pub precisao: [Option<f32>; 2],
    pub abertura: Option<String>,
    /// Before the first move.
    inicio: i32,
}

impl Revisao {
    /// Evaluation for white after `n` moves.
    pub fn avaliacao(&self, n: usize) -> (i32, Option<i32>) {
        match n.checked_sub(1).and_then(|i| self.notas.get(i)) {
            Some(n) => (n.cp, n.mate),
            None => (self.inicio, None),
        }
    }

    pub fn conta(&self, r: Rotulo, lado: usize) -> usize {
        let dele = self.notas.iter().skip(lado).step_by(2);
        dele.filter(|n| n.rotulo == r).count()
    }
}

/// Chance of winning, from 0 to 100, of whoever has this evaluation.
pub fn chance(cp: i32) -> f32 {
    if cp.abs() > MATE - 1000 {
        return if cp > 0 { 100.0 } else { 0.0 };
    }
    100.0 / (1.0 + (-0.003_682_08 * cp as f32).exp())
}

// --- Openings ----------------------------------------------------------------------

/// Every position of the known openings, with the name of the ones that end a
/// line. By position, so another order of the same moves counts.
static LIVRO: LazyLock<HashMap<u64, Option<&'static str>>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    for linha in include_str!("../../../assets/xadrez/aberturas.tsv").lines() {
        let Some((lances, nome)) = linha.split_once('\t') else {
            continue;
        };
        let mut b = Board::default();
        for l in lances.split(' ') {
            let Ok(l) = util::parse_uci_move(&b, l) else {
                break;
            };
            b.play(l);
            m.entry(b.hash_without_ep()).or_insert(None);
        }
        m.insert(b.hash_without_ep(), Some(nome));
    }
    m
});

// --- Sacrifices and threats ----------------------------------------------------------

fn valor(p: Piece) -> i32 {
    match p {
        Piece::Pawn => 1,
        Piece::Knight | Piece::Bishop => 3,
        Piece::Rook => 5,
        Piece::Queen => 9,
        Piece::King => 0,
    }
}

fn lances(b: &Board) -> Vec<Move> {
    let mut v = Vec::with_capacity(48);
    b.generate_moves(|m| {
        v.extend(m);
        false
    });
    v
}

/// What the move takes, in points. A castling "takes" its own rook.
fn toma(b: &Board, m: Move) -> i32 {
    if b.color_on(m.to) == Some(!b.side_to_move()) {
        b.piece_on(m.to).map_or(0, valor)
    } else {
        0
    }
}

/// Points that whoever has the move wins by capturing on `c`, with every
/// recapture that follows; 0 when it is not worth it. Only legal captures: a
/// pinned piece does not attack.
fn troca(b: &Board, c: Square) -> i32 {
    let mais_barata = lances(b)
        .into_iter()
        .filter(|m| m.to == c && toma(b, *m) > 0)
        .min_by_key(|m| match b.piece_on(m.from) {
            Some(Piece::King) | None => 100,
            Some(p) => valor(p) - m.promotion.map_or(0, |p| valor(p) - 1),
        });
    let Some(m) = mais_barata else {
        return 0;
    };
    let ganho = toma(b, m);
    let mut depois = b.clone();
    depois.play(m);
    (ganho - troca(&depois, c)).max(0)
}

/// Every piece `lado` leaves to be taken, with the points lost; the most
/// valuable first. Pawns do not count.
fn ofertas(b: &Board, lado: Lado) -> Vec<(i32, Square)> {
    let pecas = b.colors(lado) & !b.pieces(Piece::Pawn) & !b.pieces(Piece::King);
    let mut v: Vec<_> = pecas
        .into_iter()
        .map(|c| (troca(b, c), c))
        .filter(|(v, _)| *v > 0)
        .collect();
    v.sort_by_key(|(v, _)| -v);
    v
}

/// Points given away by the move, discounting what it takes.
fn entrega(antes: &Board, m: Move) -> i32 {
    let mut depois = antes.clone();
    depois.play(m);
    let maior = ofertas(&depois, antes.side_to_move()).first().map(|o| o.0);
    maior.unwrap_or(0) - toma(antes, m)
}

/// The board as if the other side had passed; nothing in check.
fn passando(b: &Board) -> Option<Board> {
    b.null_move()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Truque {
    /// The piece left there, and whether the move itself exposed it.
    Sacrificio(Square, bool),
    Garfo,
    AmeacaDeMate,
    /// The next move would attack two loose pieces from this square.
    AmeacaDeGarfo(Square),
}

fn sacrificio(antes: &Board, m: Move) -> Option<Truque> {
    let eu = antes.side_to_move();
    let mut depois = antes.clone();
    depois.play(m);
    let ganho = toma(antes, m);
    let dadas: Vec<_> = ofertas(&depois, eu)
        .into_iter()
        .filter(|(v, _)| v - ganho >= 2)
        .collect();
    // With two pieces to be taken, the one this move put there is the gift.
    let ja_estava = |c: Square| {
        c != m.to && antes.colors(eu).has(c) && passando(antes).is_some_and(|b| troca(&b, c) >= 2)
    };
    let nova = dadas.iter().find(|(_, c)| !ja_estava(*c));
    let (v, onde) = *nova.or(dadas.first())?;
    // Saving the queen from a fork is not giving the rook.
    let havia = passando(antes).map_or_else(Vec::new, |b| ofertas(&b, eu));
    if nova.is_none() && havia.iter().any(|(w, c)| *c != onde && *w > v) {
        return None;
    }
    // Losing what could not be saved is not giving it.
    let salvava = lances(antes)
        .iter()
        .any(|o| entrega(antes, *o) <= v - ganho - 2);
    salvava.then_some(Truque::Sacrificio(onde, nova.is_some()))
}

fn tem_mate(b: &Board) -> bool {
    lances(b).into_iter().any(|m| {
        let mut d = b.clone();
        d.play(m);
        d.status() == cozy_chess::GameStatus::Won
    })
}

fn ataques(p: Piece, lado: Lado, c: Square, ocupadas: BitBoard) -> BitBoard {
    match p {
        Piece::Pawn => cozy_chess::get_pawn_attacks(c, lado),
        Piece::Knight => cozy_chess::get_knight_moves(c),
        Piece::Bishop => cozy_chess::get_bishop_moves(c, ocupadas),
        Piece::Rook => cozy_chess::get_rook_moves(c, ocupadas),
        Piece::Queen => {
            cozy_chess::get_bishop_moves(c, ocupadas) | cozy_chess::get_rook_moves(c, ocupadas)
        }
        Piece::King => cozy_chess::get_king_moves(c),
    }
}

/// `c` is protected by `lado`.
fn defendida(b: &Board, c: Square, lado: Lado) -> bool {
    let ocupadas = b.occupied();
    b.colors(lado)
        .into_iter()
        .filter(|d| *d != c)
        .any(|d| ataques(b.piece_on(d).unwrap_or(Piece::King), lado, d, ocupadas).has(c))
}

/// Two or more things worth taking, attacked at once by the piece on `c`,
/// which cannot be simply captured.
fn garfo(depois: &Board, c: Square) -> Option<Vec<Square>> {
    let dele = depois.side_to_move();
    let p = depois.piece_on(c)?;
    if p == Piece::King || troca(depois, c) > 0 {
        return None;
    }
    let alvos: Vec<Square> = (ataques(p, !dele, c, depois.occupied()) & depois.colors(dele))
        .into_iter()
        .filter(|a| {
            depois.piece_on(*a).is_some_and(|q| {
                q == Piece::King
                    || valor(q) > valor(p)
                    || (q != Piece::Pawn && !defendida(depois, *a, dele))
            })
        })
        .collect();
    (alvos.len() >= 2).then_some(alvos)
}

/// What makes the move hard to face, if anything.
fn truque(antes: &Board, m: Move) -> Option<Truque> {
    if let Some(s) = sacrificio(antes, m) {
        return Some(s);
    }
    let mut depois = antes.clone();
    depois.play(m);
    if garfo(&depois, m.to).is_some() {
        return Some(Truque::Garfo);
    }
    let segue = passando(&depois)?;
    if tem_mate(&segue) {
        return (!tem_mate(antes)).then_some(Truque::AmeacaDeMate);
    }
    // Only what this move made possible: before it, there was no such fork.
    let havia = garfos_de(antes, m.from);
    garfos_de(&segue, m.to)
        .into_iter()
        .find(|c| !havia.contains(c))
        .map(Truque::AmeacaDeGarfo)
}

/// Squares from which the piece on `c` would attack two things.
fn garfos_de(b: &Board, c: Square) -> Vec<Square> {
    lances(b)
        .into_iter()
        .filter(|m| {
            let mut d = b.clone();
            d.play(*m);
            m.from == c && garfo(&d, m.to).is_some()
        })
        .map(|m| m.to)
        .collect()
}

fn mesmo_tipo(a: Option<Truque>, b: Option<Truque>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::mem::discriminant(&a) == std::mem::discriminant(&b),
        _ => false,
    }
}

/// Towards one's own side of the board.
fn recua(antes: &Board, m: Move) -> bool {
    let (de, para) = (m.from.rank() as i32, m.to.rank() as i32);
    if antes.side_to_move() == Lado::White {
        para < de
    } else {
        para > de
    }
}

// --- Labels --------------------------------------------------------------------------

/// Everything about one move that the labels look at.
struct Lance<'a> {
    antes: &'a Board,
    passo: &'a Passo,
    lance: Move,
    melhor: Option<Move>,
    /// For whoever moved: best, second best and what was played.
    cp: i32,
    segundo: Option<i32>,
    depois_cp: i32,
    perda: f32,
    recaptura: bool,
    unico: bool,
    /// The two best answers of the other side, and how much worse the second is.
    respostas: Vec<Move>,
    resposta_unica: f32,
}

fn cp_no_fim(b: &Board) -> i32 {
    match b.status() {
        // Whoever has the move was mated.
        cozy_chess::GameStatus::Won => -MATE,
        _ => 0,
    }
}

fn mede<'a>(jogo: &'a Jogo, notas: &[Avaliacao], i: usize) -> Lance<'a> {
    let antes = jogo.posicao(i);
    let passo = &jogo.passos[i];
    let le = |s: &str| util::parse_uci_move(antes, s).ok();
    // The name was written from a legal move.
    let lance = le(&passo.uci).unwrap_or(Move {
        from: passo.de,
        to: passo.para,
        promotion: None,
    });
    let linhas = &notas[i];
    let depois = &notas[i + 1];
    let melhor = linhas
        .first()
        .and_then(|l| l.lances.first())
        .and_then(|l| le(l));
    let depois_cp = -depois
        .first()
        .map_or_else(|| cp_no_fim(&passo.depois), |l| l.cp);
    let cp = linhas.first().map_or(depois_cp, |l| l.cp);
    let perda = if melhor == Some(lance) {
        0.0
    } else {
        (chance(cp) - chance(depois_cp)).max(0.0)
    };
    let recaptura = i > 0
        && passo.captura.is_some()
        && jogo.passos[i - 1].captura.is_some()
        && jogo.passos[i - 1].para == passo.para;
    Lance {
        antes,
        passo,
        lance,
        melhor,
        cp,
        segundo: linhas.get(1).map(|l| l.cp),
        depois_cp,
        perda,
        recaptura,
        unico: lances(antes).len() == 1,
        respostas: depois
            .iter()
            .filter_map(|l| util::parse_uci_move(&passo.depois, l.lances.first()?).ok())
            .collect(),
        resposta_unica: match depois.as_slice() {
            [a, b] => chance(a.cp) - chance(b.cp),
            _ => 0.0,
        },
    }
}

impl Lance<'_> {
    fn eh_o_melhor(&self) -> bool {
        self.melhor == Some(self.lance)
    }

    /// Distance to the second best move, in points of winning chance.
    fn folga(&self) -> f32 {
        self.segundo.map_or(0.0, |s| chance(self.cp) - chance(s))
    }

    /// A good sacrifice of a piece: the best move or almost, not in a bad
    /// position afterwards nor already winning without it.
    fn brilhante(&self) -> bool {
        let sem_ele = if self.eh_o_melhor() {
            self.segundo.unwrap_or(self.cp)
        } else {
            self.cp
        };
        if self.unico
            || self.recaptura
            || self.perda > 2.0
            || self.depois_cp < -40
            || sem_ele >= DECIDIDA
        {
            return false;
        }
        match sacrificio(self.antes, self.lance) {
            Some(Truque::Sacrificio(_, true)) => true,
            // Ignoring an attack on a piece only when nothing else was as good.
            Some(Truque::Sacrificio(_, false)) => self.eh_o_melhor() && self.folga() >= 5.0,
            _ => false,
        }
    }

    /// The other side can easily go wrong: there is a single good answer, or
    /// what was offered should not be taken.
    fn dificil(&self, t: Truque) -> bool {
        let isca = |c: Square| self.respostas.iter().all(|m| m.to != c);
        match t {
            // A piece that was already attacked is only a trap if it is bait.
            Truque::Sacrificio(c, nova) => isca(c) || (nova && self.resposta_unica >= 8.0),
            // A move further away is harder to see, so more answers may hold.
            Truque::AmeacaDeGarfo(_) => self.resposta_unica >= 4.0,
            _ => self.resposta_unica >= 8.0,
        }
    }

    /// Not the best, but it sets a problem.
    fn traicoeiro(&self) -> bool {
        if !(2.0..=10.0).contains(&self.perda)
            || self.unico
            || self.recaptura
            || self.depois_cp.abs() >= DECIDIDA
            || recua(self.antes, self.lance)
        {
            return false;
        }
        let meu = truque(self.antes, self.lance);
        meu.is_some_and(|t| self.dificil(t))
            && (matches!(meu, Some(Truque::AmeacaDeGarfo(_)))
                || !mesmo_tipo(meu, self.melhor.and_then(|m| truque(self.antes, m))))
    }

    fn rotulo(&self, livro: bool, perda_anterior: f32) -> Rotulo {
        if self.brilhante() {
            return Rotulo::Brilhante;
        }
        if livro {
            return Rotulo::Livro;
        }
        if self.eh_o_melhor() {
            let de_graca = toma(self.antes, self.lance) > 1 && troca(self.antes, self.lance.to) > 1;
            let salvou = !self.unico
                && !self.recaptura
                && !de_graca
                && self.folga() >= 15.0
                && chance(self.cp) < 97.0;
            return if salvou {
                Rotulo::Excelente
            } else {
                Rotulo::Melhor
            };
        }
        if self.traicoeiro() {
            return Rotulo::Traicoeiro;
        }
        // In a lost game the chance hardly moves, but walking into a mate
        // is still a mistake.
        let deixou_mate = self.depois_cp < 1000 - MATE && self.cp >= 1000 - MATE;
        match self.perda {
            p if p > 10.0 && perda_anterior > 10.0 && chance(self.depois_cp) >= 40.0 => {
                Rotulo::Perdida
            }
            p if p > 20.0 => Rotulo::Capivarada,
            p if p > 10.0 || deixou_mate => Rotulo::Erro,
            p if p > 5.0 => Rotulo::Imprecisao,
            p if p > 2.0 => Rotulo::Bom,
            _ => Rotulo::Otimo,
        }
    }
}

/// Positions to search again: the ones around what looks like a rare label.
pub fn duvidosas(jogo: &Jogo, notas: &[Avaliacao]) -> Vec<usize> {
    let mut v: Vec<usize> = (0..jogo.passos.len())
        .filter(|i| {
            let l = mede(jogo, notas, *i);
            let quase = l.perda <= 14.0 && l.depois_cp > -200 && !l.recaptura && !l.unico;
            quase && truque(l.antes, l.lance).is_some()
        })
        .flat_map(|i| [i, i + 1])
        .collect();
    v.dedup();
    v
}

pub fn revisa(jogo: &Jogo, avaliacoes: &[Avaliacao]) -> Revisao {
    let mut notas = Vec::with_capacity(jogo.passos.len());
    let (mut anterior, mut no_livro, mut abertura) = (0.0, true, None);
    for i in 0..jogo.passos.len() {
        let l = mede(jogo, avaliacoes, i);
        let conhecida = LIVRO.get(&l.passo.depois.hash_without_ep());
        no_livro &= conhecida.is_some();
        if let Some(Some(nome)) = conhecida
            && no_livro
        {
            abertura = Some((*nome).to_string());
        }
        let rotulo = l.rotulo(no_livro, anterior);
        anterior = if rotulo == Rotulo::Livro {
            0.0
        } else {
            l.perda
        };
        let sinal = if i % 2 == 0 { 1 } else { -1 };
        notas.push(Nota {
            rotulo,
            cp: sinal * l.depois_cp,
            mate: avaliacoes[i + 1]
                .first()
                .and_then(|x| x.mate)
                .map(|m| -sinal * m),
            por_que: if rotulo == Rotulo::Livro {
                abertura
                    .clone()
                    .unwrap_or_else(|| "Lance conhecido de abertura.".into())
            } else {
                explica(&l, rotulo, &avaliacoes[i], &avaliacoes[i + 1])
            },
            melhor: l
                .melhor
                .filter(|m| *m != l.lance && rotulo != Rotulo::Livro)
                .and_then(|_| jogo.alternativa(i, avaliacoes[i].first()?.lances.first()?)),
            precisao: (103.1668 * (-0.043_54 * l.perda).exp() - 3.1669).clamp(0.0, 100.0),
        });
    }
    let precisao = [0, 1].map(|lado| precisao(&notas, lado));
    Revisao {
        notas,
        precisao,
        abertura,
        inicio: avaliacoes[0].first().map_or(0, |l| l.cp),
    }
}

/// The way lichess does it: the mean weighted by how sharp the game was at the
/// time, averaged with the harmonic mean, which feels the big mistakes.
fn precisao(notas: &[Nota], lado: usize) -> Option<f32> {
    let mut chances = vec![50.0];
    chances.extend(notas.iter().map(|n| chance(n.cp)));
    let janela = (notas.len() / 10).clamp(2, 8);
    let (mut soma, mut pesos, mut inversos, mut n) = (0.0, 0.0, 0.0, 0.0);
    for (i, nota) in notas.iter().enumerate().skip(lado).step_by(2) {
        if nota.rotulo == Rotulo::Livro {
            continue;
        }
        let comeco = (i + 1)
            .saturating_sub(janela / 2)
            .min(chances.len().saturating_sub(janela));
        let trecho = &chances[comeco..(comeco + janela).min(chances.len())];
        let media = trecho.iter().sum::<f32>() / trecho.len() as f32;
        let variancia =
            trecho.iter().map(|c| (c - media).powi(2)).sum::<f32>() / trecho.len() as f32;
        let peso = variancia.sqrt().clamp(0.5, 12.0);
        soma += nota.precisao * peso;
        pesos += peso;
        inversos += 1.0 / nota.precisao.max(1.0);
        n += 1.0;
    }
    (n > 0.0).then(|| f32::midpoint(soma / pesos, n / inversos))
}

// --- Why -------------------------------------------------------------------------------

fn nome(p: Piece) -> &'static str {
    match p {
        Piece::Pawn => "o peão",
        Piece::Knight => "o cavalo",
        Piece::Bishop => "o bispo",
        Piece::Rook => "a torre",
        Piece::Queen => "a dama",
        Piece::King => "o rei",
    }
}

/// The ending of an adjective: "capturado", "capturada".
fn genero(p: Piece) -> &'static str {
    if matches!(p, Piece::Rook | Piece::Queen) {
        "a"
    } else {
        "o"
    }
}

/// The front piece cannot leave without exposing a better one behind it.
fn cravada(depois: &Board, c: Square) -> Option<(Piece, Piece)> {
    let dele = depois.side_to_move();
    let p = depois.piece_on(c)?;
    if !matches!(p, Piece::Bishop | Piece::Rook | Piece::Queen) {
        return None;
    }
    let tudo = depois.occupied();
    let vistas = ataques(p, !dele, c, tudo) & depois.colors(dele);
    vistas.into_iter().find_map(|frente| {
        let q = depois
            .piece_on(frente)
            .filter(|q| !matches!(q, Piece::King | Piece::Pawn))?;
        let sem = tudo & !frente.bitboard();
        // Only what is behind that piece, in the same line.
        let novas = ataques(p, !dele, c, sem) & !ataques(p, !dele, c, tudo) & depois.colors(dele);
        let atras = novas
            .into_iter()
            .filter_map(|a| depois.piece_on(a))
            .find(|a| *a == Piece::King || valor(*a) > valor(q))?;
        Some((q, atras))
    })
}

/// What the pieces on these squares are, joined: "a dama e a torre".
fn lista(b: &Board, casas: &[Square]) -> String {
    let nomes: Vec<&str> = casas
        .iter()
        .filter_map(|c| b.piece_on(*c))
        .map(nome)
        .take(3)
        .collect();
    nomes.join(" e ")
}

/// What an answer brings: ", com garfo: ataca a dama e a torre".
fn ganho(b: &Board, m: Move) -> String {
    let mut depois = b.clone();
    depois.play(m);
    if let Some(alvos) = garfo(&depois, m.to) {
        return format!(", com garfo: ataca {}", lista(&depois, &alvos));
    }
    match b.piece_on(m.to) {
        Some(p) if toma(b, m) > 0 && troca(b, m.to) > 0 => format!(" e ganha {}", nome(p)),
        _ => String::new(),
    }
}

fn explica(l: &Lance, r: Rotulo, antes: &Avaliacao, depois: &Avaliacao) -> String {
    let b = &l.passo.depois;
    match b.status() {
        cozy_chess::GameStatus::Won => return "Xeque-mate.".into(),
        cozy_chess::GameStatus::Drawn => return "A posição fica empatada.".into(),
        cozy_chess::GameStatus::Ongoing => {}
    }
    let eu = l.antes.side_to_move();
    let em = |b: &Board, s: &str| {
        util::parse_uci_move(b, s)
            .ok()
            .map(|m| regras::nome_do_lance(b, m))
    };
    let resposta = depois
        .first()
        .and_then(|x| x.lances.first())
        .and_then(|s| em(b, s));
    let melhor = l.melhor.map(|m| regras::nome_do_lance(l.antes, m));
    let mut frases: Vec<String> = Vec::new();

    // Mates, for both sides.
    let mate = depois.first().and_then(|x| x.mate);
    let tinha = antes.first().and_then(|x| x.mate);
    match (mate, tinha) {
        (Some(m), _) if m < 0 => frases.push(format!("Força mate em {}.", -m)),
        (Some(m), Some(t)) if t < 0 => frases.push(format!("O mate em {m} já não tinha defesa.")),
        (Some(m), _) => frases.push(match &resposta {
            Some(s) => format!("Permite mate em {m}, começando com {s}."),
            None => format!("Permite mate em {m}."),
        }),
        (None, Some(t)) if t > 0 => frases.push(format!("Havia mate em {t}.")),
        _ => {}
    }
    let em_mate = !frases.is_empty();

    let truque = truque(l.antes, l.lance);
    match r {
        Rotulo::Brilhante => {
            if let Some(Truque::Sacrificio(c, _)) = truque
                && let Some(p) = b.piece_on(c)
            {
                frases.push(format!("Deixa {} em {c} de presente, e compensa.", nome(p)));
                // The line where the gift is accepted, when it is the main one.
                if let Some([a, d, ..]) = depois.first().map(|x| x.lances.as_slice())
                    && let Ok(m) = util::parse_uci_move(b, a)
                    && m.to == c
                {
                    let mut aceito = b.clone();
                    aceito.play(m);
                    if let (Some(a), Some(d)) = (&resposta, em(&aceito, d)) {
                        frases.push(format!("Se {a}, vem {d}."));
                    }
                }
            }
        }
        Rotulo::Traicoeiro => {
            frases.push(match truque {
                Some(Truque::Sacrificio(c, _)) => format!(
                    "Uma isca: {} em {c} parece de graça.",
                    b.piece_on(c).map_or("a peça", nome)
                ),
                Some(Truque::AmeacaDeGarfo(c)) => {
                    format!("Prepara um ataque duplo em {c}, e poucas respostas seguram.")
                }
                Some(Truque::Garfo) => "Um garfo que assusta mais do que machuca.".into(),
                _ => "Ameaça mate no próximo lance.".into(),
            });
            if let Some(s) = &resposta {
                frases.push(if l.resposta_unica >= 8.0 {
                    format!("Só {s} resolve.")
                } else if matches!(truque, Some(Truque::Sacrificio(..))) {
                    format!("O certo é não aceitar e jogar {s}.")
                } else {
                    format!("A melhor resposta é {s}.")
                });
            }
        }
        Rotulo::Excelente => frases.push("Era o único lance realmente bom aqui.".into()),
        Rotulo::Perdida => {
            frases.push("O adversário tinha errado, e a chance passou.".into());
        }
        _ => {}
    }

    if r.ruim() {
        if !em_mate
            && let Some((_, c)) = ofertas(b, eu).first().copied()
            && let Some(p) = b.piece_on(c)
        {
            frases.push(format!(
                "Deixa {} em {c} para ser tomad{}.",
                nome(p),
                genero(p)
            ));
        } else if !em_mate && let Some(s) = &resposta {
            frases.push(format!(
                "O adversário responde {s}{}.",
                l.respostas.first().map_or(String::new(), |m| ganho(b, *m))
            ));
        }
        if let Some(m) = &melhor {
            frases.push(format!("Melhor era {m}."));
        }
        return frases.join(" ");
    }
    if matches!(r, Rotulo::Brilhante | Rotulo::Traicoeiro) {
        return frases.join(" ");
    }
    if let Some(alvos) = garfo(b, l.passo.para) {
        frases.push(format!("Garfo: ataca {}.", lista(b, &alvos)));
    } else if let Some((q, a)) = cravada(b, l.passo.para) {
        frases.push(format!(
            "Crava {}, que não sai sem expor {}.",
            nome(q),
            nome(a)
        ));
    } else if let Some((_, p)) = l.passo.captura {
        let volta = troca(b, l.passo.para) > 0;
        frases.push(if l.recaptura {
            "Retoma a peça.".into()
        } else if volta || p == Piece::Pawn {
            format!("Toma {}.", nome(p))
        } else {
            format!("Ganha {}.", nome(p))
        });
    } else if l.passo.torre.is_some() {
        frases.push("Põe o rei em segurança.".into());
    } else if l.passo.xeque() {
        frases.push("Dá xeque.".into());
    }
    if frases.is_empty() {
        frases.push(match (l.unico, &melhor) {
            (true, _) => "Era o único lance possível.".into(),
            (_, Some(m)) if !l.eh_o_melhor() => format!("Lance sólido. O motor prefere {m}."),
            _ => "O motor jogaria o mesmo.".into(),
        });
    }
    frases.join(" ")
}

/// "+1.3", "−0.4", "M5".
pub fn placar(cp: i32, mate: Option<i32>) -> String {
    match mate {
        Some(m) => format!("M{}", m.abs()),
        None if cp >= MATE - 1000 => "1–0".into(),
        None if cp <= 1000 - MATE => "0–1".into(),
        None if cp.abs() < 5 => "0,0".into(),
        None => format!("{:+.1}", cp as f32 / 100.0)
            .replace('-', "−")
            .replace('.', ","),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn tabuleiro(fen: &str) -> Board {
        fen.parse().unwrap()
    }

    fn lance(b: &Board, s: &str) -> Move {
        util::parse_uci_move(b, s).unwrap()
    }

    #[test]
    fn a_sacrifice_is_a_piece_given_by_choice() {
        // Légal: the knight leaves and the queen stays to be taken.
        let legal =
            tabuleiro("rn1qkbnr/ppp2p1p/3p2p1/4p3/2B1P1b1/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 0 5");
        assert_eq!(
            sacrificio(&legal, lance(&legal, "f3e5")),
            Some(Truque::Sacrificio(Square::D1, true))
        );
        // A bishop on h7 that only the king can take.
        let grego = tabuleiro("rnbq1rk1/pppnbppp/4p3/3pP3/3P4/2NB1N2/PPP2PPP/R1BQK2R w KQ - 0 7");
        assert!(sacrificio(&grego, lance(&grego, "d3h7")).is_some());
        // A protected knight, an equal trade and a castling give nothing.
        assert_eq!(sacrificio(&grego, lance(&grego, "c3b5")), None);
        assert_eq!(sacrificio(&grego, lance(&grego, "e1g1")), None);
        // A knight with no way out is lost, not given.
        let preso = tabuleiro("4k2N/5p2/6p1/8/8/8/b7/4K3 w - - 0 1");
        assert_eq!(sacrificio(&preso, lance(&preso, "e1d2")), None);
    }

    #[test]
    fn forks_and_threats_of_mate() {
        let b = tabuleiro("r3k3/8/8/3N4/8/8/8/4K3 w q - 0 1");
        assert_eq!(truque(&b, lance(&b, "d5c7")), Some(Truque::Garfo));
        let b = tabuleiro("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1");
        assert_eq!(truque(&b, lance(&b, "h2h3")), None);
        let b = tabuleiro("r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/8/PPPP1PPP/RNBQK1NR w KQkq - 2 3");
        assert_eq!(truque(&b, lance(&b, "d1h5")), Some(Truque::AmeacaDeMate));
        // Next is Qf3, on the knight and on the rook (tricky on chess.com).
        let b = tabuleiro("r3r1k1/ppp2ppp/2nb4/3N4/3P1P1q/P2QP1P1/1P5P/R1B1K2R b KQ - 0 1");
        assert_eq!(
            truque(&b, lance(&b, "h4g4")),
            Some(Truque::AmeacaDeGarfo(Square::F3))
        );
    }

    #[test]
    fn another_order_of_the_same_opening_is_known() {
        let jogo = Jogo::de(&["e2e4", "b8c6", "g1f3", "e7e5", "b1c3"].map(String::from));
        let nome = LIVRO.get(&jogo.atual().hash_without_ep());
        assert_eq!(nome, Some(&Some("Três Cavalos")));
    }

    #[test]
    fn bait_that_should_not_be_taken_is_tricky() {
        // The fishing pole: the knight on g4 stays to be taken, and hxg4 loses.
        let jogo = Jogo::de(
            &[
                "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "g8f6", "e1g1", "f6g4", "h2h3", "h7h5",
            ]
            .map(String::from),
        );
        let linha = |cp, l: &str| super::super::motor::Linha {
            cp,
            mate: None,
            lances: vec![l.into()],
        };
        let mut notas: Vec<Avaliacao> = vec![vec![linha(0, "a2a3")]; 11];
        notas[9] = vec![linha(-100, "g4f6"), linha(-160, "d7d5")];
        notas[10] = vec![linha(170, "d2d3"), linha(160, "c2c3")];
        let l = mede(&jogo, &notas, 9);
        assert_eq!(l.rotulo(false, 0.0), Rotulo::Traicoeiro);
        // If taking it is one of the good answers, it is only a loose piece.
        notas[10] = vec![linha(170, "h3g4"), linha(160, "c2c3")];
        let l = mede(&jogo, &notas, 9);
        assert_eq!(l.rotulo(false, 0.0), Rotulo::Imprecisao);
    }

    #[test]
    fn scores_as_people_read_them() {
        assert_eq!(placar(130, None), "+1,3");
        assert_eq!(placar(-40, None), "−0,4");
        assert_eq!(placar(MATE - 3, Some(3)), "M3");
    }

    /// A real game reviewed by chess.com (19.Nf5+ brilliant, 9.Nxf7 great,
    /// 8...h6 blunder, three book moves, nothing tricky). Needs Stockfish:
    /// `cargo test -p linchat como_o_chesscom -- --ignored --nocapture`
    #[test]
    #[ignore = "needs Stockfish"]
    fn como_o_chesscom() {
        let lances: Vec<String> = "e2e4 b8c6 g1f3 e7e5 b1c3 d7d5 f1b5 a7a6 b5a4 b7b5 a4b3 g8f6 e1g1 d5e4 f3g5 h7h6 g5f7 d8d4 f7h8 c6b4 b3f7 e8e7 c3e2 d4c5 c2c3 b4d5 d2d4 e5d4 e2d4 c8g4 d1d2 g7g5 d2c2 f8g7 c1e3 g7h8 d4f5 e7f7 e3c5 g4f5 a1d1 d5f4 g2g3 e4e3 c2f5 f4e2 g1g2 g5g4 d1d7 f7e8 f5e6"
            .split(' ')
            .map(String::from)
            .collect();
        let r = analisada(&lances);
        for (i, r) in [
            (4, Rotulo::Livro),
            (15, Rotulo::Capivarada),
            (16, Rotulo::Excelente),
            (36, Rotulo::Brilhante),
            (47, Rotulo::Erro),
        ]
        .map(|(i, l)| (i, (r.notas[i].rotulo, l)))
        {
            assert_eq!(r.0, r.1, "lance {i}");
        }
        assert_eq!(r.conta(Rotulo::Brilhante, 0), 1);
        assert_eq!(r.conta(Rotulo::Brilhante, 1), 0);
        assert_eq!(r.conta(Rotulo::Traicoeiro, 0), 0);
        assert_eq!(r.conta(Rotulo::Traicoeiro, 1), 0);
    }

    /// Any game: `LANCES="e2e4 e7e5 ..." cargo test -p linchat revisa_uma -- --ignored --nocapture`
    #[test]
    #[ignore = "needs Stockfish"]
    fn revisa_uma() {
        let lances: Vec<String> = std::env::var("LANCES")
            .unwrap()
            .split_whitespace()
            .map(String::from)
            .collect();
        analisada(&lances);
    }

    /// The label of every move of one position:
    /// `FEN="..." cargo test -p linchat cada_lance_de -- --ignored --nocapture`
    #[test]
    #[ignore = "needs Stockfish"]
    fn cada_lance_de() {
        let fen = std::env::var("FEN").unwrap();
        let caminho = std::env::var("STOCKFISH").unwrap();
        let b = tabuleiro(&fen);
        let ucis: Vec<String> = lances(&b)
            .into_iter()
            .map(|m| util::display_uci_move(&b, m).to_string())
            .collect();
        let (antes, depois) =
            super::super::motor::avalia_posicao(caminho.as_ref(), &fen, &ucis).unwrap();
        for (uci, d) in ucis.iter().zip(depois) {
            let mut jogo = Jogo::em(b.clone());
            assert!(jogo.joga(uci));
            let notas = [antes.clone(), d];
            let l = mede(&jogo, &notas, 0);
            let r = revisa(&jogo, &notas);
            println!(
                "{:7} {:>6} perda {:5.1} folga da resposta {:5.1} {:?} {}",
                jogo.passos[0].nome,
                l.depois_cp,
                l.perda,
                l.resposta_unica,
                truque(l.antes, l.lance),
                r.notas[0].rotulo.nome(),
            );
        }
    }

    fn analisada(lances: &[String]) -> Revisao {
        let caminho = std::env::var("STOCKFISH").unwrap();
        let parar = std::sync::atomic::AtomicBool::new(false);
        let comeco = std::time::Instant::now();
        let a = super::super::motor::analisa(caminho.as_ref(), lances, &parar, &|_| {}).unwrap();
        let jogo = Jogo::de(lances);
        let r = revisa(&jogo, &a);
        println!("{:?} {:?} {:?}", comeco.elapsed(), r.abertura, r.precisao);
        for (i, n) in r.notas.iter().enumerate() {
            println!(
                "{:2}{} {:7} {:>6} {:14} {}",
                i / 2 + 1,
                if i % 2 == 0 { "." } else { "…" },
                jogo.passos[i].nome,
                placar(n.cp, n.mate),
                n.rotulo.nome(),
                n.por_que
            );
        }
        r
    }
}
