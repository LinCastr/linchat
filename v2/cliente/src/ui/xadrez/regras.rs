//! Chess rules for the screen, on top of `cozy-chess`. In a game between
//! people the server has the last word; here the same rules show where a piece
//! can go, name the moves and run the games against the computer.

use cozy_chess::{BitBoard, Board, Color, File, GameStatus, Move, Piece, Rank, Square, util};

use super::Fim;

#[derive(Debug, Clone)]
pub struct Passo {
    pub uci: String,
    /// The move as people write it, with Portuguese initials ("Cf3").
    pub nome: String,
    pub de: Square,
    pub para: Square,
    /// Where the captured piece was (beside the pawn in an en passant).
    pub captura: Option<(Square, Piece)>,
    /// The rook of a castling.
    pub torre: Option<(Square, Square)>,
    pub depois: Board,
}

impl Passo {
    pub fn xeque(&self) -> bool {
        !self.depois.checkers().is_empty()
    }
}

/// A game, move by move, from the initial position.
#[derive(Debug, Clone, Default)]
pub struct Jogo {
    inicio: Board,
    pub passos: Vec<Passo>,
}

impl Jogo {
    pub fn de(lances: &[String]) -> Self {
        let mut j = Self::default();
        for l in lances {
            if !j.joga(l) {
                log::warn!("[xadrez] lance que não entendi: {l}");
                break;
            }
        }
        j
    }

    #[cfg(test)]
    pub fn em(inicio: Board) -> Self {
        Self {
            inicio,
            passos: Vec::new(),
        }
    }

    /// The board after `n` moves.
    pub fn posicao(&self, n: usize) -> &Board {
        match n.checked_sub(1) {
            Some(i) => self.passos.get(i).map_or(self.atual(), |p| &p.depois),
            None => &self.inicio,
        }
    }

    pub fn atual(&self) -> &Board {
        self.passos.last().map_or(&self.inicio, |p| &p.depois)
    }

    pub fn joga(&mut self, uci: &str) -> bool {
        let antes = self.atual();
        let Ok(lance) = util::parse_uci_move(antes, uci) else {
            return false;
        };
        if !antes.is_legal(lance) {
            return false;
        }
        let eu = antes.side_to_move();
        let peca = antes.piece_on(lance.from);
        // The library writes a castling as "king takes its own rook".
        let roque = antes.color_on(lance.to) == Some(eu);
        let (para, torre) = if roque {
            let curto = lance.to.file() > lance.from.file();
            let (rei, t) = if curto {
                (File::G, File::F)
            } else {
                (File::C, File::D)
            };
            let linha = lance.from.rank();
            (
                Square::new(rei, linha),
                Some((lance.to, Square::new(t, linha))),
            )
        } else {
            (lance.to, None)
        };
        let captura = if roque {
            None
        } else if let Some(p) = antes.piece_on(lance.to) {
            Some((lance.to, p))
        } else if peca == Some(Piece::Pawn) && lance.from.file() != lance.to.file() {
            Some((Square::new(lance.to.file(), lance.from.rank()), Piece::Pawn))
        } else {
            None
        };
        let nome = nome_do_lance(antes, lance);
        let mut depois = antes.clone();
        depois.play_unchecked(lance);
        self.passos.push(Passo {
            uci: util::display_uci_move(antes, lance).to_string(),
            nome,
            de: lance.from,
            para,
            captura,
            torre,
            depois,
        });
        true
    }

    /// What another move after the first `n` would have done.
    pub fn alternativa(&self, n: usize, uci: &str) -> Option<Passo> {
        let mut j = Self {
            inicio: self.posicao(n).clone(),
            passos: Vec::new(),
        };
        j.joga(uci).then(|| j.passos.pop()).flatten()
    }

    /// How the position ends the game, if it does.
    pub fn fim(&self) -> Option<Fim> {
        let b = self.atual();
        let empate = |motivo: &str| {
            Some(Fim {
                motivo: motivo.into(),
                vencedor: None,
            })
        };
        match b.status() {
            GameStatus::Won => {
                return Some(Fim {
                    motivo: "mate".into(),
                    vencedor: Some(1 - b.side_to_move() as usize),
                });
            }
            GameStatus::Drawn if b.halfmove_clock() >= 100 => return empate("cinquenta"),
            GameStatus::Drawn => return empate("afogamento"),
            GameStatus::Ongoing => {}
        }
        if sem_material(b) {
            return empate("material");
        }
        let vezes = std::iter::once(&self.inicio)
            .chain(self.passos.iter().map(|p| &p.depois))
            .filter(|x| x.same_position(b))
            .count();
        (vezes >= 3).then(|| empate("repeticao")).flatten()
    }

    /// What each side took in the first `n` moves, the most valuable first,
    /// and how many points white is ahead.
    pub fn capturas(&self, n: usize) -> ([Vec<Piece>; 2], i32) {
        let mut tomadas = [Vec::new(), Vec::new()];
        for (i, p) in self.passos.iter().take(n).enumerate() {
            if let Some((_, peca)) = p.captura {
                tomadas[i % 2].push(peca);
            }
        }
        for t in &mut tomadas {
            t.sort_by_key(|p| std::cmp::Reverse(valor(*p)));
        }
        let b = self.posicao(n);
        let soma = |cor| {
            Piece::ALL
                .iter()
                .map(|&p| (b.colored_pieces(cor, p).len() as i32) * pontos(p))
                .sum::<i32>()
        };
        (tomadas, soma(Color::White) - soma(Color::Black))
    }
}

/// Where the piece on `de` can go, and whether something is captured there.
/// A castling appears as the king moving two squares.
pub fn destinos(b: &Board, de: Square) -> Vec<(Square, bool)> {
    let mut v = Vec::new();
    b.generate_moves_for(de.bitboard(), |lances| {
        for l in lances {
            let uci = util::display_uci_move(b, l).to_string();
            let Ok(para) = uci[2..4].parse::<Square>() else {
                continue;
            };
            let toma = b.color_on(para).is_some()
                || (b.piece_on(de) == Some(Piece::Pawn) && de.file() != para.file());
            if !v.contains(&(para, toma)) {
                v.push((para, toma));
            }
        }
        false
    });
    v
}

/// What is on each square. A premove leaves positions that no `Board` accepts.
pub type Casas = [Option<(Color, Piece)>; Square::NUM];

pub fn casas(b: &Board) -> Casas {
    std::array::from_fn(|i| {
        let c = Square::index(i);
        b.color_on(c).zip(b.piece_on(c))
    })
}

/// Where the piece on `de` may be sent before the other side plays: any place
/// it could reach, since what is on the way may be gone by then.
pub fn destinos_de_premove(b: &Board, casas: &Casas, de: Square) -> Vec<(Square, bool)> {
    let Some((cor, p)) = casas[de as usize] else {
        return Vec::new();
    };
    let vazio = BitBoard::EMPTY;
    let mut v = match p {
        Piece::Pawn => {
            let frente = |n| de.try_offset(0, if cor == Color::White { n } else { -n });
            let inicial = Rank::Second.relative_to(cor) == de.rank();
            let mut v = cozy_chess::get_pawn_attacks(de, cor);
            for c in frente(1).into_iter().chain(frente(2).filter(|_| inicial)) {
                v |= c.bitboard();
            }
            v
        }
        Piece::Knight => cozy_chess::get_knight_moves(de),
        Piece::Bishop => cozy_chess::get_bishop_moves(de, vazio),
        Piece::Rook => cozy_chess::get_rook_moves(de, vazio),
        Piece::Queen => {
            cozy_chess::get_bishop_moves(de, vazio) | cozy_chess::get_rook_moves(de, vazio)
        }
        Piece::King => cozy_chess::get_king_moves(de),
    };
    if p == Piece::King && b.color_on(de) == Some(cor) && b.piece_on(de) == Some(p) {
        let direitos = b.castle_rights(cor);
        for (tem, file) in [(direitos.short, File::G), (direitos.long, File::C)] {
            if tem.is_some() {
                v |= Square::new(file, de.rank()).bitboard();
            }
        }
    }
    v.into_iter()
        .map(|c| (c, casas[c as usize].is_some()))
        .collect()
}

/// Puts a premove on the squares: a castling brings the rook, a pawn that
/// arrives is a queen.
pub fn faz_premove(casas: &mut Casas, de: Square, para: Square) {
    let Some((cor, mut p)) = casas[de as usize].take() else {
        return;
    };
    if p == Piece::King && (de.file() as i32 - para.file() as i32).abs() == 2 {
        let (torre, fica) = if para.file() == File::G {
            (File::H, File::F)
        } else {
            (File::A, File::D)
        };
        let t = casas[Square::new(torre, de.rank()) as usize].take();
        casas[Square::new(fica, de.rank()) as usize] = t;
    }
    if p == Piece::Pawn && matches!(para.rank(), Rank::First | Rank::Eighth) {
        p = Piece::Queen;
    }
    casas[para as usize] = Some((cor, p));
}

/// Moving from `de` to `para` turns a pawn into something else.
pub fn promove(b: &Board, de: Square, para: Square) -> bool {
    b.piece_on(de) == Some(Piece::Pawn) && matches!(para.rank(), Rank::First | Rank::Eighth)
}

/// The king in check, if any.
pub fn rei_em_xeque(b: &Board) -> Option<Square> {
    (!b.checkers().is_empty()).then(|| b.king(b.side_to_move()))
}

/// The move as people write it, with Portuguese initials.
pub fn nome_do_lance(b: &Board, m: Move) -> String {
    em_portugues(&util::display_san_move(b, m).to_string())
}

fn sem_material(b: &Board) -> bool {
    let fortes = b.pieces(Piece::Pawn) | b.pieces(Piece::Rook) | b.pieces(Piece::Queen);
    if !fortes.is_empty() {
        return false;
    }
    let cavalos = b.pieces(Piece::Knight).len();
    let bispos = b.pieces(Piece::Bishop);
    // One minor piece, or only bishops that never leave the same color.
    cavalos + bispos.len() <= 1
        || (cavalos == 0
            && (bispos.is_subset(BitBoard::DARK_SQUARES)
                || bispos.is_subset(BitBoard::LIGHT_SQUARES)))
}

fn em_portugues(nome: &str) -> String {
    nome.chars()
        .map(|c| match c {
            'K' => 'R',
            'Q' => 'D',
            'R' => 'T',
            'B' => 'B',
            'N' => 'C',
            _ => c,
        })
        .collect()
}

/// The points people count.
fn pontos(p: Piece) -> i32 {
    match p {
        Piece::Pawn => 1,
        Piece::Knight | Piece::Bishop => 3,
        Piece::Rook => 5,
        Piece::Queen => 9,
        Piece::King => 0,
    }
}

// --- The computer -----------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nivel {
    Facil,
    Medio,
    Dificil,
}

impl Nivel {
    pub const TODOS: [Self; 3] = [Self::Facil, Self::Medio, Self::Dificil];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Facil => "Fácil",
            Self::Medio => "Médio",
            Self::Dificil => "Difícil",
        }
    }
}

/// Centipawns.
fn valor(p: Piece) -> i32 {
    match p {
        Piece::Pawn => 100,
        Piece::Knight => 320,
        Piece::Bishop => 330,
        Piece::Rook => 500,
        Piece::Queen => 900,
        Piece::King => 0,
    }
}

const MATE: i32 = 30_000;

/// How good a square is for a piece, seen from its own side.
fn lugar(p: Piece, casa: Square, final_de_jogo: bool) -> i32 {
    let (f, r) = (casa.file() as i32, casa.rank() as i32);
    // 0 in the four central squares, 3 in the edges.
    let longe = |x: i32| if x < 4 { 3 - x } else { x - 4 };
    let (lf, lr) = (longe(f), longe(r));
    match p {
        Piece::Pawn => {
            let centro = if lf == 0 && (3..5).contains(&r) {
                20
            } else {
                0
            };
            let parado = if lf == 0 && r == 1 { -20 } else { 0 };
            [0, 0, 4, 10, 22, 45, 80, 0][r as usize] + centro + parado
        }
        Piece::Knight => 20 - 14 * (lf + lr) / 2 - if r == 0 { 12 } else { 0 },
        Piece::Bishop => 12 - 5 * (lf + lr) / 2 - if r == 0 { 10 } else { 0 },
        Piece::Rook => {
            if r == 6 {
                18
            } else if lf <= 1 {
                5
            } else {
                0
            }
        }
        Piece::Queen => 4 - (lf + lr),
        Piece::King if final_de_jogo => 30 - 10 * (lf + lr),
        Piece::King => {
            let canto = if r == 0 && (f >= 6 || f <= 2) { 30 } else { 0 };
            canto - 18 * r.min(4) - if lf == 0 && r == 0 { 6 } else { 0 }
        }
    }
}

/// Positive is good for who moves.
fn avalia(b: &Board) -> i32 {
    let pesadas = b.pieces(Piece::Queen).len() * 2 + b.pieces(Piece::Rook).len();
    let final_de_jogo = pesadas <= 2;
    let lado = |cor: Color| {
        Piece::ALL
            .iter()
            .map(|&p| {
                b.colored_pieces(cor, p)
                    .iter()
                    .map(|c| valor(p) + lugar(p, c.relative_to(cor), final_de_jogo))
                    .sum::<i32>()
            })
            .sum::<i32>()
    };
    let eu = b.side_to_move();
    lado(eu) - lado(!eu)
}

fn lances(b: &Board, so_capturas: bool) -> Vec<Move> {
    let mut v: Vec<(i32, Move)> = Vec::with_capacity(40);
    let outro = b.colors(!b.side_to_move());
    b.generate_moves(|grupo| {
        let quem = grupo.piece;
        for l in grupo {
            let toma = if outro.has(l.to) {
                b.piece_on(l.to)
            } else {
                None
            };
            let dama = l.promotion == Some(Piece::Queen);
            if so_capturas && toma.is_none() && !dama {
                continue;
            }
            // The most valuable victim first, taken by the least valuable piece.
            let ordem = toma.map_or(0, |t| 10_000 + valor(t) * 10 - valor(quem))
                + if dama { 9_000 } else { 0 };
            v.push((ordem, l));
        }
        false
    });
    v.sort_by_key(|(o, _)| std::cmp::Reverse(*o));
    v.into_iter().map(|(_, l)| l).collect()
}

struct Busca {
    ate: std::time::Instant,
    parou: bool,
    nos: u32,
}

impl Busca {
    /// Only captures, so the evaluation is never taken in the middle of a trade.
    fn calma(&mut self, b: &Board, mut alfa: i32, beta: i32) -> i32 {
        let parada = avalia(b);
        if parada >= beta {
            return parada;
        }
        alfa = alfa.max(parada);
        for l in lances(b, true) {
            let mut d = b.clone();
            d.play_unchecked(l);
            let v = -self.calma(&d, -beta, -alfa);
            if v >= beta {
                return v;
            }
            alfa = alfa.max(v);
        }
        alfa
    }

    fn procura(&mut self, b: &Board, fundo: u32, altura: i32, mut alfa: i32, beta: i32) -> i32 {
        self.nos += 1;
        if self.nos.is_multiple_of(2048) && std::time::Instant::now() >= self.ate {
            self.parou = true;
        }
        if self.parou {
            return 0;
        }
        match b.status() {
            GameStatus::Won => return altura - MATE,
            GameStatus::Drawn => return 0,
            GameStatus::Ongoing => {}
        }
        // A check is never the last thing looked at.
        let fundo = if b.checkers().is_empty() {
            fundo
        } else {
            fundo + 1
        };
        if fundo == 0 || altura > 24 {
            return self.calma(b, alfa, beta);
        }
        for l in lances(b, false) {
            let mut d = b.clone();
            d.play_unchecked(l);
            let v = -self.procura(&d, fundo - 1, altura + 1, -beta, -alfa);
            if v >= beta {
                return v;
            }
            alfa = alfa.max(v);
        }
        alfa
    }
}

/// The computer's move. Blocks for up to about a second: run it off the screen.
pub fn pensa(jogo: &Jogo, nivel: Nivel) -> Option<String> {
    let b = jogo.atual();
    let mut opcoes = lances(b, false);
    // Equal moves come out in a different order every game.
    let mut dado = fastrand::Rng::new();
    let (fundo, erro, tempo) = match nivel {
        Nivel::Facil => (1, 90, 300),
        Nivel::Medio => (3, 25, 900),
        Nivel::Dificil => (12, 4, 1400),
    };
    let mut busca = Busca {
        ate: std::time::Instant::now() + std::time::Duration::from_millis(tempo),
        parou: false,
        nos: 0,
    };
    let vista = |d: &Board| {
        jogo.passos
            .iter()
            .filter(|p| p.depois.same_position(d))
            .count()
    };
    let erros: Vec<(Move, i32)> = opcoes
        .iter()
        .map(|l| (*l, dado.i32(-erro..=erro)))
        .collect();
    let erro_de = |l: Move| erros.iter().find(|(m, _)| *m == l).map_or(0, |(_, e)| *e);
    let mut melhor = *opcoes.first()?;
    for f in 1..=fundo {
        let mut notas = Vec::with_capacity(opcoes.len());
        let mut alfa = -MATE * 2;
        for &l in &opcoes {
            let mut d = b.clone();
            d.play_unchecked(l);
            let mut v = if vista(&d) >= 1 {
                // Going back to a position already seen is halfway to a draw.
                -10
            } else {
                -busca.procura(&d, f - 1, 1, -MATE * 2, -(alfa - 2 * erro))
            };
            if busca.parou {
                break;
            }
            if v.abs() < MATE - 100 {
                v += erro_de(l);
            }
            alfa = alfa.max(v);
            notas.push((v, l));
        }
        if busca.parou {
            break;
        }
        notas.sort_by_key(|(v, _)| std::cmp::Reverse(*v));
        melhor = notas.first()?.1;
        if notas[0].0 > MATE - 100 {
            break;
        }
        opcoes = notas.into_iter().map(|(_, l)| l).collect();
    }
    Some(util::display_uci_move(b, melhor).to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn jogo(lances: &str) -> Jogo {
        let l: Vec<String> = lances.split_whitespace().map(String::from).collect();
        let j = Jogo::de(&l);
        assert_eq!(j.passos.len(), l.len(), "{lances}");
        j
    }

    fn casa(s: &str) -> Square {
        s.parse().unwrap()
    }

    #[test]
    fn a_premove_ignores_what_is_on_the_way() {
        let jogo = Jogo::de(&["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "g8f6"].map(String::from));
        let b = jogo.atual();
        let vai = |c: &Casas, de| {
            let mut v: Vec<_> = destinos_de_premove(b, c, de)
                .into_iter()
                .map(|d| d.0)
                .collect();
            v.sort();
            v
        };
        let mut c = casas(b);
        assert!(vai(&c, Square::A1).contains(&Square::A8));
        assert_eq!(
            vai(&c, Square::D2),
            [Square::C3, Square::D3, Square::E3, Square::D4]
        );
        assert!(vai(&c, Square::E1).contains(&Square::G1));
        // Castling and what comes after it, from the new squares.
        faz_premove(&mut c, Square::E1, Square::G1);
        assert_eq!(c[Square::F1 as usize], Some((Color::White, Piece::Rook)));
        assert_eq!(c[Square::H1 as usize], None);
        assert!(!vai(&c, Square::G1).contains(&Square::C1));
        // A pawn arrives as a queen.
        faz_premove(&mut c, Square::A2, Square::A8);
        assert_eq!(c[Square::A8 as usize], Some((Color::White, Piece::Queen)));
    }

    #[test]
    fn castling_is_the_king_moving_two_squares() {
        let mut j = jogo("e2e4 e7e5 g1f3 b8c6 f1c4 g8f6");
        assert!(destinos(j.atual(), casa("e1")).contains(&(casa("g1"), false)));
        assert!(!destinos(j.atual(), casa("e1")).contains(&(casa("h1"), false)));
        assert!(j.joga("e1g1"));
        let p = j.passos.last().unwrap();
        assert_eq!((p.de, p.para), (casa("e1"), casa("g1")));
        assert_eq!(p.torre, Some((casa("h1"), casa("f1"))));
        assert_eq!(p.captura, None);
        assert_eq!((p.nome.as_str(), p.uci.as_str()), ("O-O", "e1g1"));
    }

    #[test]
    fn en_passant_takes_the_pawn_beside() {
        let mut j = jogo("e2e4 a7a6 e4e5 d7d5");
        assert!(destinos(j.atual(), casa("e5")).contains(&(casa("d6"), true)));
        assert!(j.joga("e5d6"));
        assert_eq!(
            j.passos.last().unwrap().captura,
            Some((casa("d5"), Piece::Pawn))
        );
        assert_eq!(j.capturas(5), ([vec![Piece::Pawn], vec![]], 1));
    }

    #[test]
    fn promotion_needs_the_piece_and_illegal_moves_are_refused() {
        let mut j = jogo("a2a4 b7b5 a4b5 a7a6 b5a6 c8b7 a6b7 g8f6");
        assert!(promove(j.atual(), casa("b7"), casa("a8")));
        assert!(!j.joga("b7a8"));
        assert!(!j.joga("b7b6"));
        assert!(j.joga("b7a8q"));
        assert_eq!(j.passos.last().unwrap().nome, "bxa8=D");
    }

    #[test]
    fn the_ways_a_game_ends() {
        let mate = jogo("f2f3 e7e5 g2g4 d8h4");
        let fim = mate.fim().unwrap();
        assert_eq!((fim.motivo.as_str(), fim.vencedor), ("mate", Some(1)));
        assert_eq!(mate.passos[3].nome, "Dh4#");
        assert!(mate.passos[3].xeque());
        let volta = "g1f3 g8f6 f3g1 f6g8 ";
        assert!(jogo(volta).fim().is_none());
        assert_eq!(jogo(&volta.repeat(2)).fim().unwrap().motivo, "repeticao");
        let so = |fen: &str| sem_material(&fen.parse::<Board>().unwrap());
        assert!(so("8/8/4k3/8/8/3NK3/8/8 w - - 0 1"));
        assert!(!so("8/8/4k3/8/8/3RK3/8/8 w - - 0 1"));
        assert!(!so("8/8/2b1k3/8/8/3NK3/8/8 w - - 0 1"));
    }

    #[test]
    fn the_computer_finds_a_mate_in_one_and_never_hangs() {
        // Scholar's mate is there for white.
        let j = jogo("e2e4 e7e5 f1c4 b8c6 d1h5 g8f6");
        for n in Nivel::TODOS {
            assert_eq!(pensa(&j, n).as_deref(), Some("h5f7"), "{n:?}");
        }
        // And it does not play in a game that is over.
        assert_eq!(pensa(&jogo("f2f3 e7e5 g2g4 d8h4"), Nivel::Facil), None);
    }

    #[test]
    fn a_harder_level_beats_an_easier_one() {
        // The levels play with some luck, so two games out of three.
        let ganha = || {
            let mut j = Jogo::default();
            while j.fim().is_none() && j.passos.len() < 160 {
                let nivel = if j.passos.len().is_multiple_of(2) {
                    Nivel::Medio
                } else {
                    Nivel::Facil
                };
                let l = pensa(&j, nivel).expect("há lance");
                assert!(j.joga(&l), "lance inválido do computador: {l}");
            }
            let (_, vantagem) = j.capturas(j.passos.len());
            j.fim().is_some_and(|f| f.vencedor == Some(0)) || vantagem > 3
        };
        assert!((0..3).filter(|_| ganha()).count() >= 2);
    }
}
