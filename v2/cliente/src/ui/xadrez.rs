//! Chess in a conversation. The server owns the game (moves, clocks, how it
//! ends) and tells everybody through the notices channel; here are the board,
//! the card in the chat, the window that starts a game and the games against
//! the computer, which never leave this app.

mod analise;
mod estilo;
mod motor;
mod praca;
mod regras;
mod revisao;
mod tabuleiro;
mod telas;

pub use praca::{Contexto, Lugar, Praca, janela_ajustes, tela as tela_da_praca};
pub use telas::{cartao_da_coluna, mensagem_app, tela_jogo};

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};

use cozy_chess::{Color as Lado, Piece, Square};
use iced::widget::{Column, container, mouse_area, responsive, row, space, stack, text};
use iced::{Alignment, Background, Color, Element, Length, Padding, Task};

use super::efeitos::ico;
use super::fluido::button;
use super::wordle::ModoWordle as Modo;
use crate::avisos::Membro;
use crate::sala::Mensagem;
use crate::som::Retorno;
use crate::tarefas::em_segundo_plano;
use crate::{Msg, SalaAberta, anim, api, icones, negrito, tema};
use regras::{Jogo, Nivel};
use tabuleiro::Tabuleiro;

const FUNDO: Color = tema::rgb(0x161719);
const PAINEL: Color = tema::rgb(0x202124);
const PAINEL_FORTE: Color = tema::rgb(0x2b2d31);
const APAGADO: Color = tema::rgb(0xa7a9ad);
const VERDE: Color = tema::rgb(0x81b64c);

const BARRA: f32 = 48.0;
const LATERAL: f32 = 300.0;
const DESLIZE: Duration = Duration::from_millis(190);
const FESTA: &str = "xadrez-festa";
const LISTA: &str = "xadrez-lances";

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Jogador {
    pub uid: String,
    pub nome: String,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Fim {
    pub motivo: String,
    /// 0 for white, 1 for black; nobody in a draw.
    pub vencedor: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Partida {
    pub id: String,
    pub conversa: String,
    /// When it was created, in milliseconds.
    #[serde(default)]
    pub ts: f64,
    pub minutos: u32,
    pub incremento: u32,
    pub brancas: Option<Jogador>,
    pub pretas: Option<Jogador>,
    #[serde(default)]
    pub lances: Vec<String>,
    /// Milliseconds each side has left; nothing without a clock.
    #[serde(default)]
    pub tempo: Option<[f64; 2]>,
    /// The clock of whose turn it is is running.
    #[serde(default)]
    pub corre: bool,
    /// Who offered a draw.
    #[serde(default)]
    pub empate: Option<String>,
    #[serde(default)]
    pub revanche: Option<String>,
    /// The rematch, once both wanted it.
    #[serde(default)]
    pub proxima: Option<String>,
    #[serde(default)]
    pub fim: Option<Fim>,
    #[serde(default)]
    pub placar: [f32; 2],
}

impl Partida {
    fn jogador(&self, lado: usize) -> Option<&Jogador> {
        if lado == 0 {
            self.brancas.as_ref()
        } else {
            self.pretas.as_ref()
        }
    }

    fn nome(&self, lado: usize) -> &str {
        self.jogador(lado).map_or("Alguém", |j| &j.nome)
    }

    /// 0 if I have the white pieces, 1 the black ones.
    pub fn lado_de(&self, uid: Option<&str>) -> Option<usize> {
        let uid = uid?;
        (0..2).find(|l| self.jogador(*l).is_some_and(|j| j.uid == uid))
    }

    fn vez(&self) -> usize {
        self.lances.len() % 2
    }

    fn jogando(&self) -> bool {
        self.fim.is_none() && self.brancas.is_some() && self.pretas.is_some()
    }

    fn cancelada(&self) -> bool {
        self.fim.as_ref().is_some_and(|f| f.motivo == "cancelada")
    }

    fn ritmo(&self) -> String {
        ritmo(self.minutos, self.incremento)
    }
}

fn ritmo(minutos: u32, incremento: u32) -> String {
    match (minutos, incremento) {
        (0, _) => "Sem relógio".into(),
        (m, 0) => format!("{m} min"),
        (m, i) => format!("{m} min + {i} s"),
    }
}

// --- Every game this app has heard of ----------------------------------------

struct Guardada {
    partida: Partida,
    recebida: Instant,
    /// For the small board of the chat, so it is not replayed on every drawing.
    fim_do_jogo: Tabuleiro,
}

static PARTIDAS: LazyLock<RwLock<HashMap<String, Guardada>>> = LazyLock::new(Default::default);

/// Keeps what the server sent. The history of the chat and the notices come by
/// different paths: an older picture of the game never replaces a newer one.
/// Says whether the game went forward (accepted, moved, ended).
pub fn guarda(partida: Partida) -> bool {
    let Ok(mut t) = PARTIDAS.write() else {
        return false;
    };
    let passo = |p: &Partida| {
        (
            p.fim.is_some(),
            p.pretas.is_some() && p.brancas.is_some(),
            p.lances.len(),
        )
    };
    let tinha = t.get(&partida.id).map(|g| passo(&g.partida));
    let agora = passo(&partida);
    if tinha > Some(agora) {
        return false;
    }
    let mut fim_do_jogo = match t.remove(&partida.id) {
        Some(g) if g.partida.lances == partida.lances => g.fim_do_jogo,
        _ => {
            let jogo = Jogo::de(&partida.lances);
            Tabuleiro::parado(
                jogo.atual(),
                false,
                jogo.passos.last().map(|p| (p.de, p.para)),
            )
        }
    };
    fim_do_jogo.virado = false;
    t.insert(
        partida.id.clone(),
        Guardada {
            partida,
            recebida: Instant::now(),
            fim_do_jogo,
        },
    );
    tinha != Some(agora)
}

pub fn busca(id: &str) -> Option<Partida> {
    let t = PARTIDAS.read().ok()?;
    let g = t.get(id)?;
    let mut p = g.partida.clone();
    // The clock kept running since the news arrived.
    if p.corre
        && p.fim.is_none()
        && let Some(tempo) = &mut p.tempo
    {
        let vez = p.lances.len() % 2;
        tempo[vez] = (tempo[vez] - g.recebida.elapsed().as_millis() as f64).max(0.0);
    }
    Some(p)
}

/// Some clock of this conversation is running: the screen has to follow it.
pub fn relogio_anda(conversa: &str) -> bool {
    PARTIDAS.read().is_ok_and(|t| {
        t.values()
            .any(|g| g.partida.corre && g.partida.fim.is_none() && g.partida.conversa == conversa)
    })
}

/// The games of a conversation: the open ones first, then the newest.
fn da_conversa(conversa: &str) -> Vec<Partida> {
    let ids: Vec<String> = PARTIDAS.read().map_or_else(
        |_| Vec::new(),
        |t| {
            t.values()
                .filter(|g| g.partida.conversa == conversa && !g.partida.cancelada())
                .map(|g| g.partida.id.clone())
                .collect()
        },
    );
    let mut v: Vec<Partida> = ids.iter().filter_map(|id| busca(id)).collect();
    v.sort_by(|a, b| {
        (a.fim.is_some(), b.ts)
            .partial_cmp(&(b.fim.is_some(), a.ts))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    v
}

/// Every game gets a name of its own, the same for everybody.
fn nome_da_partida(id: &str) -> String {
    const O_QUE: [&str; 12] = [
        "O gambito",
        "A defesa",
        "O ataque",
        "A armadilha",
        "O roque",
        "O sacrifício",
        "A fuga",
        "O duelo",
        "O mistério",
        "A virada",
        "O cochilo",
        "A aposta",
    ];
    const DE_QUEM: [&str; 16] = [
        "das pombas",
        "do café frio",
        "do banco da praça",
        "da capivara",
        "do sorveteiro",
        "do pipoqueiro",
        "do vizinho",
        "da dama perdida",
        "do peão teimoso",
        "do cavalo tonto",
        "da chuva de verão",
        "do bispo distraído",
        "da torre torta",
        "do domingo",
        "do coreto",
        "do gato preto",
    ];
    let h = id
        .bytes()
        .fold(5381_usize, |h, b| h.wrapping_mul(33) ^ usize::from(b));
    format!("{} {}", O_QUE[h % 12], DE_QUEM[h / 12 % 16])
}

// --- State ---------------------------------------------------------------------

/// A game against the computer.
#[derive(Debug, Clone)]
struct Local {
    partida: Partida,
    nivel: Nivel,
    meu: usize,
}

#[derive(Debug, Clone)]
pub struct EstadoXadrez {
    /// The game on the server; empty against the computer.
    pub id: String,
    local: Option<Local>,
    pub modo: Modo,
    jogo: Jogo,
    /// Looking at the board after this many moves, instead of the live one.
    olhando: Option<usize>,
    escolhida: Option<Square>,
    promove: Option<(Square, Square)>,
    /// Moves to play as soon as the other side answers, in order.
    premoves: Vec<(Square, Square)>,
    virado: bool,
    /// My move left and the server did not answer yet.
    enviando: bool,
    desliza: Vec<(Square, Square)>,
    some: Option<(Square, Lado, Piece)>,
    desistindo: bool,
    /// The end card was closed to look at the board.
    viu_fim: bool,
    erro: Option<String>,
    revisao: Option<Revisando>,
}

/// The review of the game that is open.
#[derive(Debug, Clone)]
enum Revisando {
    Andando {
        _trabalho: motor::Trabalho,
        baixando: bool,
        p: f32,
    },
    Falhou(String),
    Pronta {
        r: std::sync::Arc<revisao::Revisao>,
        /// The table with everything, before walking through the moves.
        resumo: bool,
        /// On the board is what the engine would have played.
        melhor: bool,
        /// Where the evaluation bar was before the last step.
        barra: f32,
    },
}

impl EstadoXadrez {
    fn novo(id: String) -> Self {
        Self {
            id,
            local: None,
            modo: Modo::Normal,
            jogo: Jogo::default(),
            olhando: None,
            escolhida: None,
            promove: None,
            premoves: Vec::new(),
            virado: false,
            enviando: false,
            desliza: Vec::new(),
            some: None,
            desistindo: false,
            viu_fim: false,
            erro: None,
            revisao: None,
        }
    }

    pub(crate) fn revisando(&self) -> bool {
        self.revisao.is_some() && self.modo != Modo::Minimizado
    }

    fn partida(&self) -> Option<Partida> {
        match &self.local {
            Some(l) => Some(l.partida.clone()),
            None => busca(&self.id),
        }
    }

    fn meu_lado(&self, p: &Partida, uid: Option<&str>) -> Option<usize> {
        match &self.local {
            Some(l) => Some(l.meu),
            None => p.lado_de(uid),
        }
    }

    fn no_fim(&self) -> usize {
        self.jogo.passos.len()
    }

    fn vendo(&self) -> usize {
        self.olhando.unwrap_or(self.no_fim()).min(self.no_fim())
    }

    fn solta(&mut self) {
        self.escolhida = None;
        self.promove = None;
    }

    fn pode_premover(&self, p: &Partida, eu: Option<usize>) -> bool {
        p.jogando() && self.olhando.is_none() && eu == Some(1 - self.no_fim() % 2)
    }

    /// The board with every premove already on it.
    fn casas_do_premove(&self) -> regras::Casas {
        let mut c = regras::casas(self.jogo.atual());
        for (de, para) in &self.premoves {
            regras::faz_premove(&mut c, *de, *para);
        }
        c
    }

    /// Slides the pieces of the last move (or of undoing it).
    fn anima(&mut self, n: usize, para_tras: bool, arrastou: bool) {
        self.desliza.clear();
        self.some = None;
        let Some(p) = n.checked_sub(1).and_then(|i| self.jogo.passos.get(i)) else {
            return;
        };
        if !arrastou {
            self.desliza.push((p.de, p.para));
        }
        self.desliza.extend(p.torre);
        if para_tras {
            for d in &mut self.desliza {
                *d = (d.1, d.0);
            }
        } else if let Some((c, peca)) = p.captura {
            // Whoever is to move now lost the piece.
            self.some = Some((c, p.depois.side_to_move(), peca));
        }
        anim::dispara("xadrez-lance", DESLIZE);
    }

    /// The review follows the board; says if a brilliant move was just played.
    fn anda_na_revisao(&mut self, n: usize) -> bool {
        let antes = self.vendo();
        let Some(Revisando::Pronta {
            r,
            resumo,
            melhor,
            barra,
        }) = &mut self.revisao
        else {
            return false;
        };
        *barra = revisao::chance(r.avaliacao(antes).0);
        *melhor = false;
        if *resumo {
            *resumo = false;
            super::efeitos::trocou("xadrez-revisao");
        }
        anim::dispara(analise::BARRA, Duration::from_millis(420));
        if n != antes {
            anim::dispara(analise::SELO, analise::SELO_DURA);
        }
        n == antes + 1
            && r.notas
                .get(antes)
                .is_some_and(|n| n.rotulo == revisao::Rotulo::Brilhante)
    }

    /// Brings the board to the moves of the server; says if one move was added.
    fn sincroniza(&mut self, lances: &[String]) -> bool {
        let iguais = self
            .jogo
            .passos
            .iter()
            .zip(lances)
            .take_while(|(a, b)| a.uci == **b)
            .count();
        let (tenho, ha) = (self.no_fim(), lances.len());
        if iguais == tenho && ha == tenho {
            return false;
        }
        // The notice left before my move got there.
        if self.enviando && iguais == ha && tenho == ha + 1 {
            return false;
        }
        self.olhando = None;
        if iguais == tenho && ha == tenho + 1 && self.jogo.joga(&lances[tenho]) {
            // An answer from the other side: my move did get there, and the
            // piece in my hand stays there.
            self.enviando = false;
            self.promove = None;
            self.anima(ha, false, false);
            return true;
        }
        self.solta();
        self.premoves.clear();
        self.jogo = Jogo::de(lances);
        self.desliza.clear();
        self.some = None;
        false
    }

    fn som_do_ultimo(&self, acabou: bool) -> Option<Retorno> {
        let p = self.jogo.passos.last()?;
        Some(if acabou {
            Retorno::XadrezFim
        } else if p.xeque() {
            Retorno::XadrezXeque
        } else if p.captura.is_some() {
            Retorno::XadrezCaptura
        } else {
            Retorno::XadrezLance
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cor {
    Brancas,
    Sorteio,
    Pretas,
}

/// What is chosen in the "New game" window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NovaPartida {
    computador: bool,
    nivel: Nivel,
    cor: Cor,
    ritmo: (u32, u32),
    enviando: bool,
}

impl Default for NovaPartida {
    fn default() -> Self {
        Self {
            computador: false,
            nivel: Nivel::Medio,
            cor: Cor::Sorteio,
            ritmo: (10, 0),
            enviando: false,
        }
    }
}

const RITMOS: [(u32, u32); 8] = [
    (1, 0),
    (3, 2),
    (5, 0),
    (10, 0),
    (10, 5),
    (15, 10),
    (30, 0),
    (0, 0),
];

/// The game after a request; a refusal says why and how the game really is.
pub type Resposta = Result<Box<Partida>, (String, Option<Box<Partida>>)>;

#[derive(Debug, Clone)]
pub enum XadrezMsg {
    /// `/xadrez` or the activities menu: the first screen.
    Nova,
    Vai(Lugar),
    Cria {
        computador: bool,
    },
    FechaPraca,
    ModoDaPraca(Modo),
    Filtra(praca::Filtro),
    Procura(String),
    Lista(Vec<Partida>),
    /// The window with the board and the pieces.
    Ajustes(bool),
    Estilo(estilo::Estilo),
    Muda(NovaPartida),
    Comeca,
    Criada(Resposta),
    /// From the card in the chat: play, watch or review.
    Abre(String),
    Age(String, &'static str),
    Respondeu(Resposta),
    Escolhe(Option<Square>),
    Joga {
        de: Square,
        para: Square,
        arrastou: bool,
    },
    Promove(Option<Piece>),
    EsquecePremoves,
    /// The computer moved, in the game `id`, after `n` moves.
    Computador {
        id: String,
        n: usize,
        lance: Option<String>,
    },
    Olha(usize),
    /// The same, bringing the list of moves along.
    VaiAo(usize),
    Revisa,
    Andou(String, motor::Andamento),
    /// The table of the review.
    Resumo,
    /// What the engine would have played, or back to the game.
    Melhor(bool),
    SaiDaRevisao,
    Vira,
    Modo(Modo),
    PedeDesistir(bool),
    /// Another game against the computer, with the other color.
    DeNovo,
    Desiste,
    FechaFim,
    MostraFim,
    Festeja,
    Fecha,
    /// The clock is running: only redraws.
    Tique,
}

fn manda(m: XadrezMsg) -> Msg {
    Msg::Xadrez(m)
}

impl SalaAberta {
    /// The activity that has the stage now, and how.
    pub(crate) fn jogo_no_palco(&self) -> Option<Modo> {
        let abertos = [
            self.praca.as_ref().map(|p| p.modo),
            self.wordle.as_ref().map(|w| w.modo),
            self.xadrez.as_ref().map(|x| x.modo),
        ];
        abertos
            .into_iter()
            .flatten()
            .find(|m| *m != Modo::Minimizado)
    }

    /// The arrows walk through the moves while nothing is being written.
    pub(crate) fn tecla_do_xadrez(&self, k: &iced::keyboard::Key) -> Option<XadrezMsg> {
        use iced::keyboard::{Key, key::Named};
        let x = self
            .xadrez
            .as_ref()
            .filter(|x| x.modo != Modo::Minimizado && self.praca.is_none())
            .filter(|_| self.rascunho.is_empty())?;
        match k {
            Key::Named(Named::ArrowLeft) => x.vendo().checked_sub(1).map(XadrezMsg::VaiAo),
            Key::Named(Named::ArrowRight) => {
                (x.vendo() < x.no_fim()).then(|| XadrezMsg::VaiAo(x.vendo() + 1))
            }
            _ => None,
        }
    }

    fn abre_xadrez(&mut self, mut novo: EstadoXadrez) {
        if self.jogo_no_palco() == Some(Modo::Expandido) {
            novo.modo = Modo::Expandido;
        }
        self.praca = None;
        if let Some(w) = &mut self.wordle {
            w.modo = Modo::Minimizado;
        }
        self.xadrez = Some(novo);
        anim::dispara("xadrez-abre", Duration::from_millis(240));
    }

    /// Before a game: first screen, games or the choices of a new one.
    fn vai_para(&mut self, lugar: Lugar) -> &mut Praca {
        let modo = self.jogo_no_palco().unwrap_or(Modo::Normal);
        if self.praca.is_none() {
            anim::dispara("xadrez-abre", Duration::from_millis(420));
        } else {
            super::efeitos::trocou("xadrez");
        }
        for m in [
            self.wordle.as_mut().map(|w| &mut w.modo),
            self.xadrez.as_mut().map(|x| &mut x.modo),
        ]
        .into_iter()
        .flatten()
        {
            *m = Modo::Minimizado;
        }
        let p = self.praca.get_or_insert_with(|| Praca::em(lugar, modo));
        p.lugar = lugar;
        p
    }

    /// Esc: one step back.
    pub(crate) fn volta_na_praca(&mut self) -> Option<XadrezMsg> {
        Some(match self.praca.as_ref()?.lugar {
            Lugar::Inicio => XadrezMsg::FechaPraca,
            _ => XadrezMsg::Vai(Lugar::Inicio),
        })
    }

    /// Tells the others when I open or leave the chess.
    pub(crate) fn conta_do_xadrez(&mut self) {
        let agora = self.praca.is_some()
            || self
                .xadrez
                .as_ref()
                .is_some_and(|x| x.modo != Modo::Minimizado);
        if agora != self.no_xadrez {
            self.no_xadrez = agora;
            self.manda(crate::sala::Comando::NoXadrez(agora));
        }
    }

    fn age_no_xadrez(&self, id: String, corpo: serde_json::Value) -> Task<Msg> {
        let (srv, token) = (self.entrada.servidor.clone(), self.entrada.token.clone());
        em_segundo_plano(
            move || api::xadrez_age(&srv, &token, &id, corpo),
            |r| manda(XadrezMsg::Respondeu(r)),
        )
    }

    /// News of a game (already kept): the open board follows it.
    pub(crate) fn xadrez_chegou(&mut self, p: &Partida) -> Task<Msg> {
        let uid = self.meu_uid.clone();
        // Somebody accepted my invitation: straight to the board.
        let ocupado = self
            .xadrez
            .as_ref()
            .is_some_and(|x| x.partida().is_some_and(|q| q.jogando()) || x.id == p.id);
        if !ocupado
            && p.conversa == self.entrada.sala
            && p.jogando()
            && p.lances.is_empty()
            && p.lado_de(uid.as_deref()).is_some()
        {
            return self.aplica_xadrez(XadrezMsg::Abre(p.id.clone()));
        }
        let Some(x) = self.xadrez.as_mut().filter(|x| x.id == p.id) else {
            return Task::none();
        };
        let Some(p) = busca(&p.id) else {
            return Task::none();
        };
        let eu = p.lado_de(uid.as_deref());
        if let Some(proxima) = p.proxima.clone()
            && eu.is_some()
        {
            let modo = x.modo;
            let t = self.aplica_xadrez(XadrezMsg::Abre(proxima));
            if let Some(x) = &mut self.xadrez {
                x.modo = modo;
            }
            return t;
        }
        let andou = x.sincroniza(&p.lances);
        let mut tarefas = Vec::new();
        if andou && let Some(s) = x.som_do_ultimo(p.fim.is_some()) {
            tarefas.push(Task::done(Msg::TocaRetorno(s)));
        }
        if p.fim.is_some() && !x.viu_fim && !anim_do_fim_marcada(&p.id) {
            x.desistindo = false;
            tarefas.push(self.acabou_o_xadrez(&p, eu));
        }
        tarefas.push(rola_lances());
        if andou {
            tarefas.push(self.joga_premove());
        }
        Task::batch(tarefas)
    }

    /// The other side played: the first premove goes, if it is still legal;
    /// if not, none of them makes sense anymore.
    fn joga_premove(&mut self) -> Task<Msg> {
        let Some(x) = self.xadrez.as_mut().filter(|x| !x.premoves.is_empty()) else {
            return Task::none();
        };
        let (n, na_mao) = (x.no_fim(), x.escolhida);
        let (de, para) = x.premoves.remove(0);
        let dama = if regras::promove(x.jogo.atual(), de, para) {
            "q"
        } else {
            ""
        };
        let t = self.faz_lance(format!("{de}{para}{dama}"), false);
        if let Some(x) = &mut self.xadrez {
            if x.no_fim() == n {
                x.premoves.clear();
            }
            x.escolhida = na_mao;
        }
        t
    }

    /// The end card comes a moment after the last move.
    fn acabou_o_xadrez(&self, p: &Partida, eu: Option<usize>) -> Task<Msg> {
        anim::dispara("xadrez-espera-fim", Duration::from_millis(650));
        let ganhei = eu.is_some() && p.fim.as_ref().and_then(|f| f.vencedor) == eu;
        let mut t = vec![Task::perform(
            tokio::time::sleep(Duration::from_millis(650)),
            |()| manda(XadrezMsg::MostraFim),
        )];
        if ganhei {
            t.push(Task::perform(
                tokio::time::sleep(Duration::from_millis(700)),
                |()| manda(XadrezMsg::Festeja),
            ));
        }
        Task::batch(t)
    }

    pub(crate) fn xadrez_update(&mut self, m: XadrezMsg) -> Task<Msg> {
        let t = self.aplica_xadrez(m);
        self.conta_do_xadrez();
        t
    }

    fn aplica_xadrez(&mut self, m: XadrezMsg) -> Task<Msg> {
        let (srv, token) = (self.entrada.servidor.clone(), self.entrada.token.clone());
        match m {
            XadrezMsg::Nova => return self.aplica_xadrez(XadrezMsg::Vai(Lugar::Inicio)),
            XadrezMsg::Vai(lugar) => {
                self.vai_para(lugar).carregando = true;
                let conversa = self.entrada.sala.clone();
                return em_segundo_plano(
                    move || api::xadrez_lista(&srv, &token, &conversa),
                    |l| manda(XadrezMsg::Lista(l)),
                );
            }
            XadrezMsg::Cria { computador } => {
                self.vai_para(Lugar::Criar).nova.computador = computador;
            }
            XadrezMsg::FechaPraca => self.praca = None,
            XadrezMsg::ModoDaPraca(m) => {
                if let Some(p) = &mut self.praca {
                    p.modo = m;
                }
            }
            XadrezMsg::Filtra(f) => {
                if let Some(p) = &mut self.praca {
                    p.filtro = f;
                }
            }
            XadrezMsg::Procura(t) => {
                if let Some(p) = &mut self.praca {
                    p.busca = t;
                }
            }
            XadrezMsg::Lista(l) => {
                if let Some(p) = &mut self.praca {
                    p.carregando = false;
                }
                for p in l {
                    guarda(p);
                }
            }
            XadrezMsg::Ajustes(aberto) => self.xadrez_ajustes = aberto,
            XadrezMsg::Estilo(e) => estilo::salva(e),
            XadrezMsg::Muda(n) => {
                if let Some(p) = &mut self.praca {
                    p.nova = n;
                }
            }
            XadrezMsg::DeNovo => {
                let Some(l) = self.xadrez.as_ref().and_then(|x| x.local.as_ref()) else {
                    return Task::none();
                };
                let cor = if l.meu == 0 {
                    Cor::Pretas
                } else {
                    Cor::Brancas
                };
                let nivel = l.nivel;
                return self.comeca_contra_computador(nivel, cor);
            }
            XadrezMsg::Comeca => {
                let Some(n) = self
                    .praca
                    .as_mut()
                    .map(|p| &mut p.nova)
                    .filter(|n| !n.enviando)
                else {
                    return Task::none();
                };
                if n.computador {
                    let (nivel, cor) = (n.nivel, n.cor);
                    return self.comeca_contra_computador(nivel, cor);
                }
                n.enviando = true;
                let conversa = self.entrada.sala.clone();
                let (cor, (minutos, incremento)) = (n.cor, n.ritmo);
                let corpo = serde_json::json!({
                    "cor": match cor {
                        Cor::Brancas => "brancas",
                        Cor::Pretas => "pretas",
                        Cor::Sorteio => "sorteio",
                    },
                    "minutos": minutos,
                    "incremento": incremento,
                });
                return em_segundo_plano(
                    move || api::xadrez_cria(&srv, &token, &conversa, corpo),
                    |r| manda(XadrezMsg::Criada(r)),
                );
            }
            XadrezMsg::Criada(Ok(p)) => {
                let id = p.id.clone();
                guarda(*p);
                return self.aplica_xadrez(XadrezMsg::Abre(id));
            }
            XadrezMsg::Criada(Err((e, _))) => {
                if let Some(p) = &mut self.praca {
                    p.nova.enviando = false;
                }
                self.aviso = Some(e);
            }
            XadrezMsg::Abre(id) => {
                let aberta = self.xadrez.as_ref().is_some_and(|x| x.id == id);
                if aberta {
                    let modo = self.jogo_no_palco().unwrap_or(Modo::Normal);
                    return self.aplica_xadrez(XadrezMsg::Modo(modo));
                }
                let mut x = EstadoXadrez::novo(id.clone());
                if let Some(p) = busca(&id) {
                    x.jogo = Jogo::de(&p.lances);
                    x.virado = p.lado_de(self.meu_uid.as_deref()) == Some(1);
                    // An old game opens on the board, not on its result.
                    x.viu_fim = p.fim.is_some();
                }
                self.abre_xadrez(x);
                return Task::batch([
                    rola_lances(),
                    em_segundo_plano(
                        move || api::xadrez_busca(&srv, &token, &id),
                        |r| manda(XadrezMsg::Respondeu(r)),
                    ),
                ]);
            }
            XadrezMsg::Age(id, acao) => {
                if acao == "entrar" {
                    self.abre_xadrez(EstadoXadrez::novo(id.clone()));
                }
                return self.age_no_xadrez(id, serde_json::json!({ "acao": acao }));
            }
            XadrezMsg::Respondeu(r) => {
                let (erro, p) = match r {
                    Ok(p) => (None, Some(p)),
                    Err((e, p)) => (Some(e), p),
                };
                let uid = self.meu_uid.clone();
                if let Some(x) = &mut self.xadrez {
                    // A premove may have left before this answer came.
                    x.enviando &= erro.is_none()
                        && p.as_ref()
                            .is_some_and(|p| p.id == x.id && p.lances.len() < x.no_fim());
                    if let Some(e) = &erro {
                        x.erro = Some(e.clone());
                        anim::dispara("xadrez-treme", Duration::from_millis(450));
                    }
                } else if let Some(e) = erro.clone() {
                    self.aviso = Some(e);
                }
                if let Some(p) = p {
                    guarda((*p).clone());
                    if let Some(x) = self.xadrez.as_mut().filter(|x| x.id == p.id)
                        && x.jogo.passos.is_empty()
                    {
                        x.virado = p.lado_de(uid.as_deref()) == Some(1);
                    }
                    // Refused: what is on the board goes back.
                    if erro.is_some()
                        && let Some(x) = self.xadrez.as_mut().filter(|x| x.id == p.id)
                    {
                        x.sincroniza(&p.lances);
                    }
                    return self.xadrez_chegou(&p);
                } else if let Some(x) = self.xadrez.as_mut().filter(|x| x.local.is_none()) {
                    // No answer at all: the move did not count.
                    let certa = busca(&x.id).map(|p| p.lances);
                    if let Some(l) = certa {
                        x.sincroniza(&l);
                    }
                }
            }
            XadrezMsg::Escolhe(c) => {
                if let Some(x) = &mut self.xadrez {
                    if c.is_none() && x.escolhida.is_none() {
                        x.premoves.clear();
                    }
                    x.solta();
                    x.escolhida = c;
                    x.erro = None;
                }
            }
            XadrezMsg::Joga { de, para, arrastou } => {
                let uid = self.meu_uid.clone();
                let Some(x) = &mut self.xadrez else {
                    return Task::none();
                };
                if x.partida()
                    .is_some_and(|p| x.pode_premover(&p, x.meu_lado(&p, uid.as_deref())))
                {
                    x.solta();
                    x.premoves.push((de, para));
                    if !arrastou {
                        (x.desliza, x.some) = (vec![(de, para)], None);
                        anim::dispara("xadrez-lance", DESLIZE);
                    }
                    return Task::none();
                }
                if regras::promove(x.jogo.atual(), de, para) {
                    x.escolhida = Some(de);
                    x.promove = Some((de, para));
                    anim::dispara("xadrez-promove", Duration::from_millis(160));
                    return Task::none();
                }
                return self.faz_lance(format!("{de}{para}"), arrastou);
            }
            XadrezMsg::Promove(peca) => {
                let Some(x) = &mut self.xadrez else {
                    return Task::none();
                };
                let Some((de, para)) = x.promove.take() else {
                    return Task::none();
                };
                x.escolhida = None;
                let letra = match peca {
                    Some(Piece::Queen) => 'q',
                    Some(Piece::Rook) => 'r',
                    Some(Piece::Bishop) => 'b',
                    Some(Piece::Knight) => 'n',
                    _ => return Task::none(),
                };
                return self.faz_lance(format!("{de}{para}{letra}"), true);
            }
            XadrezMsg::EsquecePremoves => {
                if let Some(x) = &mut self.xadrez {
                    x.solta();
                    x.premoves.clear();
                }
            }
            XadrezMsg::Computador { id, n, lance } => {
                let Some(x) = &mut self.xadrez else {
                    return Task::none();
                };
                if x.id != id || x.no_fim() != n || x.local.is_none() {
                    return Task::none();
                }
                let Some(l) = lance.filter(|l| x.jogo.joga(l)) else {
                    return Task::none();
                };
                x.olhando = None;
                x.anima(n + 1, false, false);
                return Task::batch([self.depois_do_lance_local(l), self.joga_premove()]);
            }
            XadrezMsg::Olha(n) => {
                let Some(x) = &mut self.xadrez else {
                    return Task::none();
                };
                let antes = x.vendo();
                let n = n.min(x.no_fim());
                let brilhante = x.anda_na_revisao(n);
                x.solta();
                x.olhando = (n != x.no_fim()).then_some(n);
                if n == antes + 1 {
                    x.anima(n, false, false);
                } else if n + 1 == antes {
                    x.anima(antes, true, false);
                } else {
                    x.desliza.clear();
                    x.some = None;
                }
                if brilhante {
                    return Task::done(Msg::TocaRetorno(Retorno::XadrezBrilhante));
                }
                if n != antes && n > 0 {
                    return Task::done(Msg::TocaRetorno(Retorno::XadrezLance));
                }
            }
            XadrezMsg::VaiAo(n) => {
                let linhas = self
                    .xadrez
                    .as_ref()
                    .map_or(0, |x| x.no_fim().div_ceil(2).saturating_sub(1));
                let y = (n.saturating_sub(1) / 2) as f32 / linhas.max(1) as f32;
                return Task::batch([
                    self.aplica_xadrez(XadrezMsg::Olha(n)),
                    iced::widget::operation::snap_to(
                        LISTA,
                        iced::widget::scrollable::RelativeOffset {
                            x: 0.0,
                            y: y.min(1.0),
                        },
                    ),
                ]);
            }
            XadrezMsg::Revisa => {
                let Some(x) = &mut self.xadrez else {
                    return Task::none();
                };
                let lances = x.jogo.passos.iter().map(|p| p.uci.clone()).collect();
                let (trabalho, novas) = motor::comeca(x.id.clone(), lances);
                x.viu_fim = true;
                x.revisao = Some(Revisando::Andando {
                    _trabalho: trabalho,
                    baixando: false,
                    p: 0.0,
                });
                super::efeitos::trocou("xadrez-revisao");
                let id = x.id.clone();
                return Task::run(novas, move |a| manda(XadrezMsg::Andou(id.clone(), a)));
            }
            XadrezMsg::Andou(id, a) => {
                let Some(x) = self.xadrez.as_mut().filter(|x| x.id == id) else {
                    return Task::none();
                };
                // Closed before it finished.
                let Some(Revisando::Andando { baixando, p, .. }) = &mut x.revisao else {
                    return Task::none();
                };
                match a {
                    motor::Andamento::Baixando(q) => (*baixando, *p) = (true, q),
                    motor::Andamento::Analisando(q) => (*baixando, *p) = (false, q.max(*p % 1.0)),
                    motor::Andamento::Falhou(e) => x.revisao = Some(Revisando::Falhou(e)),
                    motor::Andamento::Pronta(r) => {
                        x.revisao = Some(Revisando::Pronta {
                            r,
                            resumo: true,
                            melhor: false,
                            barra: 50.0,
                        });
                        anim::dispara(analise::BARRA, Duration::from_millis(600));
                        super::efeitos::trocou("xadrez-revisao");
                    }
                }
            }
            XadrezMsg::Resumo => {
                if let Some(Revisando::Pronta { resumo, melhor, .. }) =
                    self.xadrez.as_mut().and_then(|x| x.revisao.as_mut())
                {
                    (*resumo, *melhor) = (true, false);
                    super::efeitos::trocou("xadrez-revisao");
                }
            }
            XadrezMsg::Melhor(sim) => {
                let Some(x) = &mut self.xadrez else {
                    return Task::none();
                };
                let n = x.vendo();
                if let Some(Revisando::Pronta { r, melhor, .. }) = &mut x.revisao {
                    *melhor = sim;
                    let passo = n
                        .checked_sub(1)
                        .and_then(|i| r.notas.get(i)?.melhor.clone());
                    if sim && let Some(p) = passo {
                        x.desliza = vec![(p.de, p.para)];
                        x.desliza.extend(p.torre);
                        x.some = p.captura.map(|(c, q)| (c, p.depois.side_to_move(), q));
                        anim::dispara("xadrez-lance", DESLIZE);
                    } else {
                        x.anima(n, false, false);
                    }
                    anim::dispara(analise::SELO, analise::SELO_DURA);
                    return Task::done(Msg::TocaRetorno(Retorno::XadrezLance));
                }
            }
            XadrezMsg::SaiDaRevisao => {
                if let Some(x) = &mut self.xadrez {
                    x.revisao = None;
                    super::efeitos::trocou("xadrez-revisao");
                }
            }
            XadrezMsg::Vira => {
                if let Some(x) = &mut self.xadrez {
                    x.virado = !x.virado;
                    x.solta();
                    x.desliza.clear();
                    x.some = None;
                }
            }
            XadrezMsg::Modo(modo) => {
                if modo != Modo::Minimizado {
                    self.praca = None;
                    if let Some(w) = &mut self.wordle {
                        w.modo = Modo::Minimizado;
                    }
                }
                if let Some(x) = &mut self.xadrez {
                    if x.modo == Modo::Minimizado && modo != Modo::Minimizado {
                        anim::dispara("xadrez-abre", Duration::from_millis(240));
                    }
                    x.modo = modo;
                }
                return rola_lances();
            }
            XadrezMsg::PedeDesistir(sim) => {
                if let Some(x) = &mut self.xadrez {
                    x.desistindo = sim;
                }
            }
            XadrezMsg::Desiste => {
                let Some(x) = &mut self.xadrez else {
                    return Task::none();
                };
                x.desistindo = false;
                let Some(l) = &mut x.local else {
                    let id = x.id.clone();
                    return self.age_no_xadrez(id, serde_json::json!({ "acao": "desistir" }));
                };
                l.partida.fim = Some(Fim {
                    motivo: "desistencia".into(),
                    vencedor: Some(1 - l.meu),
                });
                let (p, eu) = (l.partida.clone(), l.meu);
                return self.acabou_o_xadrez(&p, Some(eu));
            }
            XadrezMsg::FechaFim => {
                if let Some(x) = &mut self.xadrez {
                    x.viu_fim = true;
                }
            }
            XadrezMsg::MostraFim => {
                anim::dispara("xadrez-fim", Duration::from_millis(260));
            }
            XadrezMsg::Festeja => anim::dispara(FESTA, Duration::from_millis(2600)),
            XadrezMsg::Fecha => self.xadrez = None,
            XadrezMsg::Tique => {}
        }
        Task::none()
    }

    /// My move: it is on the board at once and the server confirms it.
    fn faz_lance(&mut self, uci: String, arrastou: bool) -> Task<Msg> {
        let uid = self.meu_uid.clone();
        let Some(x) = &mut self.xadrez else {
            return Task::none();
        };
        let Some(p) = x.partida() else {
            return Task::none();
        };
        let n = x.no_fim();
        let minha_vez = p.jogando()
            && !x.enviando
            && x.olhando.is_none()
            && x.meu_lado(&p, uid.as_deref()) == Some(n % 2);
        x.solta();
        if !minha_vez || !x.jogo.joga(&uci) {
            return Task::none();
        }
        x.erro = None;
        x.anima(n + 1, false, arrastou);
        if x.local.is_some() {
            return self.depois_do_lance_local(uci);
        }
        x.enviando = true;
        let som = x.som_do_ultimo(x.jogo.fim().is_some());
        let id = x.id.clone();
        Task::batch([
            Task::batch(som.map(|s| Task::done(Msg::TocaRetorno(s)))),
            rola_lances(),
            self.age_no_xadrez(
                id,
                serde_json::json!({ "acao": "lance", "lance": uci, "n": n }),
            ),
        ])
    }

    fn comeca_contra_computador(&mut self, nivel: Nivel, cor: Cor) -> Task<Msg> {
        let meu = match cor {
            Cor::Brancas => 0,
            Cor::Pretas => 1,
            Cor::Sorteio => usize::from(fastrand::bool()),
        };
        let eu = Jogador {
            uid: self.meu_uid.clone().unwrap_or_default(),
            nome: self.entrada.nome.clone(),
        };
        let pc = Jogador {
            uid: String::new(),
            nome: "Computador".into(),
        };
        let (brancas, pretas) = if meu == 0 { (eu, pc) } else { (pc, eu) };
        let id = format!("pc-{:x}", fastrand::u64(..));
        let mut x = EstadoXadrez::novo(id.clone());
        x.virado = meu == 1;
        x.local = Some(Local {
            nivel,
            meu,
            partida: Partida {
                id,
                conversa: String::new(),
                ts: 0.0,
                minutos: 0,
                incremento: 0,
                brancas: Some(brancas),
                pretas: Some(pretas),
                lances: Vec::new(),
                tempo: None,
                corre: false,
                empate: None,
                revanche: None,
                proxima: None,
                fim: None,
                placar: [0.0; 2],
            },
        });
        self.abre_xadrez(x);
        if meu == 1 {
            return self.vez_do_computador();
        }
        Task::none()
    }

    /// A move of a game against the computer is on the board.
    fn depois_do_lance_local(&mut self, uci: String) -> Task<Msg> {
        let Some(x) = &mut self.xadrez else {
            return Task::none();
        };
        let fim = x.jogo.fim();
        let som = x.som_do_ultimo(fim.is_some());
        let Some(l) = &mut x.local else {
            return Task::none();
        };
        l.partida.lances.push(uci);
        l.partida.fim = fim;
        let (p, meu) = (l.partida.clone(), l.meu);
        let segue = if p.fim.is_some() {
            self.acabou_o_xadrez(&p, Some(meu))
        } else if p.vez() != meu {
            self.vez_do_computador()
        } else {
            Task::none()
        };
        Task::batch([
            Task::batch(som.map(|s| Task::done(Msg::TocaRetorno(s)))),
            rola_lances(),
            segue,
        ])
    }

    fn vez_do_computador(&self) -> Task<Msg> {
        let Some(x) = &self.xadrez else {
            return Task::none();
        };
        let Some(l) = &x.local else {
            return Task::none();
        };
        let (jogo, nivel, id, n) = (x.jogo.clone(), l.nivel, x.id.clone(), x.no_fim());
        em_segundo_plano(
            move || {
                let comeco = Instant::now();
                let lance = regras::pensa(&jogo, nivel);
                // An instant answer feels like a machine, not like an opponent.
                std::thread::sleep(Duration::from_millis(650).saturating_sub(comeco.elapsed()));
                (id, n, lance)
            },
            |(id, n, lance)| manda(XadrezMsg::Computador { id, n, lance }),
        )
    }
}

fn rola_lances() -> Task<Msg> {
    iced::widget::operation::snap_to(
        LISTA,
        iced::widget::scrollable::RelativeOffset { x: 0.0, y: 1.0 },
    )
}

/// Games whose end was already shown, so a repeated notice does not celebrate
/// it again.
fn anim_do_fim_marcada(id: &str) -> bool {
    static VISTOS: LazyLock<RwLock<std::collections::HashSet<String>>> =
        LazyLock::new(Default::default);
    VISTOS.write().is_ok_and(|mut v| !v.insert(id.to_string()))
}

/// What to tell somebody who is not looking at the board: my turn, or the end.
pub fn para_avisar(p: &Partida, uid: Option<&str>) -> Option<(String, String)> {
    let eu = p.lado_de(uid)?;
    let outro = p.nome(1 - eu);
    if p.cancelada() || !(p.jogando() || p.fim.is_some()) {
        return None;
    }
    if let Some(f) = &p.fim {
        return Some((format!("Xadrez com {outro}"), frase_do_fim(p, f, Some(eu))));
    }
    if p.vez() != eu {
        return None;
    }
    let jogo = Jogo::de(&p.lances);
    Some((
        "Sua vez no xadrez".into(),
        match jogo.passos.last() {
            Some(l) => format!("{outro} jogou {}", l.nome),
            None => format!("{outro} aceitou a partida"),
        },
    ))
}

// --- Texts -----------------------------------------------------------------------

fn titulo_do_fim(p: &Partida, f: &Fim, eu: Option<usize>) -> String {
    match (f.vencedor, eu) {
        _ if f.motivo == "cancelada" => "Partida cancelada".into(),
        (None, _) => "Empate".into(),
        (Some(v), Some(e)) if v == e => "Você venceu!".into(),
        (Some(_), Some(_)) => "Você perdeu".into(),
        (Some(v), None) => format!("{} venceu", p.nome(v)),
    }
}

/// Both in one line.
fn frase_do_fim(p: &Partida, f: &Fim, eu: Option<usize>) -> String {
    let titulo = titulo_do_fim(p, f, eu);
    format!("{} {}", titulo.trim_end_matches('!'), por_que(f))
}

fn por_que(f: &Fim) -> &'static str {
    match f.motivo.as_str() {
        "mate" => "por xeque-mate",
        "tempo" if f.vencedor.is_none() => "o tempo acabou, mas falta peça para o mate",
        "tempo" => "no tempo",
        "desistencia" => "por desistência",
        "acordo" => "por acordo",
        "afogamento" => "por afogamento",
        "material" => "por falta de peças",
        "repeticao" => "por repetição de lances",
        "cinquenta" => "pela regra dos 50 lances",
        _ => "",
    }
}

fn relogio(ms: f64) -> String {
    let s = ms / 1000.0;
    if s < 20.0 {
        let d = (s * 10.0).floor() as u32;
        return format!("0:{:02},{}", d / 10, d % 10);
    }
    let s = s.ceil() as u32;
    if s >= 3600 {
        return format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    }
    format!("{}:{:02}", s / 60, s % 60)
}

fn pontos(x: f32) -> String {
    match (x.floor() as u32, x.fract() > 0.0) {
        (0, true) => "½".into(),
        (n, true) => format!("{n}½"),
        (n, false) => n.to_string(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn partida(id: &str, lances: &str) -> Partida {
        serde_json::from_value(serde_json::json!({
            "id": id, "conversa": "grp_x", "ts": 1, "minutos": 5, "incremento": 0,
            "brancas": { "uid": "a", "nome": "Ana" }, "pretas": { "uid": "b", "nome": "Bia" },
            "lances": lances.split_whitespace().collect::<Vec<_>>(),
            "tempo": [300_000, 299_000.5], "corre": false, "empate": null, "revanche": null,
            "proxima": null, "fim": null, "placar": [0.5, 1]
        }))
        .expect("como o servidor manda")
    }

    #[test]
    fn old_news_never_replaces_newer_ones() {
        assert!(guarda(partida("t1", "e2e4 e7e5")));
        assert!(!guarda(partida("t1", "e2e4 e7e5")));
        assert!(!guarda(partida("t1", "e2e4")));
        assert_eq!(busca("t1").unwrap().lances.len(), 2);
        let mut fim = partida("t1", "e2e4 e7e5");
        fim.fim = Some(Fim {
            motivo: "tempo".into(),
            vencedor: Some(0),
        });
        guarda(fim);
        guarda(partida("t1", "e2e4 e7e5 g1f3"));
        assert!(busca("t1").unwrap().fim.is_some());
    }

    #[test]
    fn the_board_follows_the_server_without_losing_my_move() {
        let l = |s: &str| -> Vec<String> { s.split_whitespace().map(String::from).collect() };
        let mut x = EstadoXadrez::novo("t2".into());
        assert!(x.sincroniza(&l("e2e4")));
        assert!(!x.sincroniza(&l("e2e4")));
        // My answer is on the board, still on its way; an older notice arrives.
        assert!(x.jogo.joga("e7e5"));
        x.enviando = true;
        assert!(!x.sincroniza(&l("e2e4")));
        assert_eq!(x.no_fim(), 2);
        // Refused by the server: it comes off the board.
        x.enviando = false;
        x.sincroniza(&l("e2e4"));
        assert_eq!(x.no_fim(), 1);
    }

    #[test]
    fn who_is_told_and_what() {
        let p = partida("t3", "e2e4 e7e5 g1f3");
        let (t, c) = para_avisar(&p, Some("b")).unwrap();
        assert_eq!(
            (t.as_str(), c.as_str()),
            ("Sua vez no xadrez", "Ana jogou Cf3")
        );
        assert_eq!(para_avisar(&p, Some("a")), None);
        assert_eq!(para_avisar(&p, Some("c")), None);
    }

    #[test]
    fn clock_and_score_texts() {
        assert_eq!(relogio(600_000.0), "10:00");
        assert_eq!(relogio(59_001.0), "1:00");
        assert_eq!(relogio(9_460.0), "0:09,4");
        assert_eq!(relogio(0.0), "0:00,0");
        assert_eq!(
            (pontos(0.5), pontos(2.0), pontos(1.5)),
            ("½".into(), "2".into(), "1½".into())
        );
    }
}
