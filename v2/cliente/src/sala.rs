//! O núcleo de uma sala: WebSocket com o servidor, quem está lá, chat, e uma
//! conexão WebRTC com cada pessoa que está na chamada.
//!
//! Fala exatamente o protocolo da v1 (`public/index.html`, `handleSignal`),
//! então o app novo e o site convivem na mesma sala. As regras que importam
//! vieram de lá e foram validadas no protótipo (`v2/prototipo-tela`):
//!
//! - Entra-se na sala como espectador; a chamada é outro passo.
//! - Só existe conexão entre duas pessoas quando as DUAS estão na chamada.
//! - Quem chega oferece (`room-info`); quem já estava espera (`peer-joined`);
//!   no `mode-state`, quem oferece sai da comparação de ids.
//! - Negociação perfeita com rollback; candidato ICE adiantado vai pra fila.
//! - A tela é anunciada (`screen-state`) antes de qualquer SDP.
//! - `removeTrack` do outro lado não dispara `ended`: caixa de vídeo fecha
//!   pelo aviso (`screen-state`/`camera-state`/`mode-state`/`peer-left`).
//!
//! Tudo roda num ator só: cada mensagem e cada evento das conexões é tratado
//! até o fim antes do próximo, o que serializa a negociação de graça.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use futures_util::StreamExt;
use libwebrtc::audio_frame::AudioFrame;
use libwebrtc::audio_source::AudioSourceOptions;
use libwebrtc::audio_source::native::NativeAudioSource;
use libwebrtc::ice_candidate::IceCandidate;
use libwebrtc::media_stream_track::MediaStreamTrack;
use libwebrtc::peer_connection::{OfferOptions, PeerConnection, PeerConnectionState, TrackEvent};
use libwebrtc::peer_connection_factory::native::PeerConnectionFactoryExt;
use libwebrtc::peer_connection_factory::{IceServer, PeerConnectionFactory, RtcConfiguration};
use libwebrtc::prelude::{
    AnswerOptions, RtpSender, SdpType, SessionDescription, SignalingState, VideoFormatType,
};
use libwebrtc::video_stream::native::NativeVideoStream;
use libwebrtc::{audio_track::RtcAudioTrack, video_track::RtcVideoTrack};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::api::Servidor;
use crate::captura_camera;
use crate::captura_tela;
use crate::volumes;

// --- o que a interface vê --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NivelConexao {
    #[default]
    Indefinido,
    Boa,
    Media,
    Ruim,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct QualidadeConexao {
    pub nivel: NivelConexao,
    pub perda: Option<f64>,
    pub rtt_ms: Option<u64>,
    pub jitter_ms: Option<u64>,
    pub bitrate_kbps: Option<u64>,
    pub rota: Option<String>,
}

impl QualidadeConexao {
    #[allow(dead_code)]
    pub fn texto(&self) -> String {
        if self.nivel == NivelConexao::Indefinido {
            return "Medindo conexão...".into();
        }
        let mut partes = Vec::new();
        if let Some(p) = self.perda {
            partes.push(format!("perda {:.1}%", p * 100.0));
        }
        if let Some(r) = self.rtt_ms {
            partes.push(format!("ida e volta {}ms", r));
        }
        let rotulo = match self.nivel {
            NivelConexao::Boa => "Conexão boa",
            NivelConexao::Media => "Conexão instável",
            NivelConexao::Ruim => "Conexão ruim",
            NivelConexao::Indefinido => "Medindo conexão...",
        };
        if partes.is_empty() {
            rotulo.into()
        } else {
            format!("{rotulo} ({})", partes.join(", "))
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Pessoa {
    pub id: String,
    pub uid: Option<String>,
    pub nome: String,
    pub eu: bool,
    pub espectador: bool,
    pub mudo: bool,
    pub surdo: bool,
    pub apresentando: bool,
    pub com_camera: bool,
    /// Has the Wordle open.
    pub no_wordle: bool,
    pub no_xadrez: bool,
    pub conexao: Option<PeerConnectionState>,
    pub volume: f32,
    pub volume_tela: f32,
    pub volume_anterior: Option<f32>,
    pub volume_tela_anterior: Option<f32>,
    pub falando: bool,
    pub mudo_forcado: bool,
    pub dono: bool,
    pub qualidade: Option<QualidadeConexao>,
    pub avatar: Option<String>,
    pub cor: Option<String>,
    pub cor_nome: Option<String>,
    pub efeito_nome: Option<String>,
    pub bio: Option<String>,
    pub status: Option<String>,
    pub arroba: Option<String>,
    pub atividade: Option<crate::api::Atividade>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespostaA {
    pub id: String,
    pub autor: String,
    pub texto: String,
}

#[derive(Debug, Clone, Default)]
pub struct Mensagem {
    pub id: String,
    pub autor: String,
    pub uid: Option<String>,
    pub texto: String,
    pub ts: i64,
    pub editada_em: Option<i64>,
    /// Bytes da imagem (PNG/JPEG/GIF/WebP), já decodificados do base64.
    pub imagem: Option<Vec<u8>>,
    pub gif: Option<String>,
    pub resposta_a: Option<RespostaA>,
    pub reacoes: std::collections::HashMap<String, Vec<String>>,
    pub mencoes: Vec<String>,
    pub mencoes_uids: Vec<String>,
    pub sussurro: bool,
    pub sussurro_para: Vec<String>,
    pub enquete: Option<Enquete>,
    pub votos: std::collections::HashMap<String, usize>,
    /// Mensagem de sistema (`chamada`, `perdida`, `grupo`): sem autor, sem
    /// ações. O texto vem pronto do servidor.
    pub sistema: Option<String>,
    /// Dados extras: de quem foi encaminhada, ou detalhes da chamada.
    pub extra: MensagemExtra,
}

/// Campos opcionais de uma mensagem que só alguns tipos têm.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MensagemExtra {
    /// Mensagem encaminhada: nome de quem escreveu o original.
    pub encaminhada_de: Option<String>,
    /// Mensagem de sistema `chamada`: quem ligou, quanto durou, quem perdeu.
    pub quem: Option<String>,
    pub duracao: Option<String>,
    pub perdeu: Vec<String>,
    /// System message `fixou`: id of the message that was pinned.
    pub alvo: Option<String>,
    /// Mensagem de "app" (hoje só `wordle`) e o número do jogo do dia.
    pub app: Option<String>,
    pub wordle_numero: Option<i64>,
    pub wordle_dia: Option<String>,
    /// The chess game of the message (kept in `ui::xadrez`).
    pub xadrez: Option<String>,
    /// Arquivo anexado (enviado por `/api/arquivo`, baixado por demanda).
    pub arquivo: Option<ArquivoMsg>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArquivoMsg {
    pub id: String,
    pub nome: String,
    pub tam: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Enquete {
    pub pergunta: String,
    pub opcoes: Vec<String>,
    /// When the voting closes, in ms. The server sets it from the length asked;
    /// polls from older apps never close.
    #[serde(default)]
    pub ate: Option<i64>,
}

impl Enquete {
    pub fn nova(pergunta: String, opcoes: Vec<String>, horas: u32) -> Self {
        Self {
            pergunta,
            opcoes,
            ate: Some(agora_ms() + i64::from(horas) * 3_600_000),
        }
    }
}

/// Identifies a message until the server gives it an id.
pub fn novo_nonce() -> String {
    format!("{:016x}", fastrand::u64(..))
}

pub fn agora_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[derive(Debug, Clone)]
pub struct Quadro {
    pub dono: String,
    pub de_tela: bool,
    pub largura: u32,
    pub altura: u32,
    /// RGBA, 4 bytes por pixel.
    pub rgba: Vec<u8>,
}

impl Quadro {
    /// My own camera, flipped like a mirror when that is on. Only what I see:
    /// the others get the frame as it is.
    fn no_espelho(mut self) -> Self {
        if captura_camera::ESPELHO.load(std::sync::atomic::Ordering::Relaxed) {
            for linha in self.rgba.chunks_exact_mut(self.largura as usize * 4) {
                linha.as_chunks_mut::<4>().0.reverse();
            }
        }
        self
    }
}

#[derive(Debug, Clone)]
pub enum Evento {
    Pronta(mpsc::UnboundedSender<Comando>),
    Entrou {
        meu_id: String,
    },
    Pessoas(Vec<Pessoa>),
    /// Alguém começou (`ativo`) ou parou de assistir a minha transmissão.
    AlguemAssiste {
        nome: String,
        ativo: bool,
    },
    /// The newest messages, and whether the server has older ones.
    Historico(Vec<Mensagem>, bool),
    Chat(Box<Mensagem>),
    MensagemEditada {
        id: String,
        texto: String,
        editada_em: i64,
        mencoes: Vec<String>,
        mencoes_uids: Vec<String>,
    },
    MensagemApagada(String),
    /// Ids of the pinned messages, the last one first.
    Fixadas(Vec<String>),
    ReacoesAtualizadas {
        id: String,
        reacoes: std::collections::HashMap<String, Vec<String>>,
    },
    Quadro(Quadro),
    VideoFechou {
        dono: String,
        de_tela: bool,
    },
    QuadroPrevia(Quadro),
    MeuEstado {
        na_chamada: bool,
        mudo: bool,
        surdo: bool,
        apresentando: bool,
        com_camera: bool,
        mudo_forcado: bool,
    },
    Aviso(String),
    /// A conexão com o servidor voltou: some o aviso de "conexão perdida".
    Reconectado,
    /// The server has the message of this nonce (or refused it).
    Enviada(String),
    Recusada(String),
    Caiu(String),
    PttTransmitindo(bool),
    DispositivosAudio {
        entradas: Vec<crate::dispositivos::DispositivoAudio>,
        saidas: Vec<crate::dispositivos::DispositivoAudio>,
    },
    Falando {
        id: String,
        falando: bool,
    },
    FalandoNoMudo(bool),
    AvisoDeEco,
    QualidadeConexao {
        id: String,
        qualidade: QualidadeConexao,
    },
    Digitando {
        de: String,
        nome: String,
        digitando: bool,
    },
    Voto {
        id: String,
        votos: std::collections::HashMap<String, usize>,
    },
    InfoSala {
        sou_dono: bool,
    },
    ReacaoFlutuante {
        de: String,
        emoji: String,
    },
    /// Alguém do grupo jogou o Wordle dessa rodada: recarregar a grade.
    WordleGrupoMudou(String),
    CutucadaRecebida {
        de_nome: String,
    },
    CutucadaEnviada {
        para_nome: String,
    },
    SomRecebido {
        de_id: String,
        id: String,
        /// Volume (0–100) escolhido por quem soltou o som.
        vol: u8,
    },
    QuadroEstado(Vec<crate::ui::quadro::Traco>),
    QuadroTraco(crate::ui::quadro::Traco),
    QuadroLimpo {
        quem: String,
    },
    Roletas(Vec<crate::ui::roleta::Roleta>),
    RoletaResultado {
        id: String,
        indice: usize,
        por: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct ImagemAnexo {
    pub mime: String,
    pub data: String,
}

#[derive(Debug, Clone)]
pub enum Comando {
    /// App-wide playout volume (1.0 = 100%, up to 2.0).
    VolumeSaida(f32),
    Chat {
        /// `novo_nonce()`; comes back in `Evento::Enviada`.
        nonce: String,
        texto: String,
        imagem: Option<ImagemAnexo>,
        gif: Option<String>,
        resposta_a: Option<RespostaA>,
        para: Option<Vec<String>>,
        enquete: Option<Enquete>,
    },
    VotarEnquete {
        id: String,
        opcao: usize,
    },
    EditaChat {
        id: String,
        texto: String,
    },
    ApagaChat {
        id: String,
    },
    ReagirChat {
        id: String,
        emoji: String,
    },
    /// Pins the message, or takes it off the pinned ones.
    FixarChat(String, bool),
    Digitando(bool),
    EntrarNaChamada,
    SairDaChamada,
    Mudo(bool),
    Surdo(bool),
    CompartilharTela {
        apps: Vec<String>,
        perfil: captura_tela::PerfilTela,
        auto_bitrate: bool,
    },
    PararTela,
    /// Changes the running stream (quality, fps, sound) without stopping it.
    AjustaTela {
        apps: Vec<String>,
        perfil: captura_tela::PerfilTela,
        auto_bitrate: bool,
    },
    PreviaCamera(Option<usize>),
    CancelaPreviaCamera,
    IniciarCamera {
        indice: usize,
    },
    PararCamera,
    AjustaVolume {
        id: String,
        volume: f32,
        de_tela: bool,
    },
    AlternaMute {
        id: String,
        de_tela: bool,
    },
    PttConfigurado {
        ativo: bool,
    },
    PttTransmitindo(bool),
    AtualizaDispositivosAudio,
    SelecionaDispositivoGravacao(String),
    /// Liga/desliga a supressão de ruído (RNNoise) do microfone.
    DefineSupressaoRuido(bool),
    SelecionaDispositivoReproducao(String),
    AtualizaPerfilSala {
        cor: Option<String>,
        cor_nome: Option<String>,
        efeito_nome: Option<String>,
    },
    TrocarStatus(String),
    TrocarAtividade(Option<crate::api::Atividade>),
    EnviarReacao(String),
    Cutucar(String),
    /// Avisa o dono da transmissão que comecei/parei de assistir.
    Assistindo(String, bool),
    /// The Wordle was opened or closed here.
    NoWordle(bool),
    /// I opened or left the chess.
    NoXadrez(bool),
    /// Id do som e volume (0–100) do emissor.
    EnviarSom(String, u8),
    EnviarTraco(crate::ui::quadro::Traco),
    LimparQuadro,
    CriarRoleta {
        nome: String,
        opcoes: Vec<String>,
    },
    EditarRoleta {
        id: String,
        nome: String,
        opcoes: Vec<String>,
    },
    ApagarRoleta(String),
    GirarRoleta(String),
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct Entrada {
    pub servidor: Servidor,
    pub token: String,
    pub sala: String,
    /// Nome de exibição da conta (o servidor não o repete no `room-info`).
    pub nome: String,
    /// Login da conta: menção por `@usuario` também cita a pessoa.
    pub usuario: Option<String>,
}

// --- escada de bitrate de tela ---------------------------------------------

pub const DEGRAUS_DE_BITRATE: [f64; 4] = [1.0, 0.5, 0.25, 0.12];
pub const BITRATE_MINIMO: u64 = 200_000;
pub const AMOSTRAS_BOAS_PRA_SUBIR: u32 = 4;

#[derive(Debug, Clone, Copy, Default)]
pub struct AmostraEnvio {
    pub enviados: u64,
    pub perdidos: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AmostraInbound {
    pub perdidos: u64,
    pub recebidos: u64,
}

#[derive(Debug, Clone, Default)]
pub struct EscadaBitrate {
    pub degrau: usize,
    pub amostras_boas: u32,
}

impl EscadaBitrate {
    pub fn reinicia(&mut self) {
        self.degrau = 0;
        self.amostras_boas = 0;
    }

    pub fn bitrate_atual(&self, teto: u64) -> u64 {
        let frac = DEGRAUS_DE_BITRATE.get(self.degrau).copied().unwrap_or(0.12);
        ((teto as f64 * frac).round() as u64).max(BITRATE_MINIMO)
    }

    pub fn atualiza(&mut self, nivel: &str) -> bool {
        let antes = self.degrau;
        match nivel {
            "ruim" => {
                self.degrau = (self.degrau + 1).min(DEGRAUS_DE_BITRATE.len() - 1);
                self.amostras_boas = 0;
            }
            "boa" => {
                self.amostras_boas += 1;
                if self.amostras_boas >= AMOSTRAS_BOAS_PRA_SUBIR && self.degrau > 0 {
                    self.degrau -= 1;
                    self.amostras_boas = 0;
                }
            }
            _ => {
                self.amostras_boas = 0;
            }
        }
        self.degrau != antes
    }
}

pub fn classifica_conexao(perda: Option<f64>, rtt_ms: Option<u64>) -> &'static str {
    if perda.is_none() && rtt_ms.is_none() {
        return "indefinido";
    }
    let perda_ruim = perda.map(|p| p > 0.08).unwrap_or(false);
    let perda_media = perda.map(|p| p > 0.02).unwrap_or(false);
    let rtt_ruim = rtt_ms.map(|r| r > 350).unwrap_or(false);
    let rtt_medio = rtt_ms.map(|r| r > 150).unwrap_or(false);

    if perda_ruim || rtt_ruim {
        "ruim"
    } else if perda_media || rtt_medio {
        "media"
    } else {
        "boa"
    }
}

/// Põe o som da transmissão (fonte própria, `NativeAudioSource`) sempre num
/// transceptor NOVO. Com `add_track`, o WebRTC reaproveita um transceptor de
/// áudio que a oferta do outro lado criou (ele transmitiu antes, ou os dois
/// começaram juntos e houve colisão); esse fluxo nasceu sem trilha, fica
/// registrado no módulo de áudio como fluxo do microfone e passa a receber o
/// microfone (thread do Pulse) e o som dos apps (task do tokio) ao mesmo tempo:
/// `audio_send_stream.cc:404 Check failed: !race_checker.RaceDetected()` e o
/// app aborta. Reproduzido em `tests::corrida_adm_com_som_de_apps`.
pub fn adiciona_em_transceptor_novo(
    pc: &PeerConnection,
    audio: &RtcAudioTrack,
    ids: &[impl AsRef<str>],
) -> std::result::Result<RtpSender, libwebrtc::RtcError> {
    pc.add_transceiver(
        MediaStreamTrack::Audio(audio.clone()),
        libwebrtc::rtp_transceiver::RtpTransceiverInit {
            direction: libwebrtc::rtp_transceiver::RtpTransceiverDirection::SendRecv,
            stream_ids: ids.iter().map(|i| i.as_ref().to_string()).collect(),
            send_encodings: Vec::new(),
        },
    )
    .map(|t| t.sender())
}

/// Frames per second the picture among `remetentes` goes out with. From the
/// sender itself: the connection's stats also bring the camera and every share
/// that already ended, those with 0, and a second share in the same call lost
/// resolution for no reason.
async fn fps_enviado(remetentes: &[RtpSender]) -> Option<f64> {
    for r in remetentes {
        for s in r.get_stats().await.unwrap_or_default() {
            if let libwebrtc::stats::RtcStats::OutboundRtp(o) = s
                && o.stream.kind == "video"
            {
                return Some(o.outbound.frames_per_second);
            }
        }
    }
    None
}

/// Bandwidth estimate of a screen share, per peer (bits/s). The floor keeps one
/// hiccup from taking the estimate to 30-100 kbps (1 fps for about a minute).
const BANDA_MINIMA_TELA: i32 = 600_000;
const BANDA_INICIAL_TELA: i32 = 2_500_000;

pub fn configura_remetente_tela(
    sender: &RtpSender,
    perfil: captura_tela::PerfilTela,
    degrau: usize,
    reducao_fps: u8,
) {
    // The stream's sound shares the list of senders and has its own rate.
    if !matches!(sender.track(), Some(MediaStreamTrack::Video(_))) {
        return;
    }
    let mut params = sender.parameters();
    params.set_degradation_preference(libwebrtc::rtp_parameters::DegradationPreference::Balanced);
    let bitrate = EscadaBitrate {
        degrau,
        amostras_boas: 0,
    }
    .bitrate_atual(perfil.teto_bitrate());
    let fps = perfil.fps() as f64;
    if params.encodings.is_empty() {
        params
            .encodings
            .push(libwebrtc::rtp_parameters::RtpEncodingParameters::default());
    }
    let reducao = perfil.fator_de_reducao_com(reducao_fps);
    for enc in &mut params.encodings {
        enc.max_bitrate = Some(bitrate);
        enc.max_framerate = Some(fps);
        enc.scale_resolution_down_by = (reducao > 1.0).then_some(reducao);
    }
    if let Err(e) = sender.set_parameters(params) {
        log::warn!("[tela] erro ao aplicar parâmetros no RtpSender: {e:?}");
    }
}

/// Opus targets (bits/s). Without them libwebrtc sends 32 kbps per channel.
const TAXA_DA_VOZ: u64 = 64_000;
const TAXA_DO_SOM_DA_TELA: u64 = 160_000;

fn configura_remetente_som(sender: &RtpSender, taxa: u64) {
    let mut params = sender.parameters();
    for enc in &mut params.encodings {
        enc.max_bitrate = Some(taxa);
    }
    if let Err(e) = sender.set_parameters(params) {
        log::warn!("[audio] erro ao aplicar a taxa do som: {e:?}");
    }
}

/// Opus is mono unless the receiver asks for stereo in its own description:
/// asks for it in `local`, only for the sound of the other side's screen.
fn pede_estereo_da_tela(
    local: SessionDescription,
    remota: &str,
    tipo: SdpType,
) -> SessionDescription {
    let mid = |secao: &str| {
        let l = secao.lines().find(|l| l.starts_with("a=mid:"));
        l.map(|l| l.trim_end().to_string())
    };
    let telas: Vec<String> = remota
        .split("\r\nm=")
        .filter(|s| s.starts_with("audio") && s.contains("a=msid:lincast-tela-"))
        .filter_map(mid)
        .collect();
    let texto = local.to_string();
    let secoes: Vec<String> = texto
        .split("\r\nm=")
        .map(|s| {
            let da_tela = s.starts_with("audio") && mid(s).is_some_and(|m| telas.contains(&m));
            let opus = s
                .lines()
                .find_map(|l| l.strip_prefix("a=rtpmap:")?.strip_suffix(" opus/48000/2"));
            match opus {
                Some(pt) if da_tela && !s.contains("stereo=1") => {
                    let fmtp = format!("a=fmtp:{pt} ");
                    s.replacen(&fmtp, &format!("{fmtp}stereo=1;"), 1)
                }
                _ => s.to_string(),
            }
        })
        .collect();
    SessionDescription::parse(&secoes.join("\r\nm="), tipo).unwrap_or(local)
}

// --- ator ------------------------------------------------------------------

enum Interno {
    Servidor(Value),
    Caiu(String),
    Ui(Comando),
    Negociar(String),
    Candidato(String, IceCandidate),
    Estado(String, PeerConnectionState),
    Trilha(String, TrackEvent),
    Falando(String, bool),
    NivelMicLocal(f32),
    NivelRemoto(String, f32),
    CicloEco,
    CicloQualidade,
    /// Hora de medir o próprio microfone.
    CicloMic,
    /// A captura de tela de número `n` terminou (por nós ou por fora).
    TelaAcabou(u64),
    /// The capture of camera number `n` ended (by us or unplugged).
    CameraAcabou(u64),
    /// The picker of request `n` closed, with a capture or without one.
    TelaPronta(
        u64,
        PedidoTela,
        Result<captura_tela::Captura, captura_tela::Falha>,
    ),
    /// The sound helper `n` ended by itself.
    AjudanteParou(u64),
}

/// What to do with a capture once the person picks what to share.
struct PedidoTela {
    apps: Vec<String>,
    perfil: captura_tela::PerfilTela,
    auto_bitrate: bool,
}

/// A running `linchat-audio` and the task that feeds its sound to a source.
struct Ajudante {
    n: u64,
    desde: std::time::Instant,
    leitor: tokio::task::JoinHandle<()>,
    _filho: tokio::process::Child,
}

impl Ajudante {
    fn novo(n: u64, leitor: tokio::task::JoinHandle<()>, filho: tokio::process::Child) -> Self {
        Self {
            n,
            desde: std::time::Instant::now(),
            leitor,
            _filho: filho,
        }
    }

    /// Returns only when nothing writes to its source any more: two writers on
    /// the same sending stream trip libwebrtc's race checker (abort).
    async fn encerra(mut self) {
        self.leitor.abort();
        let _ = (&mut self.leitor).await;
    }
}

impl Drop for Ajudante {
    fn drop(&mut self) {
        self.leitor.abort();
    }
}

/// Quick failures in a row before giving up on a sound helper.
const TENTATIVAS_DO_AJUDANTE: u8 = 5;

struct Par {
    pc: PeerConnection,
    educado: bool,
    renegociar: bool,
    pendentes: Vec<IceCandidate>,
    remetentes_tela: Vec<RtpSender>,
    remetentes_camera: Vec<RtpSender>,
    trilhas_voz: Vec<RtcAudioTrack>,
    trilhas_tela: Vec<RtcAudioTrack>,
    /// Tasks reading the received tracks. A closed connection does not end
    /// their streams, so they are aborted with the peer.
    leitores: Vec<tokio::task::JoinHandle<()>>,
    escada_bitrate: EscadaBitrate,
    /// Degraus de resolução tirados para segurar o fps (0 = a do perfil).
    reducao_fps: u8,
    amostras_fps_baixo: u8,
    amostras_fps_bom: u8,
    ultimo_envio: Option<AmostraEnvio>,
    ultimo_inbound: Option<AmostraInbound>,
}

impl Drop for Par {
    fn drop(&mut self) {
        for h in &self.leitores {
            h.abort();
        }
    }
}

struct Tela {
    /// Número desta captura: o aviso de fim de uma antiga não derruba a nova.
    geracao: u64,
    captura: captura_tela::Captura,
    video: RtcVideoTrack,
    audio: Option<RtcAudioTrack>,
    /// Source of `audio`: a new sound choice feeds it from a new helper process.
    fonte_audio: Option<NativeAudioSource>,
    /// Apps whose sound goes with the stream (`*` = whole PC).
    apps: Vec<String>,
    perfil: captura_tela::PerfilTela,
    /// Frames per second the capture was opened with (the profile may ask for less).
    fps_captura: u32,
    auto_bitrate: bool,
    ajudante: Option<Ajudante>,
}

struct Camera {
    captura: captura_camera::CapturaCamera,
    video: RtcVideoTrack,
    geracao: u64,
}

struct Previa {
    parar: std::sync::mpsc::Sender<()>,
    /// The preview thread. It holds the V4L2 device until it returns, so the
    /// next capture of the same camera must wait for it (EBUSY otherwise).
    fio: std::thread::JoinHandle<()>,
}

struct Ator {
    saida: iced::futures::channel::mpsc::Sender<Evento>,
    ws: mpsc::UnboundedSender<Value>,
    tx: mpsc::UnboundedSender<Interno>,
    fabrica: PeerConnectionFactory,
    rtc: RtcConfiguration,
    meu_id: String,
    /// `meu_id` for the tasks that send my own video to the interface: the id
    /// changes on every reconnection and they outlive it.
    id_vivo: std::sync::Arc<std::sync::Mutex<String>>,
    meu_uid: Option<String>,
    meu_nome: String,
    pessoas: BTreeMap<String, Pessoa>,
    pares: HashMap<String, Par>,
    telas_anunciadas: HashSet<String>,
    /// Owners whose screen this person clicked to watch. Other screens only
    /// get their first frame converted (the tile needs it), not every frame.
    no_wordle: bool,
    no_xadrez: bool,
    telas_assistidas: std::sync::Arc<std::sync::Mutex<HashSet<String>>>,
    na_chamada: bool,
    mudo: bool,
    surdo: bool,
    /// App-wide playout gain for voices and streams (1.0 = 100%, up to 2.0).
    volume_saida: f32,
    mic: Option<RtcAudioTrack>,
    /// Messages sent and not confirmed yet, oldest first.
    sem_resposta: Vec<Value>,
    n_ajudante: u64,
    falhas_do_ajudante: u8,
    id_voz: String,
    id_tela: String,
    id_camera: String,
    tela: Option<Tela>,
    geracao_tela: u64,
    geracao_camera: u64,
    /// Capture request waiting for the person to pick (number and when).
    tela_pedida: Option<(u64, std::time::Instant)>,
    camera: Option<Camera>,
    previa: Option<Previa>,
    ptt_ativo: bool,
    ptt_segurando: bool,
    monitor_mic_local: Option<tokio::task::JoinHandle<()>>,
    meu_falando: bool,
    /// Quadros que a captura de tela entregou na amostra anterior (e quando).
    quadros_tela_antes: Option<(u64, std::time::Instant)>,
    falando_no_mudo: bool,
    ciclos_sem_mic: u32,
    /// `escuta::sozinho`, while WebRTC keeps the microphone closed.
    mic_sozinho: tokio::task::JoinSet<()>,
    inicio_fala_mudo: Option<tokio::time::Instant>,
    ultimo_som_mudo: Option<tokio::time::Instant>,
    detector_eco: crate::eco::DetectorEco,
    mudo_forcado: bool,
    sou_dono: bool,
}

fn aleatorio() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{:x}", (n as u64) ^ ((std::process::id() as u64) << 32))
}

/// Roda a sala até o servidor cair ou a interface largar o canal. É o corpo
/// da `Subscription` da tela de sala.
pub async fn roda(entrada: Entrada, mut saida: iced::futures::channel::mpsc::Sender<Evento>) {
    use iced::futures::SinkExt as _;
    if let Err(e) = roda_interno(entrada, saida.clone()).await {
        let _ = saida.send(Evento::Caiu(format!("{e:#}"))).await;
    }
}

/// Silence that means the connection is dead: the server pings every 25 s.
/// After a suspend or a Wi-Fi change the socket stays open and nothing arrives.
pub(crate) const PRAZO_DE_SILENCIO: Duration = Duration::from_secs(60);
pub(crate) const PRAZO_DE_CONEXAO: Duration = Duration::from_secs(10);

async fn conecta_ws(
    entrada: &Entrada,
    tx_interno: mpsc::UnboundedSender<Interno>,
) -> Result<(mpsc::UnboundedSender<Value>, Tarefas)> {
    use iced::futures::SinkExt as _;

    let mut pedido = entrada.servidor.url_ws().into_client_request()?;
    pedido.headers_mut().insert(
        "Cookie",
        format!("session={}", entrada.token)
            .parse()
            .context("token inválido")?,
    );
    let (ws, _) = tokio::time::timeout(PRAZO_DE_CONEXAO, tokio_tungstenite::connect_async(pedido))
        .await
        .context("o servidor não respondeu")?
        .context("não consegui conectar na sala")?;
    let (mut ws_tx, mut ws_rx) = ws.split();

    let (tx_ws, mut rx_ws) = mpsc::unbounded_channel::<Value>();
    let mut tarefas = Tarefas(Vec::new());

    tarefas.0.push(tokio::spawn(async move {
        while let Some(v) = rx_ws.recv().await {
            if ws_tx
                .send(Message::Text(v.to_string().into()))
                .await
                .is_err()
            {
                break;
            }
        }
        let _ = ws_tx.close().await;
    }));

    {
        let tx = tx_interno.clone();
        tarefas.0.push(tokio::spawn(async move {
            let motivo = loop {
                let Ok(chegou) = tokio::time::timeout(PRAZO_DE_SILENCIO, ws_rx.next()).await else {
                    break "o servidor parou de responder".to_string();
                };
                match chegou {
                    Some(Ok(Message::Text(t))) => {
                        if let Ok(v) = serde_json::from_str::<Value>(&t) {
                            let _ = tx.send(Interno::Servidor(v));
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        break "o servidor fechou a conexão".to_string();
                    }
                    Some(Err(e)) => break format!("conexão perdida: {e}"),
                    _ => {}
                }
            };
            let _ = tx.send(Interno::Caiu(motivo));
        }));
    }

    Ok((tx_ws, tarefas))
}

/// Connects and joins, trying again until it works. `saida` gets one notice if
/// it does not work at first.
async fn conecta_e_entra(
    entrada: &Entrada,
    tx: &mpsc::UnboundedSender<Interno>,
    espectador: bool,
    // The id before a reconnection, so the server drops the old connection.
    antes: Option<&str>,
    saida: &mut iced::futures::channel::mpsc::Sender<Evento>,
) -> (mpsc::UnboundedSender<Value>, Tarefas) {
    use iced::futures::SinkExt as _;
    let mut espera = Duration::from_millis(500);
    let mut avisou = false;
    loop {
        match conecta_ws(entrada, tx.clone()).await {
            Ok((ws, tarefas)) => {
                let _ = ws.send(json!({
                    "type": "join",
                    "conversa": entrada.sala,
                    "espectador": espectador,
                    "antes": antes,
                }));
                if avisou {
                    let _ = saida.send(Evento::Reconectado).await;
                }
                return (ws, tarefas);
            }
            Err(e) => {
                log::warn!("[conexao] tentativa falhou ({e:#}); tentando novamente");
                if !std::mem::replace(&mut avisou, true) {
                    let aviso = "Sem conexão com o servidor. Tentando de novo…";
                    let _ = saida.send(Evento::Aviso(aviso.into())).await;
                }
            }
        }
        tokio::time::sleep(espera).await;
        espera = (espera * 2).min(Duration::from_secs(5));
    }
}

async fn roda_interno(
    entrada: Entrada,
    mut saida: iced::futures::channel::mpsc::Sender<Evento>,
) -> Result<()> {
    use iced::futures::SinkExt as _;

    let (tx, mut rx) = mpsc::unbounded_channel::<Interno>();
    let (tx_ui, mut rx_ui) = mpsc::unbounded_channel::<Comando>();
    saida.send(Evento::Pronta(tx_ui)).await?;

    let mut _tarefas_ui = Tarefas(Vec::new());
    {
        let tx = tx.clone();
        _tarefas_ui.0.push(tokio::spawn(async move {
            while let Some(c) = rx_ui.recv().await {
                if tx.send(Interno::Ui(c)).is_err() {
                    break;
                }
            }
        }));
    }
    {
        let tx = tx.clone();
        _tarefas_ui.0.push(tokio::spawn(async move {
            let mut intervalo = tokio::time::interval(std::time::Duration::from_millis(100));
            loop {
                intervalo.tick().await;
                if tx.send(Interno::CicloEco).is_err() {
                    break;
                }
            }
        }));
    }
    {
        let tx = tx.clone();
        _tarefas_ui.0.push(tokio::spawn(async move {
            let mut intervalo = tokio::time::interval(std::time::Duration::from_millis(3000));
            loop {
                intervalo.tick().await;
                if tx.send(Interno::CicloQualidade).is_err() {
                    break;
                }
            }
        }));
    }

    let ((tx_ws, mut tarefas_ws), ice) = tokio::join!(
        conecta_e_entra(&entrada, &tx, true, None, &mut saida),
        busca_ice(&entrada)
    );
    let mut rtc = RtcConfiguration::default();
    rtc.ice_servers = ice.unwrap_or_else(so_stun);

    let mut ator = Ator {
        saida,
        ws: tx_ws,
        tx: tx.clone(),
        fabrica: PeerConnectionFactory::default(),
        rtc,
        meu_id: String::new(),
        id_vivo: Default::default(),
        meu_uid: None,
        meu_nome: entrada.nome.clone(),
        pessoas: BTreeMap::new(),
        pares: HashMap::new(),
        telas_anunciadas: HashSet::new(),
        no_wordle: false,
        no_xadrez: false,
        telas_assistidas: Default::default(),
        na_chamada: false,
        mudo: false,
        surdo: false,
        volume_saida: crate::prefs_conversas::PrefsConversas::carrega().volume_saida(),
        mic: None,
        sem_resposta: Vec::new(),
        n_ajudante: 0,
        falhas_do_ajudante: 0,
        id_voz: format!("linchat-voz-{}", aleatorio()),
        // Old name on purpose: 0.3.x finds the screen by this prefix.
        id_tela: format!("lincast-tela-{}", aleatorio()),
        id_camera: format!("linchat-cam-{}", aleatorio()),
        tela: None,
        geracao_tela: 0,
        geracao_camera: 0,
        tela_pedida: None,
        camera: None,
        previa: None,
        ptt_ativo: false,
        ptt_segurando: false,
        monitor_mic_local: None,
        meu_falando: false,
        quadros_tela_antes: None,
        falando_no_mudo: false,
        ciclos_sem_mic: 0,
        mic_sozinho: Default::default(),
        inicio_fala_mudo: None,
        ultimo_som_mudo: None,
        detector_eco: crate::eco::DetectorEco::new(),
        mudo_forcado: false,
        sou_dono: false,
    };

    let _ = ator.fabrica.acquire_platform_adm();
    let cfg_audio = crate::dispositivos::aplica_escolhidos(&ator.fabrica);
    crate::ruido::define_supressao(cfg_audio.supressao_ruido);

    while let Some(ev) = rx.recv().await {
        if let Interno::Caiu(motivo) = ev {
            ator.limpa_pares();
            ator.emite(Evento::Aviso(format!(
                "Conexão perdida ({motivo}). Reconectando…"
            )))
            .await;
            tarefas_ws.aborta_todas();

            tokio::time::sleep(Duration::from_millis(500)).await;
            let (ws, tarefas) = {
                let antes = ator.meu_id.clone();
                conecta_e_entra(
                    &entrada,
                    &tx,
                    !ator.na_chamada,
                    Some(&antes),
                    &mut ator.saida,
                )
                .await
            };
            ator.ws = ws;
            tarefas_ws.substitui(tarefas);
            // The relay credential expires.
            if let Some(ice) = busca_ice(&entrada).await {
                ator.rtc.ice_servers = ice;
            }
            ator.emite(Evento::Reconectado).await;
            continue;
        }

        if let Err(e) = ator.trata(ev).await {
            let texto = format!("{e:#}");
            if let Some(m) = texto.strip_prefix("RECUSADA:") {
                ator.encerra_midia();
                ator.emite(Evento::Recusada(m.to_string())).await;
                return Ok(());
            }
            log::warn!("{texto}");
        }
    }
    ator.fabrica.release_platform_adm();
    Ok(())
}

struct Tarefas(Vec<tokio::task::JoinHandle<()>>);

impl Drop for Tarefas {
    fn drop(&mut self) {
        for t in &self.0 {
            t.abort();
        }
    }
}

impl Tarefas {
    fn aborta_todas(&mut self) {
        for t in self.0.drain(..) {
            t.abort();
        }
    }

    fn substitui(&mut self, mut novas: Tarefas) {
        self.aborta_todas();
        self.0.append(&mut novas.0);
    }
}

/// The server's STUN/TURN list; `None` if it could not be read.
async fn busca_ice(entrada: &Entrada) -> Option<Vec<IceServer>> {
    let url = entrada.servidor.url("/api/ice-config");
    let sessao = format!("session={}", entrada.token);
    let lido = tokio::task::spawn_blocking(move || -> Result<Vec<IceServer>> {
        let v: Value = crate::api::agente()
            .get(&url)
            .header("Cookie", sessao)
            .call()?
            .body_mut()
            .read_json()?;
        let mut lista = Vec::new();
        for s in v["iceServers"].as_array().context("sem iceServers")? {
            let urls = match &s["urls"] {
                Value::String(u) => vec![u.clone()],
                Value::Array(a) => a
                    .iter()
                    .filter_map(|u| u.as_str().map(String::from))
                    .collect(),
                _ => continue,
            };
            lista.push(IceServer {
                urls,
                username: s["username"].as_str().unwrap_or("").into(),
                password: s["credential"].as_str().unwrap_or("").into(),
            });
        }
        Ok(lista)
    })
    .await;
    match lido {
        Ok(Ok(l)) if !l.is_empty() => Some(l),
        outro => {
            log::warn!("[ice] não consegui ler os servidores ({outro:?}); usando só STUN público");
            None
        }
    }
}

fn so_stun() -> Vec<IceServer> {
    vec![IceServer {
        urls: vec!["stun:stun.l.google.com:19302".into()],
        username: String::new(),
        password: String::new(),
    }]
}

/// Resumo de uma SDP pro log: `mid:direção` de cada linha de mídia.
fn resumo_sdp(sdp: &str) -> String {
    let mut out = Vec::new();
    let mut mid = String::from("?");
    for l in sdp.lines() {
        if let Some(m) = l.strip_prefix("a=mid:") {
            mid = m.trim().to_string();
        }
        for d in ["sendrecv", "sendonly", "recvonly", "inactive"] {
            if l.trim() == format!("a={d}") {
                out.push(format!("{mid}:{d}"));
            }
        }
    }
    out.join(" ")
}

pub(crate) fn mensagem_de(v: &Value) -> Option<Mensagem> {
    if let Some(tipo) = v["sys"].as_str() {
        let texto = v["texto"].as_str().unwrap_or("").to_string();
        if texto.is_empty() {
            return None;
        }
        return Some(Mensagem {
            id: v["id"].as_str().unwrap_or("").to_string(),
            autor: String::new(),
            uid: None,
            texto,
            ts: v["ts"].as_i64().or_else(|| v["hora"].as_i64()).unwrap_or(0),
            editada_em: None,
            imagem: None,
            gif: None,
            resposta_a: None,
            reacoes: std::collections::HashMap::new(),
            mencoes: Vec::new(),
            mencoes_uids: Vec::new(),
            sussurro: false,
            sussurro_para: Vec::new(),
            enquete: None,
            votos: std::collections::HashMap::new(),
            sistema: Some(tipo.to_string()),
            extra: MensagemExtra {
                encaminhada_de: None,
                app: None,
                wordle_numero: None,
                wordle_dia: None,
                xadrez: None,
                arquivo: None,
                alvo: v["alvo"].as_str().map(String::from),
                quem: v["quem"].as_str().map(String::from),
                duracao: v["duracao"].as_str().map(String::from),
                perdeu: v["perdeu"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            },
        });
    }
    let texto = v["text"].as_str().unwrap_or("").to_string();
    let imagem = v["image"]["data"]
        .as_str()
        .and_then(|d| base64::engine::general_purpose::STANDARD.decode(d).ok());
    let gif = v["gif"].as_str().map(String::from);
    let enquete = v["enquete"].as_object().and_then(|obj| {
        let pergunta = obj.get("pergunta")?.as_str()?.to_string();
        let opcoes = obj
            .get("opcoes")?
            .as_array()?
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect::<Vec<_>>();
        if pergunta.is_empty() || opcoes.len() < 2 {
            None
        } else {
            Some(Enquete {
                pergunta,
                opcoes,
                ate: obj.get("ate").and_then(serde_json::Value::as_i64),
            })
        }
    });
    let app = v["app"].as_str().map(String::from);
    let arquivo = v["arquivo"]["id"].is_string();
    if texto.is_empty()
        && imagem.is_none()
        && gif.is_none()
        && enquete.is_none()
        && app.is_none()
        && !arquivo
    {
        return None;
    }
    Some(Mensagem {
        id: v["id"].as_str().unwrap_or("").to_string(),
        autor: v["name"].as_str().unwrap_or("?").to_string(),
        uid: v["uid"].as_str().map(String::from),
        texto,
        ts: v["ts"].as_i64().unwrap_or(0),
        editada_em: v["editedAt"].as_i64(),
        imagem,
        gif,
        resposta_a: v["replyTo"]["id"]
            .as_str()
            .map(|id| RespostaA {
                id: id.to_string(),
                autor: v["replyTo"]["name"].as_str().unwrap_or("?").to_string(),
                texto: v["replyTo"]["text"].as_str().unwrap_or("").to_string(),
            })
            .or_else(|| {
                v["replyTo"]["name"].as_str().map(|n| RespostaA {
                    id: String::new(),
                    autor: n.to_string(),
                    texto: v["replyTo"]["text"].as_str().unwrap_or("").to_string(),
                })
            }),
        reacoes: v["reactions"]
            .as_object()
            .map(|obj| {
                obj.iter()
                    .map(|(k, v)| {
                        let quem = v
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|x| x.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default();
                        (k.clone(), quem)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        mencoes: v["mentions"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        mencoes_uids: v["mentionUids"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        sussurro: v["sussurro"].as_bool().unwrap_or(false),
        sussurro_para: v["sussurroPara"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        enquete,
        votos: v["votos"]
            .as_object()
            .map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| v.as_u64().map(|idx| (k.clone(), idx as usize)))
                    .collect()
            })
            .unwrap_or_default(),
        sistema: None,
        extra: MensagemExtra {
            encaminhada_de: v["fwd"]["nome"].as_str().map(String::from),
            app,
            wordle_numero: v["wordle"]["numero"].as_i64(),
            wordle_dia: v["wordle"]["dia"]
                .as_str()
                .map(String::from)
                .or_else(|| v["wordle"]["dia"].as_i64().map(|n| n.to_string())),
            xadrez: v["xadrez"]["id"].as_str().map(|id| {
                if let Ok(p) = serde_json::from_value(v["xadrez"].clone()) {
                    crate::ui::xadrez::guarda(p);
                }
                id.to_string()
            }),
            quem: v["wordle"]["por"]["name"].as_str().map(String::from),
            arquivo: v["arquivo"]["id"].as_str().map(|id| ArquivoMsg {
                id: id.to_string(),
                nome: v["arquivo"]["nome"]
                    .as_str()
                    .unwrap_or("arquivo")
                    .to_string(),
                tam: v["arquivo"]["tam"].as_u64().unwrap_or(0),
            }),
            ..Default::default()
        },
    })
}

impl Drop for Ator {
    // Mesmo motivo das `Tarefas`: sair da sala pela interface não passa por
    // nenhum comando, o ator simplesmente deixa de existir. Conexões, captura
    // de tela e o microfone têm que ser soltos aqui.
    fn drop(&mut self) {
        self.encerra_midia();
    }
}

impl Ator {
    async fn emite(&mut self, ev: Evento) {
        use iced::futures::SinkExt as _;
        let _ = self.saida.send(ev).await;
    }

    fn envia(&self, v: Value) {
        let _ = self.ws.send(v);
    }

    /// The server answered the message `nonce` (it has it, or refused it).
    async fn respondida(&mut self, nonce: &Value) {
        self.sem_resposta.retain(|v| v["nonce"] != *nonce);
        if let Some(n) = nonce.as_str() {
            self.emite(Evento::Enviada(n.into())).await;
        }
    }

    /// A message kept until the server says it has it: written to a connection
    /// that is already dead (Wi-Fi gone), it would be lost in silence.
    fn envia_confirmada(&mut self, v: Value) {
        self.sem_resposta.push(v.clone());
        self.envia(v);
    }

    /// Applies the person's voice/stream volume times the app output volume to
    /// their received tracks. 0 disables the track; above that the gain goes to
    /// the libwebrtc playout (`set_volume`, which accepts up to 10×).
    fn aplica_volume(&self, id: &str) {
        let (Some(p), Some(par)) = (self.pessoas.get(id), self.pares.get(id)) else {
            return;
        };
        // Like the picture, the stream's sound is only for who watches it.
        let assiste = self.telas_assistidas.lock().unwrap().contains(id);
        let tela = if assiste { p.volume_tela } else { 0.0 };
        for (trilhas, vol) in [(&par.trilhas_voz, p.volume), (&par.trilhas_tela, tela)] {
            let ganho = (vol * self.volume_saida) as f64;
            for trilha in trilhas {
                trilha.set_enabled(ganho > 0.0);
                if ganho > 0.0 {
                    trilha.set_volume(ganho);
                }
            }
        }
    }

    async fn publica_pessoas(&mut self) {
        let lista: Vec<Pessoa> = self.pessoas.values().cloned().collect();
        self.emite(Evento::Pessoas(lista)).await;
    }

    async fn publica_meu_estado(&mut self) {
        let ev = Evento::MeuEstado {
            na_chamada: self.na_chamada,
            // Surdo implica mudo: a interface nunca mostra o microfone aberto
            // com o fone desligado.
            mudo: self.mudo || self.surdo,
            surdo: self.surdo,
            apresentando: self.tela.is_some(),
            com_camera: self.camera.is_some(),
            mudo_forcado: self.mudo_forcado,
        };
        if let Some(eu) = self.pessoas.get_mut(&self.meu_id) {
            eu.espectador = !self.na_chamada;
            eu.mudo = self.mudo || self.surdo;
            eu.surdo = self.surdo;
            eu.apresentando = self.tela.is_some();
            eu.com_camera = self.camera.is_some();
            eu.mudo_forcado = self.mudo_forcado;
            eu.dono = self.sou_dono;
        }
        self.emite(ev).await;
        self.publica_pessoas().await;
    }

    fn limpa_pares(&mut self) {
        self.detector_eco.limpar();
        for (_, p) in self.pares.drain() {
            p.pc.close();
        }
        for pessoa in self.pessoas.values_mut() {
            pessoa.conexao = None;
        }
    }

    fn encerra_midia(&mut self) {
        self.tela_pedida = None;
        let _ = self.cancela_previa_camera();
        for (_, p) in self.pares.drain() {
            p.pc.close();
        }
        if let Some(c) = self.camera.take() {
            c.captura.para();
        }
        if let Some(t) = self.tela.take() {
            t.captura.para();
        }
        if self.mic.take().is_some() {
            self.fabrica.release_platform_adm();
        }
        if let Some(h) = self.monitor_mic_local.take() {
            h.abort();
        }
    }

    async fn trata(&mut self, ev: Interno) -> Result<()> {
        match ev {
            Interno::Servidor(msg) => self.mensagem(msg).await,
            Interno::Ui(c) => self.comando(c).await,
            Interno::Negociar(id) => self.oferece(&id).await,
            Interno::Candidato(id, c) => {
                self.envia(json!({
                    "type": "ice-candidate", "to": id,
                    "candidate": { "candidate": c.candidate(), "sdpMid": c.sdp_mid(), "sdpMLineIndex": c.sdp_mline_index() }
                }));
                Ok(())
            }
            Interno::Estado(id, estado) => {
                log::info!("[{id}] conexão: {estado:?}");
                if estado == PeerConnectionState::Failed
                    && let Some(p) = self.pares.get(&id)
                {
                    p.pc.restart_ice();
                }
                if let Some(p) = self.pessoas.get_mut(&id) {
                    p.conexao = Some(estado);
                }
                self.publica_pessoas().await;
                Ok(())
            }
            Interno::Trilha(id, t) => {
                self.trilha_remota(&id, t);
                Ok(())
            }
            Interno::Falando(id, falando) => {
                if let Some(p) = self.pessoas.get_mut(&id)
                    && p.falando != falando
                {
                    p.falando = falando;
                    self.emite(Evento::Falando { id, falando }).await;
                }
                Ok(())
            }
            Interno::NivelMicLocal(nivel) => {
                let mic_ativo = self.mic_aberto();
                if mic_ativo {
                    if self.falando_no_mudo {
                        self.falando_no_mudo = false;
                        self.inicio_fala_mudo = None;
                        self.ultimo_som_mudo = None;
                        self.emite(Evento::FalandoNoMudo(false)).await;
                    }
                    let falando = nivel > 12.0;
                    if falando != self.meu_falando {
                        self.meu_falando = falando;
                        if let Some(eu) = self.pessoas.get_mut(&self.meu_id) {
                            eu.falando = falando;
                        }
                        self.emite(Evento::Falando {
                            id: self.meu_id.clone(),
                            falando,
                        })
                        .await;
                    }
                } else {
                    if self.meu_falando {
                        self.meu_falando = false;
                        if let Some(eu) = self.pessoas.get_mut(&self.meu_id) {
                            eu.falando = false;
                        }
                        self.emite(Evento::Falando {
                            id: self.meu_id.clone(),
                            falando: false,
                        })
                        .await;
                    }
                    // Not cancelled here: through speakers it may be their voice.
                    let eu = &self.meu_id;
                    let alguem_fala = self.pessoas.iter().any(|(id, p)| id != eu && p.falando);
                    if nivel > 12.0 && !alguem_fala {
                        if self.inicio_fala_mudo.is_none() {
                            self.inicio_fala_mudo = Some(tokio::time::Instant::now());
                        }
                        self.ultimo_som_mudo = Some(tokio::time::Instant::now());
                        if let Some(inicio) = self.inicio_fala_mudo
                            && inicio.elapsed() >= std::time::Duration::from_millis(1200)
                            && !self.falando_no_mudo
                        {
                            self.falando_no_mudo = true;
                            self.emite(Evento::FalandoNoMudo(true)).await;
                        }
                    } else if let Some(ult) = self.ultimo_som_mudo
                        && ult.elapsed() >= std::time::Duration::from_millis(600)
                    {
                        self.inicio_fala_mudo = None;
                        self.ultimo_som_mudo = None;
                        if self.falando_no_mudo {
                            self.falando_no_mudo = false;
                            self.emite(Evento::FalandoNoMudo(false)).await;
                        }
                    }
                }
                if mic_ativo {
                    self.detector_eco.registra_meu_nivel(nivel);
                } else {
                    self.detector_eco.registra_meu_nivel(0.0);
                }
                Ok(())
            }
            Interno::NivelRemoto(id, nivel) => {
                self.detector_eco.registra_nivel_peer(&id, nivel);
                Ok(())
            }
            Interno::CicloEco => {
                let avisos = self.detector_eco.verificar_eco();
                for id in avisos {
                    log::info!("[eco] detectado eco de {id}; enviando echo-warning");
                    self.envia(json!({ "type": "echo-warning", "to": id }));
                }
                Ok(())
            }
            Interno::CicloQualidade => {
                // The sound server restarted: the call was silent, both ways.
                if self.na_chamada && self.fabrica.revive_platform_adm() {
                    log::warn!("[audio] o som do sistema voltou");
                    crate::dispositivos::aplica_escolhidos(&self.fabrica);
                }
                self.processa_qualidade_e_bitrate().await;
                Ok(())
            }
            Interno::CicloMic => {
                self.mede_mic_local();
                Ok(())
            }
            Interno::TelaAcabou(n) => {
                if self.tela.as_ref().is_some_and(|t| t.geracao == n) {
                    log::info!("[tela] a captura terminou por fora; parando a transmissão");
                    self.para_tela().await;
                }
                Ok(())
            }
            Interno::CameraAcabou(n) => {
                if self.camera.as_ref().is_some_and(|c| c.geracao == n) {
                    self.para_camera().await;
                    self.emite(Evento::Aviso("A câmera foi desconectada.".into()))
                        .await;
                }
                Ok(())
            }
            Interno::TelaPronta(n, pedido, captura) => {
                self.tela_escolhida(n, pedido, captura).await;
                Ok(())
            }
            Interno::AjudanteParou(n) => {
                self.ajudante_parou(n).await;
                Ok(())
            }
            Interno::Caiu(_) => Ok(()),
        }
    }

    // --- comandos da interface ---------------------------------------------

    async fn comando(&mut self, c: Comando) -> Result<()> {
        match c {
            Comando::Chat {
                nonce,
                texto,
                imagem,
                gif,
                resposta_a,
                para,
                enquete,
            } => {
                let texto = texto.trim().to_string();
                if !texto.is_empty() || imagem.is_some() || gif.is_some() || enquete.is_some() {
                    let mut payload = json!({ "type": "chat", "text": texto });
                    if let Some(img) = imagem {
                        payload["image"] = json!({
                            "mime": img.mime,
                            "data": img.data,
                        });
                    }
                    if let Some(g) = gif {
                        payload["gif"] = json!(g);
                    }
                    if let Some(r) = resposta_a {
                        payload["replyTo"] = json!({
                            "id": r.id,
                            "name": r.autor,
                            "text": r.texto,
                        });
                    }
                    let para_alguem = para.is_some();
                    if let Some(p) = para {
                        payload["para"] = json!(p);
                    }
                    if let Some(enq) = enquete {
                        payload["enquete"] = json!({
                            "pergunta": enq.pergunta,
                            "opcoes": enq.opcoes,
                            "horas": enq
                                .ate
                                .map(|a| ((a - agora_ms()) as f64 / 3_600_000.0).round()),
                        });
                    }
                    // A whisper names connections, which change on reconnect.
                    if para_alguem {
                        self.envia(payload);
                    } else {
                        payload["nonce"] = json!(nonce);
                        self.envia_confirmada(payload);
                    }
                }
            }
            Comando::VotarEnquete { id, opcao } => {
                let id = id.trim().to_string();
                if !id.is_empty() {
                    self.envia(json!({
                        "type": "voto",
                        "id": id,
                        "opcao": opcao,
                    }));
                }
            }
            Comando::EditaChat { id, texto } => {
                let texto = texto.trim().to_string();
                let id = id.trim().to_string();
                if !id.is_empty() && !texto.is_empty() {
                    self.envia(json!({
                        "type": "chat-edit",
                        "id": id,
                        "text": texto,
                    }));
                }
            }
            Comando::ApagaChat { id } => {
                let id = id.trim().to_string();
                if !id.is_empty() {
                    self.envia(json!({
                        "type": "chat-delete",
                        "id": id,
                    }));
                }
            }
            Comando::ReagirChat { id, emoji } => {
                let id = id.trim().to_string();
                let emoji = emoji.trim().to_string();
                if !id.is_empty() && !emoji.is_empty() {
                    self.envia(json!({
                        "type": "chat-react",
                        "id": id,
                        "emoji": emoji,
                    }));
                }
            }
            Comando::FixarChat(id, fixa) => {
                self.envia(json!({ "type": "chat-pin", "id": id, "fixa": fixa }));
            }
            Comando::Digitando(d) => {
                self.envia(json!({
                    "type": "typing",
                    "typing": d,
                }));
            }
            Comando::AtualizaPerfilSala {
                cor,
                cor_nome,
                efeito_nome,
            } => {
                self.envia(json!({
                    "type": "profile",
                    "color": cor,
                    "nameColor": cor_nome,
                    "nameEffect": efeito_nome,
                }));
                if let Some(me) = self.pessoas.get_mut(&self.meu_id) {
                    me.cor = cor;
                    me.cor_nome = cor_nome;
                    me.efeito_nome = efeito_nome;
                }
                self.publica_pessoas().await;
            }
            Comando::TrocarStatus(status) => {
                self.envia(json!({
                    "type": "status-state",
                    "status": status,
                }));
                if let Some(me) = self.pessoas.get_mut(&self.meu_id) {
                    me.status = Some(status);
                }
                self.publica_pessoas().await;
            }
            Comando::TrocarAtividade(atv) => {
                self.envia(json!({
                    "type": "activity-state",
                    "atividade": atv,
                }));
                if let Some(me) = self.pessoas.get_mut(&self.meu_id) {
                    me.atividade = atv;
                }
                self.publica_pessoas().await;
            }
            Comando::EnviarReacao(emoji) => {
                self.envia(json!({
                    "type": "reacao",
                    "emoji": emoji,
                }));
            }
            Comando::NoWordle(ativo) => {
                self.no_wordle = ativo;
                self.envia(json!({ "type": "wordle-state", "active": ativo }));
            }
            Comando::NoXadrez(ativo) => {
                self.no_xadrez = ativo;
                self.envia(json!({ "type": "xadrez-state", "active": ativo }));
            }
            Comando::Assistindo(dono, ativo) => {
                let mut assistidas = self.telas_assistidas.lock().unwrap();
                if ativo {
                    assistidas.insert(dono.clone());
                } else {
                    assistidas.remove(&dono);
                }
                drop(assistidas);
                self.aplica_volume(&dono);
                self.envia(json!({
                    "type": "assistindo",
                    "to": dono,
                    "ativo": ativo,
                }));
            }
            Comando::Cutucar(id) => {
                self.envia(json!({
                    "type": "cutucada",
                    "to": id,
                }));
            }
            Comando::EnviarSom(id, vol) => {
                self.envia(json!({
                    "type": "som",
                    "id": id,
                    "vol": vol,
                }));
            }
            Comando::EnviarTraco(traco) => {
                self.envia(json!({
                    "type": "quadro",
                    "traco": traco,
                }));
            }
            Comando::LimparQuadro => {
                self.envia(json!({
                    "type": "quadro-limpar",
                }));
            }
            Comando::CriarRoleta { nome, opcoes } => {
                self.envia(json!({
                    "type": "roleta-criar",
                    "roleta": { "nome": nome, "opcoes": opcoes },
                }));
            }
            Comando::EditarRoleta { id, nome, opcoes } => {
                self.envia(json!({
                    "type": "roleta-editar",
                    "id": id,
                    "roleta": { "nome": nome, "opcoes": opcoes },
                }));
            }
            Comando::ApagarRoleta(id) => {
                self.envia(json!({
                    "type": "roleta-apagar",
                    "id": id,
                }));
            }
            Comando::GirarRoleta(id) => {
                self.envia(json!({
                    "type": "roleta-girar",
                    "id": id,
                }));
            }
            Comando::EntrarNaChamada => self.entra_na_chamada().await?,
            Comando::SairDaChamada => self.sai_da_chamada().await,
            Comando::Mudo(m) => {
                if self.mudo_forcado && !m {
                    log::warn!("Tentativa de desmutar bloqueada por force-mute do dono");
                    return Ok(());
                }
                self.mudo = m;
                // Abrir o microfone com o fone desligado religa o fone (como no
                // Discord): não existe microfone aberto em quem está surdo.
                if !m && self.surdo {
                    self.surdo = false;
                    self.fabrica.set_adm_playout_enabled(true);
                    self.envia(json!({ "type": "deafen-state", "deafened": false }));
                }
                self.aplica_mic();
                if !self.surdo {
                    self.envia(json!({ "type": "mic-state", "muted": m }));
                }
                self.publica_meu_estado().await;
            }
            Comando::Surdo(s) => {
                self.surdo = s;
                // Ensurdecer cala o que chega (playout do ADM) e, como no
                // Discord e na v1, o microfone junto.
                self.fabrica.set_adm_playout_enabled(!s);
                self.aplica_mic();
                self.envia(json!({ "type": "deafen-state", "deafened": s }));
                self.envia(
                    json!({ "type": "mic-state", "muted": s || self.mudo, "viaDeafen": true }),
                );
                self.publica_meu_estado().await;
            }
            Comando::CompartilharTela {
                apps,
                perfil,
                auto_bitrate,
            } => {
                if self.tela.is_none() && self.na_chamada {
                    self.pede_captura(PedidoTela {
                        apps,
                        perfil,
                        auto_bitrate,
                    });
                }
            }
            Comando::PararTela => self.para_tela().await,
            Comando::AjustaTela {
                apps,
                perfil,
                auto_bitrate,
            } => self.ajusta_tela(apps, perfil, auto_bitrate).await,
            Comando::PreviaCamera(opt_idx) => self.inicia_previa_camera(opt_idx),
            Comando::CancelaPreviaCamera => {
                let _ = self.cancela_previa_camera();
            }
            Comando::IniciarCamera { indice } => {
                if let Err(e) = self.inicia_camera(indice).await {
                    log::warn!("{e:#}");
                    self.emite(Evento::Aviso(format!("{e:#}"))).await;
                }
            }
            Comando::PararCamera => self.para_camera().await,
            Comando::VolumeSaida(v) => {
                self.volume_saida = v.clamp(0.0, 2.0);
                let ids: Vec<String> = self.pares.keys().cloned().collect();
                for id in ids {
                    self.aplica_volume(&id);
                }
            }
            Comando::AjustaVolume {
                id,
                volume,
                de_tela,
            } => {
                let volume = volume.clamp(0.0, volumes::MAXIMO);
                if let Some(p) = self.pessoas.get_mut(&id) {
                    if de_tela {
                        p.volume_tela = volume;
                    } else {
                        p.volume = volume;
                    }
                    volumes::salvar(p.uid.as_deref(), &p.nome, de_tela, volume);
                }
                self.aplica_volume(&id);
                self.publica_pessoas().await;
            }
            Comando::AlternaMute { id, de_tela } => {
                if let Some(p) = self.pessoas.get_mut(&id) {
                    let (vol, anterior) = if de_tela {
                        (&mut p.volume_tela, &mut p.volume_tela_anterior)
                    } else {
                        (&mut p.volume, &mut p.volume_anterior)
                    };
                    if *vol > 0.0 {
                        *anterior = Some(*vol);
                        *vol = 0.0;
                    } else {
                        *vol = anterior.unwrap_or(1.0).max(0.05);
                    }
                    let vol = *vol;
                    volumes::salvar(p.uid.as_deref(), &p.nome, de_tela, vol);
                }
                self.aplica_volume(&id);
                self.publica_pessoas().await;
            }
            Comando::PttConfigurado { ativo } => {
                self.ptt_ativo = ativo;
                self.aplica_mic();
                self.publica_meu_estado().await;
            }
            Comando::PttTransmitindo(segurando) => {
                if self.ptt_segurando != segurando {
                    self.ptt_segurando = segurando;
                    self.aplica_mic();
                    self.emite(Evento::PttTransmitindo(segurando)).await;
                }
            }
            Comando::AtualizaDispositivosAudio => {
                let (entradas, saidas) = crate::dispositivos::lista_dispositivos(&self.fabrica);
                self.emite(Evento::DispositivosAudio { entradas, saidas })
                    .await;
            }
            Comando::SelecionaDispositivoGravacao(guid) => {
                let _ = crate::dispositivos::aplica_dispositivo_gravacao(&self.fabrica, &guid);
                // Opens again with the new choice.
                self.mic_sozinho = Default::default();
                let mut cfg = crate::dispositivos::carrega_config();
                cfg.entrada_guid = Some(guid.clone());
                let (entradas, _) = crate::dispositivos::lista_dispositivos(&self.fabrica);
                if let Some(d) = entradas.iter().find(|d| d.guid == guid) {
                    cfg.entrada_nome = Some(d.nome.clone());
                }
                crate::dispositivos::salva_config(&cfg);
            }
            Comando::DefineSupressaoRuido(ligada) => {
                let mut cfg = crate::dispositivos::carrega_config();
                cfg.supressao_ruido = ligada;
                crate::dispositivos::salva_config(&cfg);
                crate::ruido::define_supressao(ligada);
            }
            Comando::SelecionaDispositivoReproducao(guid) => {
                let _ = crate::dispositivos::aplica_dispositivo_reproducao(&self.fabrica, &guid);
                let mut cfg = crate::dispositivos::carrega_config();
                cfg.saida_guid = Some(guid.clone());
                let (_, saidas) = crate::dispositivos::lista_dispositivos(&self.fabrica);
                if let Some(d) = saidas.iter().find(|d| d.guid == guid) {
                    cfg.saida_nome = Some(d.nome.clone());
                }
                crate::dispositivos::salva_config(&cfg);
            }
        }
        Ok(())
    }

    fn aplica_mic(&self) {
        if let Some(m) = &self.mic {
            m.set_enabled(self.mic_aberto());
        }
    }

    fn mic_aberto(&self) -> bool {
        !(self.mudo || self.surdo || self.mudo_forcado) && (!self.ptt_ativo || self.ptt_segurando)
    }

    /// A sound helper ended by itself (PipeWire restarted, crash): start
    /// another one, or the person stays mute without knowing.
    async fn ajudante_parou(&mut self, n: u64) {
        let da_tela = self
            .tela
            .as_ref()
            .and_then(|t| t.ajudante.as_ref())
            .filter(|a| a.n == n);
        let Some(a) = da_tela else {
            return; // Stopped by us.
        };
        if a.desde.elapsed() > Duration::from_secs(10) {
            self.falhas_do_ajudante = 0;
        }
        self.falhas_do_ajudante += 1;
        let desiste = self.falhas_do_ajudante > TENTATIVAS_DO_AJUDANTE;
        log::warn!(
            "[audio] o linchat-audio {n} parou (falha {})",
            self.falhas_do_ajudante
        );
        if desiste {
            self.falhas_do_ajudante = 0;
            if let Some(t) = &mut self.tela {
                t.ajudante = None;
                // So that picking the same sound again starts it.
                t.apps.clear();
            }
            self.emite(Evento::Aviso(
                "O som da transmissão parou. Escolha o som de novo nas configurações da transmissão."
                    .into(),
            ))
            .await;
        } else {
            let apps = self.tela.as_ref().map(|t| t.apps.clone());
            self.troca_som_da_tela(apps.unwrap_or_default()).await;
        }
    }

    async fn entra_na_chamada(&mut self) -> Result<()> {
        if self.na_chamada || self.meu_id.is_empty() {
            return Ok(());
        }
        // Microfone e alto-falante pelo módulo de áudio da plataforma
        // (PulseAudio/PipeWire no Linux), com o cancelamento de eco do próprio
        // WebRTC — que só funciona porque o som recebido também toca por esse
        // módulo. Sem `acquire` o libwebrtc fica no modo "sintético": nada é
        // gravado e nada toca (foi o primeiro teste: conexão de pé, 0 bytes).
        if !self.fabrica.acquire_platform_adm() {
            self.emite(Evento::Aviso(
                "Não consegui abrir o áudio do sistema (microfone/alto-falante).".into(),
            ))
            .await;
            return Ok(());
        }
        self.fabrica.set_adm_playout_enabled(!self.surdo);
        self.mic = Some(self.fabrica.create_device_audio_track("linchat-mic"));
        self.fabrica.set_adm_recording_enabled(true);
        self.aplica_mic();
        self.na_chamada = true;
        self.envia(json!({ "type": "mode-state", "espectador": false }));
        let alvos: Vec<String> = self
            .pessoas
            .values()
            .filter(|p| !p.eu && !p.espectador)
            .map(|p| p.id.clone())
            .collect();
        for id in alvos {
            let ofereco = self.meu_id.as_str() > id.as_str();
            self.cria_par(&id, ofereco)?;
        }
        // Reanuncia o estado: quem já estava precisa saber se entrei mudo.
        if self.mudo || self.surdo {
            self.envia(json!({ "type": "mic-state", "muted": true, "resync": true }));
        }
        self.inicia_monitor_mic_local();
        self.publica_meu_estado().await;
        Ok(())
    }

    /// The level of my own microphone comes from `ruido`: a local track gives
    /// no sound to whoever listens to it here (see `monitor_mic_real`), and the
    /// one in `getStats` freezes while muted.
    fn inicia_monitor_mic_local(&mut self) {
        if let Some(h) = self.monitor_mic_local.take() {
            h.abort();
        }
        let tx = self.tx.clone();
        let handle = tokio::spawn(async move {
            // Same pace as `NivelRemoto`: the echo detector compares the two.
            let mut t = tokio::time::interval(std::time::Duration::from_millis(100));
            loop {
                t.tick().await;
                if tx.send(Interno::CicloMic).is_err() {
                    break;
                }
            }
        });
        self.monitor_mic_local = Some(handle);
    }

    fn mede_mic_local(&mut self) {
        // WebRTC closes the microphone when everybody would get silence.
        if !self.pares.is_empty() && self.mic_aberto() {
            self.mic_sozinho = Default::default();
        } else if self.mic_sozinho.is_empty() {
            self.mic_sozinho.spawn(crate::escuta::sozinho());
        }
        if let Some(nivel) = crate::ruido::nivel_do_mic() {
            self.ciclos_sem_mic = 0;
            let _ = self.tx.send(Interno::NivelMicLocal(nivel));
            return;
        }
        self.ciclos_sem_mic += 1;
        if self.ciclos_sem_mic == 3 {
            let _ = self.tx.send(Interno::NivelMicLocal(0.0));
        }
    }

    async fn sai_da_chamada(&mut self) {
        if !self.na_chamada {
            return;
        }
        if let Some(h) = self.monitor_mic_local.take() {
            h.abort();
        }
        self.mic_sozinho = Default::default();
        self.falando_no_mudo = false;
        self.meu_falando = false;
        self.inicio_fala_mudo = None;
        self.ultimo_som_mudo = None;
        self.emite(Evento::FalandoNoMudo(false)).await;
        if let Some(eu) = self.pessoas.get_mut(&self.meu_id) {
            eu.falando = false;
        }
        self.emite(Evento::Falando {
            id: self.meu_id.clone(),
            falando: false,
        })
        .await;

        if self.camera.is_some() {
            self.para_camera().await;
        }
        self.tela_pedida = None;
        if self.tela.is_some() {
            self.para_tela().await;
        }
        for (id, p) in self.pares.drain() {
            p.pc.close();
            if let Some(pessoa) = self.pessoas.get_mut(&id) {
                pessoa.conexao = None;
            }
        }
        self.mic = None;
        self.fabrica.release_platform_adm();
        self.na_chamada = false;
        self.telas_assistidas.lock().unwrap().clear();
        self.envia(json!({ "type": "mode-state", "espectador": true }));
        let donos: Vec<String> = self.pessoas.keys().cloned().collect();
        for d in donos {
            self.emite(Evento::VideoFechou {
                dono: d.clone(),
                de_tela: true,
            })
            .await;
            self.emite(Evento::VideoFechou {
                dono: d,
                de_tela: false,
            })
            .await;
        }
        self.publica_meu_estado().await;
    }

    fn inicia_previa_camera(&mut self, indice: Option<usize>) {
        let anterior = self.cancela_previa_camera();
        let indice = indice.unwrap_or(0);
        let (tx_parar, rx_parar) = std::sync::mpsc::channel();
        let mut saida = self.saida.clone();

        let fio = std::thread::Builder::new()
            .name("previa-cam".into())
            .spawn(move || {
                if let Some(fio) = anterior {
                    let _ = fio.join();
                }
                let dev = match v4l::Device::new(indice) {
                    Ok(d) => d,
                    Err(e) => {
                        log::warn!("[previa] erro abrindo câmera {indice}: {e}");
                        return;
                    }
                };
                let fmt = match captura_camera::configura(&dev) {
                    Ok(f) => f,
                    Err(_) => return,
                };
                let (w, h) = (fmt.width, fmt.height);
                let fourcc = fmt.fourcc;
                let mut stream = match v4l::io::mmap::Stream::with_buffers(
                    &dev,
                    v4l::buffer::Type::VideoCapture,
                    2,
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        log::warn!("[previa] erro stream mmap: {e}");
                        return;
                    }
                };
                let mut rgba = vec![0u8; (w * h * 4) as usize];
                let mut ultimo = std::time::Instant::now() - Duration::from_secs(1);
                use v4l::io::traits::CaptureStream;
                while rx_parar.try_recv().is_err() {
                    let (buf, _) = match stream.next() {
                        Ok(b) => b,
                        // Unplugged: the next reads fail as well.
                        Err(e) => {
                            log::warn!("[previa] a câmera parou: {e}");
                            return;
                        }
                    };
                    if ultimo.elapsed() < Duration::from_millis(40) {
                        continue;
                    }
                    ultimo = std::time::Instant::now();
                    let mut ok = false;
                    if fourcc == v4l::FourCC::new(b"YUYV") && buf.len() >= (w * h * 2) as usize {
                        captura_camera::converte_yuyv_para_rgba(
                            buf, w as usize, h as usize, &mut rgba,
                        );
                        ok = true;
                    } else if fourcc == v4l::FourCC::new(b"MJPG")
                        && let Ok(img) =
                            image::load_from_memory_with_format(buf, image::ImageFormat::Jpeg)
                    {
                        let img_rgba = img.to_rgba8();
                        ok = img_rgba.dimensions() == (w, h);
                        if ok {
                            rgba.copy_from_slice(img_rgba.as_raw());
                        }
                    }
                    if ok {
                        let q = Quadro {
                            dono: "previa".into(),
                            de_tela: false,
                            largura: w,
                            altura: h,
                            rgba: rgba.clone(),
                        }
                        .no_espelho();
                        // One sender for the whole preview: every clone of a futures
                        // Sender gets its own guaranteed slot, so cloning per frame
                        // made the channel unbounded.
                        let _ = saida.try_send(Evento::QuadroPrevia(q));
                    }
                }
            })
            .expect("thread previa");

        self.previa = Some(Previa {
            parar: tx_parar,
            fio,
        });
    }

    /// Stops the preview and returns its thread, to be joined before opening
    /// the camera again.
    fn cancela_previa_camera(&mut self) -> Option<std::thread::JoinHandle<()>> {
        let prev = self.previa.take()?;
        let _ = prev.parar.send(());
        Some(prev.fio)
    }

    async fn inicia_camera(&mut self, indice: usize) -> Result<()> {
        let previa = self.cancela_previa_camera();
        if self.camera.is_some() || !self.na_chamada {
            return Ok(());
        }
        let (tx_quadro, mut rx_quadro) = tokio::sync::mpsc::unbounded_channel();
        let captura = tokio::task::spawn_blocking(move || {
            // The preview still had the device open: opening it before the
            // preview thread returns failed with EBUSY and the camera never started.
            if let Some(fio) = previa {
                let _ = fio.join();
            }
            captura_camera::inicia(indice, Some(tx_quadro))
        })
        .await?
        .map_err(|e| anyhow!("não consegui iniciar a câmera: {e:#}"))?;

        let video = self
            .fabrica
            .create_video_track("linchat-cam-video", captura.fonte.clone());
        self.envia(json!({ "type": "camera-state", "active": true }));

        let ids = [self.id_camera.clone()];
        for par in self.pares.values_mut() {
            if let Ok(s) = par
                .pc
                .add_track(MediaStreamTrack::Video(video.clone()), &ids)
            {
                par.remetentes_camera.push(s);
            }
        }

        self.geracao_camera += 1;
        let (n, tx) = (self.geracao_camera, self.tx.clone());
        let dono = self.id_vivo.clone();
        let mut saida = self.saida.clone();
        tokio::spawn(async move {
            while let Some((w, h, rgba)) = rx_quadro.recv().await {
                let quadro = Quadro {
                    dono: dono.lock().unwrap().clone(),
                    de_tela: false,
                    largura: w,
                    altura: h,
                    rgba,
                }
                .no_espelho();
                // try_send: if the UI is busy the frame is dropped. Awaiting here
                // let the unbounded capture queue grow until the system ran out of memory.
                if let Err(e) = saida.try_send(Evento::Quadro(quadro))
                    && e.is_disconnected()
                {
                    break;
                }
            }
            let _ = tx.send(Interno::CameraAcabou(n));
        });

        self.camera = Some(Camera {
            captura,
            video,
            geracao: n,
        });
        self.publica_meu_estado().await;
        Ok(())
    }

    async fn para_camera(&mut self) {
        let Some(c) = self.camera.take() else { return };
        self.envia(json!({ "type": "camera-state", "active": false }));
        for par in self.pares.values_mut() {
            for s in par.remetentes_camera.drain(..) {
                let _ = par.pc.remove_track(s);
            }
        }
        c.captura.para();
        // State first: the UI drops camera frames of whoever has no camera on,
        // so frames still queued cannot bring the box back after it closes.
        self.publica_meu_estado().await;
        self.emite(Evento::VideoFechou {
            dono: self.meu_id.clone(),
            de_tela: false,
        })
        .await;
    }

    /// Opens the system's picker in its own thread: while the person chooses,
    /// the call (chat, mute, people coming in) goes on.
    fn pede_captura(&mut self, pedido: PedidoTela) {
        // A second click with the picker still open does not open another one.
        if self
            .tela_pedida
            .is_some_and(|(_, quando)| quando.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        self.geracao_tela += 1;
        let n = self.geracao_tela;
        self.tela_pedida = Some((n, std::time::Instant::now()));

        let (tx_previa, mut rx_previa) = tokio::sync::mpsc::unbounded_channel();
        let tx = self.tx.clone();
        let ao_terminar: Box<dyn FnOnce() + Send> = Box::new(move || {
            let _ = tx.send(Interno::TelaAcabou(n));
        });
        // Sessão Wayland: portal (o diálogo do sistema). Sessão X11 pura: o
        // capturador lê o servidor X direto, sem diálogo.
        let x11 =
            std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some();
        let tx = self.tx.clone();
        // Not `spawn_blocking`: closing the app would wait for the picker.
        let runtime = tokio::runtime::Handle::current();
        std::thread::spawn(move || {
            let _dentro = runtime.enter(); // The video source spawns tasks.
            let fps = pedido.perfil.fps();
            let captura = captura_tela::inicia(fps, true, x11, Some(tx_previa), Some(ao_terminar));
            if let Err(naufrago) = tx.send(Interno::TelaPronta(n, pedido, captura))
                && let Interno::TelaPronta(_, _, Ok(c)) = naufrago.0
            {
                c.para(); // The conversation was closed meanwhile.
            }
        });
        // A própria transmissão também aparece para quem transmite.
        let dono = self.id_vivo.clone();
        let mut saida = self.saida.clone();
        tokio::spawn(async move {
            while let Some((w, h, rgba)) = rx_previa.recv().await {
                let quadro = Quadro {
                    dono: dono.lock().unwrap().clone(),
                    de_tela: true,
                    largura: w,
                    altura: h,
                    rgba,
                };
                // try_send: if the UI is busy the frame is dropped. Awaiting here
                // let the unbounded capture queue grow until the system ran out of memory.
                if let Err(e) = saida.try_send(Evento::Quadro(quadro))
                    && e.is_disconnected()
                {
                    break;
                }
            }
        });
    }

    /// The picker closed.
    async fn tela_escolhida(
        &mut self,
        n: u64,
        pedido: PedidoTela,
        captura: Result<captura_tela::Captura, captura_tela::Falha>,
    ) {
        if self.tela_pedida.is_none_or(|(p, _)| p != n) {
            // Left the call or asked again while the picker was open.
            if let Ok(c) = captura {
                c.para();
            }
            return;
        }
        self.tela_pedida = None;
        match captura {
            Ok(c) if self.tela.is_some() => self.troca_captura(n, c, pedido).await,
            Ok(c) => self.comeca_transmissao(n, c, pedido).await,
            Err(captura_tela::Falha::Cancelada) => log::info!("[tela] escolha cancelada"),
            Err(captura_tela::Falha::Indisponivel) => {
                self.emite(Evento::Aviso(
                    "Não consegui capturar a tela: o portal do sistema (xdg-desktop-portal) não respondeu."
                        .into(),
                ))
                .await;
            }
        }
    }

    async fn comeca_transmissao(
        &mut self,
        geracao: u64,
        captura: captura_tela::Captura,
        pedido: PedidoTela,
    ) {
        let PedidoTela {
            apps,
            mut perfil,
            auto_bitrate,
        } = pedido;
        // Agora se sabe a altura do que está sendo capturado: o teto de
        // resolução e o de bitrate dependem dela.
        perfil.fonte_altura = captura.resolucao.height;
        let video = self
            .fabrica
            .create_video_track("linchat-tela-video", captura.fonte.clone());

        self.n_ajudante += 1;
        let (audio, fonte_audio, ajudante) = if apps.is_empty() {
            (None, None, None)
        } else {
            match inicia_audio_de_apps(&apps, None, self.n_ajudante, self.tx.clone()) {
                Ok((fonte, ajudante)) => (
                    Some(
                        self.fabrica
                            .create_audio_track("linchat-tela-audio", fonte.clone()),
                    ),
                    Some(fonte),
                    Some(ajudante),
                ),
                Err(e) => {
                    self.emite(Evento::Aviso(format!("Transmitindo sem som: {e:#}")))
                        .await;
                    (None, None, None)
                }
            }
        };

        // Anuncia ANTES das trilhas entrarem: senão o outro lado classifica a
        // stream como voz.
        self.envia(json!({ "type": "screen-state", "streamId": self.id_tela, "active": true }));
        let ids = [self.id_tela.clone()];
        for par in self.pares.values_mut() {
            par.escada_bitrate.reinicia();
            par.ultimo_envio = None;
            if let Ok(s) = par
                .pc
                .add_track(MediaStreamTrack::Video(video.clone()), &ids)
            {
                configura_remetente_tela(&s, perfil, 0, 0);
                par.pc.set_bitrate(BANDA_MINIMA_TELA, BANDA_INICIAL_TELA);
                par.remetentes_tela.push(s);
            }
            if let Some(a) = &audio
                && let Ok(s) = adiciona_em_transceptor_novo(&par.pc, a, &ids)
            {
                configura_remetente_som(&s, TAXA_DO_SOM_DA_TELA);
                par.remetentes_tela.push(s);
            }
        }
        self.tela = Some(Tela {
            geracao,
            captura,
            video,
            audio,
            fonte_audio,
            apps,
            fps_captura: perfil.fps(),
            perfil,
            auto_bitrate,
            ajudante,
        });
        self.publica_meu_estado().await;
    }

    /// New quality, fps or sound for the running stream. Viewers keep
    /// watching: tracks are swapped on the same senders, nothing is
    /// renegotiated except adding sound to a stream that had none.
    async fn ajusta_tela(
        &mut self,
        apps: Vec<String>,
        mut perfil: captura_tela::PerfilTela,
        auto_bitrate: bool,
    ) {
        let Some(t) = self.tela.as_ref() else { return };
        perfil.fonte_altura = t.perfil.fonte_altura;

        // More fps than the capture delivers needs a new capture; the encoder
        // limit alone handles less. The rest applies right away.
        if perfil.fps() > t.fps_captura {
            let fps_captura = t.fps_captura;
            self.pede_captura(PedidoTela {
                apps: apps.clone(),
                perfil,
                auto_bitrate,
            });
            perfil.fps = fps_captura;
        }

        if self.tela.as_ref().is_some_and(|t| t.apps != apps) {
            self.troca_som_da_tela(apps).await;
        }

        self.aplica_perfil(perfil, auto_bitrate);
    }

    /// The new capture of `ajusta_tela`: takes the place of the running one.
    async fn troca_captura(
        &mut self,
        geracao: u64,
        captura: captura_tela::Captura,
        pedido: PedidoTela,
    ) {
        let mut perfil = pedido.perfil;
        perfil.fonte_altura = captura.resolucao.height;
        let video = self
            .fabrica
            .create_video_track("linchat-tela-video", captura.fonte.clone());
        for par in self.pares.values() {
            for s in &par.remetentes_tela {
                if matches!(s.track(), Some(MediaStreamTrack::Video(_))) {
                    let _ = s.set_track(Some(MediaStreamTrack::Video(video.clone())));
                }
            }
        }
        if let Some(t) = self.tela.as_mut() {
            let antiga = std::mem::replace(&mut t.captura, captura);
            antiga.para();
            t.geracao = geracao;
            t.video = video;
            t.fps_captura = perfil.fps();
        }
        log::info!("[tela] captura refeita a {} fps", perfil.fps());
        self.aplica_perfil(perfil, pedido.auto_bitrate);
    }

    fn aplica_perfil(&mut self, perfil: captura_tela::PerfilTela, auto_bitrate: bool) {
        let Some(t) = self.tela.as_mut() else { return };
        t.perfil = perfil;
        t.auto_bitrate = auto_bitrate;
        for par in self.pares.values_mut() {
            if !auto_bitrate {
                par.escada_bitrate.reinicia();
            }
            for s in &par.remetentes_tela {
                configura_remetente_tela(s, perfil, par.escada_bitrate.degrau, par.reducao_fps);
            }
        }
        log::info!(
            "[tela] transmissão ajustada: {:?}, {} fps, auto={auto_bitrate}",
            perfil.resolucao,
            perfil.fps()
        );
    }

    /// Feeds the stream's sound from a new helper process with the new app
    /// choice. Empty choice: the helper stops and the track goes silent.
    async fn troca_som_da_tela(&mut self, apps: Vec<String>) {
        let Some(t) = self.tela.as_mut() else { return };
        // The old helper has to be gone before the new one writes to the same
        // source.
        if let Some(a) = t.ajudante.take() {
            a.encerra().await;
        }
        t.apps = apps.clone();
        if apps.is_empty() {
            return;
        }
        self.n_ajudante += 1;
        match inicia_audio_de_apps(
            &apps,
            t.fonte_audio.clone(),
            self.n_ajudante,
            self.tx.clone(),
        ) {
            Ok((fonte, ajudante)) => {
                t.ajudante = Some(ajudante);
                if t.audio.is_none() {
                    let audio = self
                        .fabrica
                        .create_audio_track("linchat-tela-audio", fonte.clone());
                    let ids = [self.id_tela.clone()];
                    for par in self.pares.values_mut() {
                        if let Ok(s) = adiciona_em_transceptor_novo(&par.pc, &audio, &ids) {
                            configura_remetente_som(&s, TAXA_DO_SOM_DA_TELA);
                            par.remetentes_tela.push(s);
                        }
                    }
                    t.audio = Some(audio);
                    t.fonte_audio = Some(fonte);
                }
            }
            Err(e) => {
                self.emite(Evento::Aviso(format!("Transmitindo sem som: {e:#}")))
                    .await;
            }
        }
    }

    async fn para_tela(&mut self) {
        self.tela_pedida = None;
        let Some(t) = self.tela.take() else { return };
        // Aviso primeiro: é ele que fecha a caixa do outro lado.
        self.envia(json!({ "type": "screen-state", "streamId": self.id_tela, "active": false }));
        for par in self.pares.values_mut() {
            par.escada_bitrate.reinicia();
            par.ultimo_envio = None;
            (
                par.reducao_fps,
                par.amostras_fps_baixo,
                par.amostras_fps_bom,
            ) = (0, 0, 0);
            for s in par.remetentes_tela.drain(..) {
                let _ = par.pc.remove_track(s);
            }
        }
        t.captura.para();
        self.emite(Evento::VideoFechou {
            dono: self.meu_id.clone(),
            de_tela: true,
        })
        .await;
        self.publica_meu_estado().await;
    }

    async fn processa_qualidade_e_bitrate(&mut self) {
        let (perfil, auto_bitrate) = match &self.tela {
            Some(t) => (Some(t.perfil), t.auto_bitrate),
            None => (None, false),
        };

        let mut eventos_qualidade = Vec::new();
        // Quadros por segundo que a captura entregou desde a amostra anterior:
        // com a tela parada o Wayland quase não manda quadros, e aí fps baixo
        // no envio não é problema do codificador.
        let fps_capturado = self.tela.as_ref().and_then(|t| {
            let agora = std::time::Instant::now();
            let total = *t.captura.quadros.lock().unwrap();
            let antes = self.quadros_tela_antes.replace((total, agora));
            antes.map(|(n, quando)| {
                total.saturating_sub(n) as f64 / agora.duration_since(quando).as_secs_f64().max(0.5)
            })
        });
        if self.tela.is_none() {
            self.quadros_tela_antes = None;
        }
        static AMOSTRA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let loga_stats = AMOSTRA.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 10 == 2;

        let mic = self.mic_aberto();
        for (id, par) in &mut self.pares {
            let estado_pc = par.pc.connection_state();
            if estado_pc == PeerConnectionState::Failed
                || estado_pc == PeerConnectionState::Disconnected
            {
                eventos_qualidade.push((
                    id.clone(),
                    QualidadeConexao {
                        nivel: NivelConexao::Ruim,
                        perda: None,
                        rtt_ms: None,
                        jitter_ms: None,
                        bitrate_kbps: None,
                        rota: None,
                    },
                ));
                continue;
            }

            let Ok(stats) = par.pc.get_stats().await else {
                continue;
            };
            // Diagnóstico (vai no relatório): a cada ~30 s, o que chega e sai
            // de cada par — som da tela mudo, fps baixo da transmissão.
            if loga_stats {
                let mut partes = Vec::new();
                for s in &stats {
                    match s {
                        libwebrtc::stats::RtcStats::InboundRtp(i) => partes.push(format!(
                            "in {} mid={} pkts={} nivel={:.3} {}x{}@{:.0}",
                            i.stream.kind,
                            i.inbound.mid,
                            i.received.packets_received,
                            i.inbound.audio_level,
                            i.inbound.frame_width,
                            i.inbound.frame_height,
                            i.inbound.frames_per_second
                        )),
                        libwebrtc::stats::RtcStats::OutboundRtp(o) if o.stream.kind == "video" => {
                            partes.push(format!(
                                "out video {}x{}@{:.0} limite={:?}",
                                o.outbound.frame_width,
                                o.outbound.frame_height,
                                o.outbound.frames_per_second,
                                o.outbound.quality_limitation_reason
                            ))
                        }
                        libwebrtc::stats::RtcStats::OutboundRtp(o) if o.stream.kind == "audio" => {
                            partes.push(format!("out audio pkts={}", o.sent.packets_sent))
                        }
                        // The energy adds up from the start: it says whether
                        // anything but silence ever went out.
                        libwebrtc::stats::RtcStats::MediaSource(m) if m.source.kind == "audio" => {
                            partes.push(format!(
                                "fonte nivel={:.3} energia={:.3}",
                                m.audio.audio_level, m.audio.total_audio_energy
                            ))
                        }
                        _ => {}
                    }
                }
                let tela: Vec<bool> = par.trilhas_tela.iter().map(|t| t.enabled()).collect();
                log::info!(
                    "[stats] [{id}] {} | mic aberto={mic} | volume da voz={:?} saída={} | trilhas_tela ligadas={tela:?}",
                    partes.join(" | "),
                    self.pessoas.get(id).map(|p| p.volume),
                    self.volume_saida,
                );
            }

            let mut perdidos_inbound = 0u64;
            let mut recebidos_inbound = 0u64;
            let mut rtt_ms: Option<u64> = None;
            let mut jitter_ms: Option<u64> = None;
            let mut bitrate_kbps: Option<u64> = None;
            let mut id_candidato_remoto: Option<String> = None;
            let mut tipos_candidatos: std::collections::HashMap<
                String,
                libwebrtc::stats::IceCandidateType,
            > = std::collections::HashMap::new();
            let mut enviados = 0u64;
            let mut perdidos_no_envio = 0u64;
            let mut rtt_envio_ms: Option<u64> = None;
            let fps_envio_tela = fps_enviado(&par.remetentes_tela).await;

            // The pair in use. Any other one with an RTT also has numbers, and
            // showed the wrong route and latency.
            let par_em_uso = stats.iter().find_map(|s| match s {
                libwebrtc::stats::RtcStats::Transport(t) => {
                    Some(t.transport.selected_candidate_pair_id.as_str())
                }
                _ => None,
            });
            for s in &stats {
                match s {
                    libwebrtc::stats::RtcStats::InboundRtp(inbound) => {
                        perdidos_inbound = perdidos_inbound
                            .saturating_add(inbound.received.packets_lost.max(0) as u64);
                        recebidos_inbound =
                            recebidos_inbound.saturating_add(inbound.received.packets_received);
                        if inbound.received.jitter > 0.0 && jitter_ms.is_none() {
                            jitter_ms = Some((inbound.received.jitter * 1000.0).round() as u64);
                        }
                    }
                    libwebrtc::stats::RtcStats::OutboundRtp(out) => {
                        enviados = enviados.saturating_add(out.sent.packets_sent);
                    }
                    libwebrtc::stats::RtcStats::RemoteInboundRtp(rem) => {
                        perdidos_no_envio = perdidos_no_envio
                            .saturating_add(rem.received.packets_lost.max(0) as u64);
                        if rem.remote_inbound.round_trip_time > 0.0 {
                            rtt_envio_ms =
                                Some((rem.remote_inbound.round_trip_time * 1000.0).round() as u64);
                        }
                    }
                    libwebrtc::stats::RtcStats::CandidatePair(cp)
                        if par_em_uso == Some(cp.rtc.id.as_str()) =>
                    {
                        if rtt_ms.is_none() && cp.candidate_pair.current_round_trip_time > 0.0 {
                            rtt_ms =
                                Some((cp.candidate_pair.current_round_trip_time * 1000.0).round()
                                    as u64);
                        }
                        if cp.candidate_pair.available_outgoing_bitrate > 0.0
                            && bitrate_kbps.is_none()
                        {
                            bitrate_kbps = Some(
                                (cp.candidate_pair.available_outgoing_bitrate / 1000.0).round()
                                    as u64,
                            );
                        }
                        if id_candidato_remoto.is_none()
                            && !cp.candidate_pair.remote_candidate_id.is_empty()
                        {
                            id_candidato_remoto =
                                Some(cp.candidate_pair.remote_candidate_id.clone());
                        }
                    }
                    libwebrtc::stats::RtcStats::RemoteCandidate(rc) => {
                        if let Some(t) = rc.remote_candidate.candidate_type {
                            tipos_candidatos.insert(rc.rtc.id.clone(), t);
                        }
                    }
                    _ => {}
                }
            }

            let rota = id_candidato_remoto
                .and_then(|id_remota| tipos_candidatos.get(&id_remota).copied())
                .map(|tipo| match tipo {
                    libwebrtc::stats::IceCandidateType::Relay => "via TURN (relay)".to_string(),
                    libwebrtc::stats::IceCandidateType::Host => {
                        "direta, mesma rede (host)".to_string()
                    }
                    libwebrtc::stats::IceCandidateType::Srflx
                    | libwebrtc::stats::IceCandidateType::Prflx => "direta (P2P)".to_string(),
                });

            let mut perda_inbound: Option<f64> = None;
            if let Some(ant) = par.ultimo_inbound {
                let d_perdidos = perdidos_inbound.saturating_sub(ant.perdidos);
                let d_recebidos = recebidos_inbound.saturating_sub(ant.recebidos);
                let total = d_perdidos + d_recebidos;
                if total > 0 {
                    perda_inbound = Some((d_perdidos as f64 / total as f64).clamp(0.0, 1.0));
                }
            }
            par.ultimo_inbound = Some(AmostraInbound {
                perdidos: perdidos_inbound,
                recebidos: recebidos_inbound,
            });

            let nivel_str = classifica_conexao(perda_inbound, rtt_ms);
            let nivel = match nivel_str {
                "boa" => NivelConexao::Boa,
                "media" => NivelConexao::Media,
                "ruim" => NivelConexao::Ruim,
                _ => NivelConexao::Indefinido,
            };

            eventos_qualidade.push((
                id.clone(),
                QualidadeConexao {
                    nivel,
                    perda: perda_inbound,
                    rtt_ms,
                    jitter_ms,
                    bitrate_kbps,
                    rota,
                },
            ));

            if auto_bitrate
                && let Some(perfil) = perfil
                && !par.remetentes_tela.is_empty()
            {
                let mut perda_envio: Option<f64> = None;
                if let Some(ant) = par.ultimo_envio {
                    let d_perdidos = perdidos_no_envio.saturating_sub(ant.perdidos);
                    let d_enviados = enviados.saturating_sub(ant.enviados);
                    if d_enviados > 0 {
                        perda_envio = Some((d_perdidos as f64 / d_enviados as f64).clamp(0.0, 1.0));
                    }
                }
                par.ultimo_envio = Some(AmostraEnvio {
                    enviados,
                    perdidos: perdidos_no_envio,
                });

                let nivel_envio = classifica_conexao(perda_envio, rtt_envio_ms.or(rtt_ms));
                if nivel_envio != "indefinido" && par.escada_bitrate.atualiza(nivel_envio) {
                    let novo_degrau = par.escada_bitrate.degrau;
                    log::info!(
                        "[{id}] escada de bitrate de tela ajustada para degrau {novo_degrau} ({nivel_envio}, perda={perda_envio:?}, rtt={rtt_ms:?})"
                    );
                    for sender in &par.remetentes_tela {
                        configura_remetente_tela(sender, perfil, novo_degrau, par.reducao_fps);
                    }
                }

                // Segura o fps: imagem pesada (jogo) em resolução alta não cabe
                // na banda e o VP8 descarta quadros (1080p60 caía para 3–5 fps
                // em `fps_da_transmissao`; 720p60 ficava em 40–46). Com o fps
                // enviado bem abaixo do capturado, desce um degrau de resolução;
                // com ele bom por um minuto, tenta subir de novo.
                if let (Some(enviado), Some(capturado)) = (fps_envio_tela, fps_capturado) {
                    let alvo = f64::from(perfil.fps()).min(capturado);
                    let mudou = if capturado >= 20.0 && enviado < alvo * 0.6 {
                        par.amostras_fps_bom = 0;
                        par.amostras_fps_baixo += 1;
                        if par.amostras_fps_baixo >= 2 && par.reducao_fps < 2 {
                            par.amostras_fps_baixo = 0;
                            par.reducao_fps += 1;
                            true
                        } else {
                            false
                        }
                    } else if enviado >= alvo * 0.85 {
                        par.amostras_fps_baixo = 0;
                        par.amostras_fps_bom += 1;
                        if par.amostras_fps_bom >= 20 && par.reducao_fps > 0 {
                            par.amostras_fps_bom = 0;
                            par.reducao_fps -= 1;
                            true
                        } else {
                            false
                        }
                    } else {
                        // Neither: the count is of samples in a row.
                        par.amostras_fps_baixo = 0;
                        par.amostras_fps_bom = 0;
                        false
                    };
                    if mudou {
                        log::info!(
                            "[{id}] tela: enviando {enviado:.0} fps de {capturado:.0} capturados; redução de resolução agora {}",
                            par.reducao_fps
                        );
                        for sender in &par.remetentes_tela {
                            configura_remetente_tela(
                                sender,
                                perfil,
                                par.escada_bitrate.degrau,
                                par.reducao_fps,
                            );
                        }
                    }
                }
            }
        }

        for (id, qual) in eventos_qualidade {
            if let Some(p) = self.pessoas.get_mut(&id) {
                p.qualidade = Some(qual.clone());
            }
            self.emite(Evento::QualidadeConexao {
                id,
                qualidade: qual,
            })
            .await;
        }
    }

    // --- mensagens do servidor ---------------------------------------------

    async fn mensagem(&mut self, msg: Value) -> Result<()> {
        let tipo = msg["type"].as_str().unwrap_or("");
        let de = msg["from"].as_str().unwrap_or("").to_string();
        match tipo {
            "join-denied" => {
                let motivo = match msg["reason"].as_str() {
                    Some("nao-membro") => "você não faz parte desta conversa",
                    Some("sem-conversa") => "o app pediu uma sala em vez de uma conversa",
                    _ => "o servidor recusou a entrada",
                };
                bail!("RECUSADA:{motivo}");
            }
            "room-info" => {
                self.meu_id = msg["id"].as_str().unwrap_or("").to_string();
                self.meu_uid = msg["uid"].as_str().map(|s| s.to_string());
                self.sou_dono = msg["youAreOwner"].as_bool().unwrap_or(false);
                self.mudo_forcado = msg["forcedMute"].as_bool().unwrap_or(false);
                if self.mudo_forcado {
                    self.mudo = true;
                    self.aplica_mic();
                }
                *self.id_vivo.lock().unwrap() = self.meu_id.clone();
                let antes: Vec<String> = std::mem::take(&mut self.pessoas).into_keys().collect();
                for p in msg["peers"].as_array().cloned().unwrap_or_default() {
                    let id = p["id"].as_str().unwrap_or("").to_string();
                    let uid = p["uid"].as_str().map(|s| s.to_string());
                    let nome = p["name"].as_str().unwrap_or("?").to_string();
                    let vol_voz = volumes::obter(uid.as_deref(), &nome, false);
                    let vol_tela = volumes::obter(uid.as_deref(), &nome, true);
                    let p_mudo_forcado = p["forcedMute"].as_bool().unwrap_or(false);
                    self.pessoas.insert(
                        id.clone(),
                        Pessoa {
                            id,
                            uid,
                            nome,
                            eu: false,
                            espectador: p["espectador"].as_bool().unwrap_or(false),
                            mudo: p["muted"].as_bool().unwrap_or(false) || p_mudo_forcado,
                            surdo: p["deafened"].as_bool().unwrap_or(false),
                            apresentando: false,
                            com_camera: false,
                            no_wordle: false,
                            no_xadrez: false,
                            conexao: None,
                            volume: vol_voz,
                            volume_tela: vol_tela,
                            volume_anterior: None,
                            volume_tela_anterior: None,
                            falando: false,
                            mudo_forcado: p_mudo_forcado,
                            dono: p["owner"].as_bool().unwrap_or(false),
                            qualidade: None,
                            avatar: p["avatar"].as_str().map(String::from),
                            cor: p["color"].as_str().map(String::from),
                            cor_nome: p["nameColor"].as_str().map(String::from),
                            efeito_nome: p["nameEffect"].as_str().map(String::from),
                            bio: p["bio"].as_str().map(String::from),
                            status: p["status"].as_str().map(String::from),
                            arroba: p["arroba"].as_str().map(String::from),
                            atividade: serde_json::from_value(p["atividade"].clone()).ok(),
                        },
                    );
                }
                self.emite(Evento::Entrou {
                    meu_id: self.meu_id.clone(),
                })
                .await;
                self.emite(Evento::InfoSala {
                    sou_dono: self.sou_dono,
                })
                .await;
                // The server drops the ones it already had.
                for v in &self.sem_resposta {
                    self.envia(v.clone());
                }
                // After a reconnection my id is another one, and so is that of
                // whoever reconnected too: their boxes would stay on screen
                // with the last image. Who is still here keeps the box (the
                // new connection feeds it) and learns again that I watch.
                for id in antes {
                    if self.pessoas.contains_key(&id) {
                        if self.telas_assistidas.lock().unwrap().contains(&id) {
                            self.envia(json!({ "type": "assistindo", "to": id, "ativo": true }));
                        }
                        continue;
                    }
                    self.telas_assistidas.lock().unwrap().remove(&id);
                    for de_tela in [true, false] {
                        self.emite(Evento::VideoFechou {
                            dono: id.clone(),
                            de_tela,
                        })
                        .await;
                    }
                }
                // Meu nome não vem no room-info; vem no eco do primeiro chat
                // ou do /api/me. Até lá, "você".
                self.pessoas.insert(
                    self.meu_id.clone(),
                    Pessoa {
                        id: self.meu_id.clone(),
                        uid: self.meu_uid.clone(),
                        nome: if self.meu_nome.is_empty() {
                            "você".into()
                        } else {
                            self.meu_nome.clone()
                        },
                        eu: true,
                        espectador: !self.na_chamada,
                        mudo: self.mudo || self.surdo || self.mudo_forcado,
                        surdo: self.surdo,
                        apresentando: self.tela.is_some(),
                        com_camera: self.camera.is_some(),
                        no_wordle: self.no_wordle,
                        no_xadrez: self.no_xadrez,
                        conexao: None,
                        volume: 1.0,
                        volume_tela: 1.0,
                        volume_anterior: None,
                        volume_tela_anterior: None,
                        falando: self.meu_falando,
                        mudo_forcado: self.mudo_forcado,
                        dono: self.sou_dono,
                        qualidade: None,
                        avatar: None,
                        cor: None,
                        cor_nome: None,
                        efeito_nome: None,
                        bio: None,
                        status: None,
                        arroba: msg["arroba"].as_str().map(String::from),
                        atividade: None,
                    },
                );
                self.publica_meu_estado().await;

                if self.na_chamada {
                    self.envia(json!({ "type": "mode-state", "espectador": false }));
                    let alvos: Vec<String> = self
                        .pessoas
                        .values()
                        .filter(|p| !p.eu && !p.espectador)
                        .map(|p| p.id.clone())
                        .collect();
                    for id in alvos {
                        let ofereco = self.meu_id.as_str() > id.as_str();
                        let _ = self.cria_par(&id, ofereco);
                    }
                }
                if self.mudo || self.surdo {
                    self.envia(json!({
                        "type": "mic-state",
                        "muted": true,
                        "viaDeafen": self.surdo,
                        "resync": true
                    }));
                }
                if self.surdo {
                    self.envia(json!({
                        "type": "deafen-state",
                        "deafened": true,
                        "resync": true
                    }));
                }
                if self.tela.is_some() {
                    self.envia(json!({
                        "type": "screen-state",
                        "streamId": self.id_tela,
                        "active": true
                    }));
                }
                if self.camera.is_some() {
                    self.envia(json!({
                        "type": "camera-state",
                        "active": true
                    }));
                }
                if self.no_wordle {
                    self.envia(json!({ "type": "wordle-state", "active": true }));
                }
                if self.no_xadrez {
                    self.envia(json!({ "type": "xadrez-state", "active": true }));
                }

                self.publica_meu_estado().await;
            }
            "peer-joined" => {
                let id = msg["id"].as_str().unwrap_or("").to_string();
                let uid = msg["uid"].as_str().map(|s| s.to_string());
                let nome = msg["name"].as_str().unwrap_or("?").to_string();
                let vol_voz = volumes::obter(uid.as_deref(), &nome, false);
                let vol_tela = volumes::obter(uid.as_deref(), &nome, true);
                let esp = msg["espectador"].as_bool().unwrap_or(false);
                self.pessoas.insert(
                    id.clone(),
                    Pessoa {
                        id: id.clone(),
                        uid,
                        nome,
                        eu: false,
                        espectador: esp,
                        mudo: msg["forcedMute"].as_bool().unwrap_or(false),
                        surdo: false,
                        apresentando: false,
                        com_camera: false,
                        no_wordle: false,
                        no_xadrez: false,
                        conexao: None,
                        volume: vol_voz,
                        volume_tela: vol_tela,
                        volume_anterior: None,
                        volume_tela_anterior: None,
                        falando: false,
                        mudo_forcado: msg["forcedMute"].as_bool().unwrap_or(false),
                        dono: msg["owner"].as_bool().unwrap_or(false),
                        qualidade: None,
                        avatar: msg["avatar"].as_str().map(String::from),
                        cor: msg["color"].as_str().map(String::from),
                        cor_nome: msg["nameColor"].as_str().map(String::from),
                        efeito_nome: msg["nameEffect"].as_str().map(String::from),
                        bio: msg["bio"].as_str().map(String::from),
                        status: msg["status"].as_str().map(String::from),
                        arroba: msg["arroba"].as_str().map(String::from),
                        atividade: serde_json::from_value(msg["atividade"].clone()).ok(),
                    },
                );
                if self.tela.is_some() {
                    self.envia(
                        json!({ "type": "screen-state", "streamId": self.id_tela, "active": true }),
                    );
                }
                if self.camera.is_some() {
                    self.envia(json!({ "type": "camera-state", "active": true }));
                }
                if self.no_wordle {
                    self.envia(json!({ "type": "wordle-state", "active": true }));
                }
                if self.no_xadrez {
                    self.envia(json!({ "type": "xadrez-state", "active": true }));
                }
                // Someone reconnecting mid-call joins straight into it: the
                // offerer is picked by the same id rule as everywhere else, or
                // both sides wait for the other forever.
                if self.na_chamada && !esp {
                    let ofereco = self.meu_id.as_str() > id.as_str();
                    self.cria_par(&id, ofereco)?;
                }
                self.publica_pessoas().await;
            }
            "mode-state" => {
                let esp = msg["espectador"].as_bool().unwrap_or(false);
                if let Some(p) = self.pessoas.get_mut(&de) {
                    p.espectador = esp;
                    if esp {
                        p.apresentando = false;
                        p.conexao = None;
                    }
                }
                if esp {
                    if let Some(p) = self.pares.remove(&de) {
                        p.pc.close();
                    }
                    self.telas_assistidas.lock().unwrap().remove(&de);
                    self.emite(Evento::VideoFechou {
                        dono: de.clone(),
                        de_tela: true,
                    })
                    .await;
                    self.emite(Evento::VideoFechou {
                        dono: de.clone(),
                        de_tela: false,
                    })
                    .await;
                } else if self.na_chamada && !self.pares.contains_key(&de) {
                    if self.tela.is_some() {
                        self.envia(json!({ "type": "screen-state", "streamId": self.id_tela, "active": true }));
                    }
                    let ofereco = self.meu_id.as_str() > de.as_str();
                    self.cria_par(&de, ofereco)?;
                }
                self.publica_pessoas().await;
            }
            "peer-left" => {
                let id = msg["id"].as_str().unwrap_or("").to_string();
                self.detector_eco.esquece_peer(&id);
                self.telas_assistidas.lock().unwrap().remove(&id);
                self.pessoas.remove(&id);
                if let Some(p) = self.pares.remove(&id) {
                    p.pc.close();
                }
                self.emite(Evento::VideoFechou {
                    dono: id.clone(),
                    de_tela: true,
                })
                .await;
                self.emite(Evento::VideoFechou {
                    dono: id,
                    de_tela: false,
                })
                .await;
                self.publica_pessoas().await;
            }
            "mic-state" => {
                if let Some(p) = self.pessoas.get_mut(&de) {
                    p.mudo = msg["muted"].as_bool().unwrap_or(false);
                }
                self.publica_pessoas().await;
            }
            "deafen-state" => {
                if let Some(p) = self.pessoas.get_mut(&de) {
                    p.surdo = msg["deafened"].as_bool().unwrap_or(false);
                }
                self.publica_pessoas().await;
            }
            "screen-state" => {
                let sid = msg["streamId"].as_str().unwrap_or("").to_string();
                let ativa = msg["active"].as_bool().unwrap_or(false);
                log::info!("[{de}] screen-state active={ativa} stream={sid}");
                if ativa {
                    self.telas_anunciadas.insert(sid);
                } else {
                    self.telas_anunciadas.remove(&sid);
                    // The interface forgets it too: the next stream needs a click.
                    self.telas_assistidas.lock().unwrap().remove(&de);
                    self.emite(Evento::VideoFechou {
                        dono: de.clone(),
                        de_tela: true,
                    })
                    .await;
                }
                if let Some(p) = self.pessoas.get_mut(&de) {
                    p.apresentando = ativa;
                }
                self.publica_pessoas().await;
            }
            "wordle-state" => {
                if let Some(p) = self.pessoas.get_mut(&de) {
                    p.no_wordle = msg["active"].as_bool().unwrap_or(false);
                }
                self.publica_pessoas().await;
            }
            "xadrez-state" => {
                if let Some(p) = self.pessoas.get_mut(&de) {
                    p.no_xadrez = msg["active"].as_bool().unwrap_or(false);
                }
                self.publica_pessoas().await;
            }
            "camera-state" => {
                let ativa = msg["active"].as_bool().unwrap_or(false);
                if let Some(p) = self.pessoas.get_mut(&de) {
                    p.com_camera = ativa;
                }
                // People first (see `para_camera`), then close the box.
                self.publica_pessoas().await;
                if !ativa {
                    self.emite(Evento::VideoFechou {
                        dono: de,
                        de_tela: false,
                    })
                    .await;
                }
            }
            "sistema" => {
                if let Some(m) = mensagem_de(&msg) {
                    self.emite(Evento::Chat(Box::new(m))).await;
                }
            }
            "chat" => {
                if let Some(m) = mensagem_de(&msg) {
                    if de == self.meu_id && self.meu_nome != m.autor {
                        self.meu_nome = m.autor.clone();
                        if let Some(eu) = self.pessoas.get_mut(&self.meu_id) {
                            eu.nome = m.autor.clone();
                        }
                        self.publica_pessoas().await;
                    }
                    self.emite(Evento::Chat(Box::new(m))).await;
                }
            }
            "chat-history" => {
                let lista = msg["messages"]
                    .as_array()
                    .map(|a| a.iter().filter_map(mensagem_de).collect())
                    .unwrap_or_default();
                let mais = msg["more"].as_bool().unwrap_or(false);
                self.emite(Evento::Historico(lista, mais)).await;
            }
            "chat-edit" => {
                if let Some(id) = msg["id"].as_str() {
                    let texto = msg["text"].as_str().unwrap_or("").to_string();
                    let editada_em = msg["editedAt"]
                        .as_i64()
                        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
                    let mencoes = msg["mentions"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    let mencoes_uids = msg["mentionUids"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    self.emite(Evento::MensagemEditada {
                        id: id.to_string(),
                        texto,
                        editada_em,
                        mencoes,
                        mencoes_uids,
                    })
                    .await;
                }
            }
            "chat-delete" => {
                if let Some(id) = msg["id"].as_str() {
                    self.emite(Evento::MensagemApagada(id.to_string())).await;
                }
            }
            "chat-react" => {
                if let Some(id) = msg["id"].as_str() {
                    let reacoes: std::collections::HashMap<String, Vec<String>> = msg["reactions"]
                        .as_object()
                        .map(|obj| {
                            obj.iter()
                                .map(|(k, v)| {
                                    let quem = v
                                        .as_array()
                                        .map(|a| {
                                            a.iter()
                                                .filter_map(|x| x.as_str().map(String::from))
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    (k.clone(), quem)
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    self.emite(Evento::ReacoesAtualizadas {
                        id: id.to_string(),
                        reacoes,
                    })
                    .await;
                }
            }
            "chat-pin" => {
                let ids = msg["ids"].as_array().map_or_else(Vec::new, |a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                });
                self.emite(Evento::Fixadas(ids)).await;
            }
            "voto" => {
                if let Some(id) = msg["id"].as_str() {
                    let votos: std::collections::HashMap<String, usize> = msg["votos"]
                        .as_object()
                        .map(|obj| {
                            obj.iter()
                                .filter_map(|(k, v)| {
                                    v.as_u64().map(|idx| (k.clone(), idx as usize))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    self.emite(Evento::Voto {
                        id: id.to_string(),
                        votos,
                    })
                    .await;
                }
            }
            "typing" => {
                let de = msg["from"].as_str().unwrap_or("").to_string();
                let nome = msg["name"].as_str().unwrap_or("Alguém").to_string();
                let digitando = msg["typing"].as_bool().unwrap_or(false);
                if !de.is_empty() && de != self.meu_id {
                    self.emite(Evento::Digitando {
                        de,
                        nome,
                        digitando,
                    })
                    .await;
                }
            }
            "chat-ok" => self.respondida(&msg["nonce"]).await,
            "chat-recusado" => {
                self.respondida(&msg["nonce"]).await;
                let m = if msg["motivo"] == "imagens" {
                    "Muitas imagens seguidas — espere um minuto antes de mandar outra."
                } else {
                    "Devagar: muita mensagem em pouco tempo. Tente de novo em alguns segundos."
                };
                self.emite(Evento::Aviso(m.into())).await;
            }
            "offer" | "answer" => self.sdp(&de, tipo, &msg["sdp"]).await?,
            "ice-candidate" => self.candidato_remoto(&de, &msg["candidate"]).await?,
            "echo-warning" => {
                log::info!("[eco] aviso de eco recebido do servidor (emitido por {de})");
                self.emite(Evento::AvisoDeEco).await;
            }
            "force-mute" => {
                let id = msg["id"].as_str().unwrap_or("");
                let silenciar = msg["muted"].as_bool().unwrap_or(false);
                if id == self.meu_id {
                    self.mudo_forcado = silenciar;
                    if silenciar {
                        self.mudo = true;
                        self.aplica_mic();
                    }
                    self.publica_meu_estado().await;
                } else if let Some(p) = self.pessoas.get_mut(id) {
                    p.mudo_forcado = silenciar;
                    if silenciar {
                        p.mudo = true;
                    }
                    self.publica_pessoas().await;
                }
            }
            "profile" => {
                let id = msg["from"].as_str().unwrap_or(&de);
                if let Some(p) = self.pessoas.get_mut(id) {
                    p.cor = msg["color"].as_str().map(String::from);
                    p.cor_nome = msg["nameColor"].as_str().map(String::from);
                    p.efeito_nome = msg["nameEffect"].as_str().map(String::from);
                    // Foto trocada no meio da chamada (só vem quando mudou).
                    if let Some(a) = msg["avatar"].as_str() {
                        p.avatar = Some(a.to_string());
                    }
                }
                self.publica_pessoas().await;
            }
            "status-state" => {
                let id = msg["from"].as_str().unwrap_or(&de);
                let status = msg["status"].as_str().map(String::from);
                if let Some(p) = self.pessoas.get_mut(id) {
                    p.status = status;
                }
                self.publica_pessoas().await;
            }
            "activity-state" => {
                let id = msg["from"].as_str().unwrap_or(&de);
                let atv: Option<crate::api::Atividade> =
                    serde_json::from_value(msg["atividade"].clone()).ok();
                if let Some(p) = self.pessoas.get_mut(id) {
                    p.atividade = atv;
                }
                self.publica_pessoas().await;
            }
            "kicked" => {
                let motivo = if msg["motivo"].as_str() == Some("removido") {
                    "você foi removido deste grupo".to_string()
                } else {
                    "você foi desconectado desta conversa".to_string()
                };
                bail!("RECUSADA:{motivo}");
            }
            "reacao" => {
                let de_nome = msg["name"].as_str().unwrap_or("Alguém").to_string();
                let emoji = msg["emoji"].as_str().unwrap_or("").to_string();
                if !emoji.is_empty() {
                    self.emite(Evento::ReacaoFlutuante { de: de_nome, emoji })
                        .await;
                }
            }
            "wordle-grupo" => {
                if let Some(dia) = msg["dia"].as_str() {
                    self.emite(Evento::WordleGrupoMudou(dia.to_string())).await;
                }
            }
            "assistindo" => {
                let nome = msg["name"].as_str().unwrap_or("Alguém").to_string();
                let ativo = msg["ativo"].as_bool().unwrap_or(true);
                self.emite(Evento::AlguemAssiste { nome, ativo }).await;
            }
            "cutucada" => {
                let de_nome = msg["name"].as_str().unwrap_or("Alguém").to_string();
                self.emite(Evento::CutucadaRecebida { de_nome }).await;
            }
            "cutucada-enviada" => {
                let para_nome = msg["name"].as_str().unwrap_or("Alguém").to_string();
                self.emite(Evento::CutucadaEnviada { para_nome }).await;
            }
            "som" => {
                let id = msg["id"].as_str().unwrap_or("").to_string();
                let de_id = msg["from"].as_str().unwrap_or(&de).to_string();
                let vol = msg["vol"].as_u64().unwrap_or(40).min(100) as u8;
                if !id.is_empty() {
                    self.emite(Evento::SomRecebido { de_id, id, vol }).await;
                }
            }
            "quadro-estado" => {
                let tracos: Vec<crate::ui::quadro::Traco> =
                    serde_json::from_value(msg["tracos"].clone()).unwrap_or_default();
                self.emite(Evento::QuadroEstado(tracos)).await;
            }
            "quadro" => {
                if let Ok(traco) =
                    serde_json::from_value::<crate::ui::quadro::Traco>(msg["traco"].clone())
                {
                    self.emite(Evento::QuadroTraco(traco)).await;
                }
            }
            "quadro-limpar" => {
                let quem = msg["name"].as_str().unwrap_or("Alguém").to_string();
                self.emite(Evento::QuadroLimpo { quem }).await;
            }
            "roletas" => {
                let roletas: Vec<crate::ui::roleta::Roleta> =
                    serde_json::from_value(msg["roletas"].clone()).unwrap_or_default();
                self.emite(Evento::Roletas(roletas)).await;
            }
            "roleta-resultado" => {
                let id = msg["id"].as_str().unwrap_or("").to_string();
                let indice = msg["indice"].as_u64().unwrap_or(0) as usize;
                let por = msg["por"].as_str().map(String::from);
                if !id.is_empty() {
                    self.emite(Evento::RoletaResultado { id, indice, por })
                        .await;
                }
            }
            _ => {}
        }
        Ok(())
    }

    // --- WebRTC --------------------------------------------------------------

    fn cria_par(&mut self, id: &str, iniciador: bool) -> Result<()> {
        if self.pares.contains_key(id) {
            return Ok(());
        }
        log::info!("[{id}] criando conexão (iniciador={iniciador})");
        let pc = self
            .fabrica
            .create_peer_connection(self.rtc.clone())
            .map_err(|e| anyhow!("create_peer_connection: {e:?}"))?;
        let (alvo, tx) = (id.to_string(), self.tx.clone());
        pc.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx.send(Interno::Candidato(alvo.clone(), c));
        })));
        let (alvo, tx) = (id.to_string(), self.tx.clone());
        pc.on_connection_state_change(Some(Box::new(move |s| {
            let _ = tx.send(Interno::Estado(alvo.clone(), s));
        })));
        let (alvo, tx) = (id.to_string(), self.tx.clone());
        pc.on_track(Some(Box::new(move |t| {
            let _ = tx.send(Interno::Trilha(alvo.clone(), t));
        })));
        let mut remetentes_tela = Vec::new();
        let mut remetentes_camera = Vec::new();
        if let Some(m) = &self.mic {
            let s = pc
                .add_track(MediaStreamTrack::Audio(m.clone()), &[self.id_voz.as_str()])
                .map_err(|e| anyhow!("add_track mic: {e:?}"))?;
            configura_remetente_som(&s, TAXA_DA_VOZ);
        }
        if let Some(c) = &self.camera {
            let ids = [self.id_camera.as_str()];
            if let Ok(s) = pc.add_track(MediaStreamTrack::Video(c.video.clone()), &ids) {
                remetentes_camera.push(s);
            }
        }
        if let Some(t) = &self.tela {
            let ids = [self.id_tela.as_str()];
            if let Ok(s) = pc.add_track(MediaStreamTrack::Video(t.video.clone()), &ids) {
                configura_remetente_tela(&s, t.perfil, 0, 0);
                pc.set_bitrate(BANDA_MINIMA_TELA, BANDA_INICIAL_TELA);
                remetentes_tela.push(s);
            }
            if let Some(a) = &t.audio
                && let Ok(s) = adiciona_em_transceptor_novo(&pc, a, &ids)
            {
                configura_remetente_som(&s, TAXA_DO_SOM_DA_TELA);
                remetentes_tela.push(s);
            }
        }
        let (alvo, tx) = (id.to_string(), self.tx.clone());
        pc.on_negotiation_needed(Some(Box::new(move |_| {
            let _ = tx.send(Interno::Negociar(alvo.clone()));
        })));
        let precisa_renegociar = !iniciador && (self.camera.is_some() || self.tela.is_some());
        self.pares.insert(
            id.to_string(),
            Par {
                pc,
                educado: !iniciador,
                renegociar: precisa_renegociar,
                pendentes: Vec::new(),
                remetentes_tela,
                remetentes_camera,
                trilhas_voz: Vec::new(),
                trilhas_tela: Vec::new(),
                leitores: Vec::new(),
                escada_bitrate: EscadaBitrate::default(),
                reducao_fps: 0,
                amostras_fps_baixo: 0,
                amostras_fps_bom: 0,
                ultimo_envio: None,
                ultimo_inbound: None,
            },
        );
        if iniciador {
            let _ = self.tx.send(Interno::Negociar(id.to_string()));
        }
        Ok(())
    }

    fn trilha_remota(&mut self, id: &str, t: TrackEvent) {
        let de_tela = t.streams.iter().any(|s| {
            let sid = s.id();
            sid.starts_with("lincast-tela-") || self.telas_anunciadas.contains(&sid)
        });
        log::info!(
            "[{id}] trilha recebida: {} (de_tela={de_tela})",
            match &t.track {
                MediaStreamTrack::Video(_) => "vídeo",
                MediaStreamTrack::Audio(_) => "áudio",
            }
        );
        match t.track {
            MediaStreamTrack::Video(video) => {
                let dono = id.to_string();
                let mut saida = self.saida.clone();
                let assistidas = self.telas_assistidas.clone();
                let leitor = tokio::spawn(async move {
                    let mut fluxo = NativeVideoStream::new(video);
                    // Each RGBA frame is large: skip bursts. The gap has to stay well
                    // under 16 ms, or the jitter of a 60 fps stream loses frames.
                    let mut ultimo = std::time::Instant::now() - Duration::from_secs(1);
                    let mut primeiro_quadro = false;
                    // Frame counts for the log: decoded by libwebrtc, sent to the UI.
                    let (mut recebidos, mut enviados) = (0u32, 0u32);
                    let mut desde = std::time::Instant::now();
                    while let Some(q) = fluxo.next().await {
                        recebidos += 1;
                        if desde.elapsed() >= Duration::from_secs(30) {
                            let s = desde.elapsed().as_secs_f32();
                            log::info!(
                                "[{dono}] vídeo (de_tela={de_tela}): {:.0} fps recebidos, {:.0} para a tela, {:.0} exibidos (todos), maior pausa {} ms",
                                recebidos as f32 / s,
                                enviados as f32 / s,
                                crate::ui::video::exibidos_desde_ultima_leitura() as f32 / s,
                                crate::ui::video::maior_pausa_desde_ultima_leitura().as_millis(),
                            );
                            (recebidos, enviados) = (0, 0);
                            desde = std::time::Instant::now();
                        }
                        if ultimo.elapsed() < Duration::from_millis(6) {
                            continue;
                        }
                        // An unwatched screen shows a grey tile: converting
                        // ~8 MB per frame for it was wasted CPU and GPU upload.
                        // One frame a second still goes, so the tile exists even
                        // if a frame is dropped on the way to the interface.
                        if de_tela
                            && !assistidas.lock().unwrap().contains(&dono)
                            && ultimo.elapsed() < Duration::from_secs(1)
                        {
                            continue;
                        }
                        ultimo = std::time::Instant::now();
                        let (w, h) = (q.buffer.width(), q.buffer.height());
                        if w == 0 || h == 0 {
                            continue;
                        }
                        if !primeiro_quadro {
                            primeiro_quadro = true;
                            log::info!(
                                "[{dono}] primeiro quadro de vídeo: {w}x{h} (de_tela={de_tela})"
                            );
                        }
                        let mut rgba = vec![0u8; (w * h * 4) as usize];
                        q.buffer.to_argb(
                            VideoFormatType::ABGR,
                            &mut rgba,
                            w * 4,
                            w as i32,
                            h as i32,
                        );
                        let quadro = Quadro {
                            dono: dono.clone(),
                            de_tela,
                            largura: w,
                            altura: h,
                            rgba,
                        };
                        // try_send: if the UI is busy the frame is dropped. Awaiting here
                        // let the unbounded capture queue grow until the system ran out of memory.
                        match saida.try_send(Evento::Quadro(quadro)) {
                            Ok(()) => enviados += 1,
                            Err(e) if e.is_disconnected() => break,
                            Err(_) => {}
                        }
                    }
                });
                if let Some(par) = self.pares.get_mut(id) {
                    par.leitores.push(leitor);
                }
            }
            MediaStreamTrack::Audio(audio) => {
                if let Some(par) = self.pares.get_mut(id) {
                    if de_tela {
                        par.trilhas_tela.push(audio);
                    } else {
                        par.trilhas_voz.push(audio.clone());
                        let stream = libwebrtc::audio_stream::native::NativeAudioStream::new(
                            audio, 48000, 1,
                        );
                        let tx = self.tx.clone();
                        let alvo = id.to_string();
                        let monitor = tokio::spawn(async move {
                            use futures_util::StreamExt;
                            let mut stream = stream;
                            let mut ultimo = tokio::time::Instant::now();
                            let mut acumulado: f32 = 0.0;
                            let mut estado_anterior = false;
                            let mut ultimo_som = tokio::time::Instant::now();
                            while let Some(frame) = stream.next().await {
                                let mut max_abs: f32 = 0.0;
                                for &s in frame.data.iter() {
                                    let v = (s as f32).abs() / 32768.0;
                                    if v > max_abs {
                                        max_abs = v;
                                    }
                                }
                                if max_abs > acumulado {
                                    acumulado = max_abs;
                                }
                                if ultimo.elapsed() >= std::time::Duration::from_millis(100) {
                                    let nivel = (acumulado.sqrt() * 100.0).clamp(0.0, 100.0);
                                    acumulado = 0.0;
                                    ultimo = tokio::time::Instant::now();
                                    if nivel > 12.0 {
                                        ultimo_som = tokio::time::Instant::now();
                                        if !estado_anterior {
                                            estado_anterior = true;
                                            let _ = tx.send(Interno::Falando(alvo.clone(), true));
                                        }
                                    } else if estado_anterior
                                        && ultimo_som.elapsed()
                                            >= std::time::Duration::from_millis(250)
                                    {
                                        estado_anterior = false;
                                        let _ = tx.send(Interno::Falando(alvo.clone(), false));
                                    }
                                    let _ = tx.send(Interno::NivelRemoto(alvo.clone(), nivel));
                                }
                            }
                            let _ = tx.send(Interno::Falando(alvo, false));
                        });
                        par.leitores.push(monitor);
                    }
                }
                self.aplica_volume(id);
            }
        }
    }

    async fn oferece(&mut self, id: &str) -> Result<()> {
        let Some(par) = self.pares.get_mut(id) else {
            return Ok(());
        };
        if par.educado && par.pc.current_remote_description().is_none() {
            par.renegociar = true;
            return Ok(());
        }
        if par.pc.signaling_state() != SignalingState::Stable {
            par.renegociar = true;
            return Ok(());
        }
        par.renegociar = false;
        let pc = par.pc.clone();
        let oferta = pc
            // `OfferOptions::default()` manda offerToReceive* = false, e no
            // WebRTC isso ainda tem o efeito legado de rebaixar as linhas
            // existentes pra "só envia": o microfone saía e nada chegava.
            .create_offer(OfferOptions {
                offer_to_receive_audio: true,
                offer_to_receive_video: true,
                ..Default::default()
            })
            .await
            .map_err(|e| anyhow!("[{id}] create_offer: {e:?}"))?;
        let remota = pc.current_remote_description().map(|r| r.to_string());
        let oferta = pede_estereo_da_tela(oferta, &remota.unwrap_or_default(), SdpType::Offer);
        pc.set_local_description(oferta.clone())
            .await
            .map_err(|e| anyhow!("[{id}] set_local(offer): {e:?}"))?;
        log::info!("[{id}] oferta enviada: {}", resumo_sdp(&oferta.to_string()));
        self.envia(json!({ "type": "offer", "to": id, "sdp": { "type": "offer", "sdp": oferta.to_string() } }));
        Ok(())
    }

    async fn sdp(&mut self, id: &str, tipo: &str, sdp: &Value) -> Result<()> {
        if !self.na_chamada {
            return Ok(());
        }
        if !self.pares.contains_key(id) {
            self.cria_par(id, false)?;
        }
        let texto = sdp["sdp"].as_str().context("sdp sem texto")?;
        log::info!("[{id}] {tipo} recebida: {}", resumo_sdp(texto));
        let (pc, educado) = {
            let par = &self.pares[id];
            (par.pc.clone(), par.educado)
        };
        let colisao = tipo == "offer" && pc.signaling_state() != SignalingState::Stable;
        if colisao && !educado {
            return Ok(());
        }
        if colisao {
            let rb = SessionDescription::parse("", SdpType::Rollback)
                .map_err(|e| anyhow!("rollback: {e:?}"))?;
            pc.set_local_description(rb)
                .await
                .map_err(|e| anyhow!("[{id}] rollback: {e:?}"))?;
        }
        let tipo_sdp = if tipo == "offer" {
            SdpType::Offer
        } else {
            SdpType::Answer
        };
        let desc = SessionDescription::parse(texto, tipo_sdp)
            .map_err(|e| anyhow!("[{id}] SDP inválido: {e:?}"))?;
        pc.set_remote_description(desc)
            .await
            .map_err(|e| anyhow!("[{id}] set_remote({tipo}): {e:?}"))?;
        let pendentes = self
            .pares
            .get_mut(id)
            .map(|p| std::mem::take(&mut p.pendentes))
            .unwrap_or_default();
        for c in pendentes {
            let _ = pc.add_ice_candidate(c).await;
        }
        if tipo == "offer" {
            let resposta = pc
                .create_answer(AnswerOptions::default())
                .await
                .map_err(|e| anyhow!("[{id}] create_answer: {e:?}"))?;
            let resposta = pede_estereo_da_tela(resposta, texto, SdpType::Answer);
            pc.set_local_description(resposta.clone())
                .await
                .map_err(|e| anyhow!("[{id}] set_local(answer): {e:?}"))?;
            log::info!(
                "[{id}] resposta enviada: {}",
                resumo_sdp(&resposta.to_string())
            );
            self.envia(json!({ "type": "answer", "to": id, "sdp": { "type": "answer", "sdp": resposta.to_string() } }));
        }
        if self.pares.get(id).is_some_and(|p| p.renegociar) {
            let _ = self.tx.send(Interno::Negociar(id.to_string()));
        }
        Ok(())
    }

    async fn candidato_remoto(&mut self, id: &str, c: &Value) -> Result<()> {
        let Some(par) = self.pares.get_mut(id) else {
            return Ok(());
        };
        let cand = c["candidate"].as_str().unwrap_or("");
        if cand.is_empty() {
            return Ok(());
        }
        let candidato = IceCandidate::parse(
            c["sdpMid"].as_str().unwrap_or("0"),
            c["sdpMLineIndex"].as_i64().unwrap_or(0) as i32,
            cand,
        )
        .map_err(|e| anyhow!("[{id}] candidato inválido: {e:?}"))?;
        if par.pc.current_remote_description().is_none() {
            par.pendentes.push(candidato);
            return Ok(());
        }
        let pc = par.pc.clone();
        let _ = pc.add_ice_candidate(candidato).await;
        Ok(())
    }
}

// --- áudio dos apps (processo linchat-audio) --------------------------------

const TAXA: u32 = 48_000;
const CANAIS: u32 = 2;

/// Goes with the programs of a stream (like `*`, all of them): no Discord.
pub const SEM_DISCORD: &str = "-discord";

/// `fonte`: keep feeding the source of a stream that is already going.
fn inicia_audio_de_apps(
    apps: &[String],
    fonte: Option<NativeAudioSource>,
    n_ajudante: u64,
    tx: mpsc::UnboundedSender<Interno>,
) -> Result<(NativeAudioSource, Ajudante)> {
    let Some(bin) = crate::portal_tela::acha_linchat_audio() else {
        bail!("o som da transmissão precisa do linchat-audio, que não foi achado: reinstale o app");
    };
    let mut args = vec!["capturar".to_string()];
    if apps.iter().any(|a| a == "*") {
        args.push("--todos".into());
    } else {
        for a in apps.iter().filter(|a| *a != SEM_DISCORD) {
            args.push("--app".into());
            args.push(a.clone());
        }
    }
    if apps.iter().any(|a| a == SEM_DISCORD) {
        args.push("--sem-discord".into());
    }
    args.push("--excluir-pid".into());
    args.push(std::process::id().to_string());
    let mut filho = tokio::process::Command::new(bin)
        .args(&args)
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut stdout = filho.stdout.take().context("stdout do linchat-audio")?;
    // Áudio de tela com os processamentos de voz DESLIGADOS (destroem música).
    let fonte = fonte.unwrap_or_else(|| {
        NativeAudioSource::new(
            AudioSourceOptions {
                echo_cancellation: false,
                noise_suppression: false,
                auto_gain_control: false,
            },
            TAXA,
            CANAIS,
            0,
        )
    });
    let destino = fonte.clone();
    let leitor = tokio::spawn(async move {
        let mut bytes = vec![0u8; (TAXA / 100 * CANAIS * 2) as usize];
        let mut quadro = AudioFrame::new(TAXA, CANAIS, TAXA / 100);
        while stdout.read_exact(&mut bytes).await.is_ok() {
            for (s, b) in quadro
                .data
                .to_mut()
                .iter_mut()
                .zip(bytes.as_chunks::<2>().0)
            {
                *s = i16::from_le_bytes(*b);
            }
            let _ = destino.capture_frame(&quadro).await;
        }
        avisa_parada(n_ajudante, tx).await;
    });
    Ok((fonte, Ajudante::novo(n_ajudante, leitor, filho)))
}

/// The pause keeps a helper that dies at once from being restarted in a loop.
async fn avisa_parada(n: u64, tx: mpsc::UnboundedSender<Interno>) {
    tokio::time::sleep(Duration::from_secs(1)).await;
    let _ = tx.send(Interno::AjudanteParou(n));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_text_is_a_message() {
        let v = json!({ "id": "a", "name": "Ana", "arquivo": { "id": "f", "nome": "x.zip", "tam": 3 } });
        let m = mensagem_de(&v).expect("shown");
        assert_eq!(m.extra.arquivo.unwrap().nome, "x.zip");
        assert!(mensagem_de(&json!({ "id": "a", "name": "Ana" })).is_none());
    }

    #[test]
    fn the_mirror_flips_each_line() {
        let q = Quadro {
            dono: String::new(),
            de_tela: false,
            largura: 2,
            altura: 2,
            rgba: (0..16).collect(),
        };
        assert_eq!(
            q.no_espelho().rgba,
            [4, 5, 6, 7, 0, 1, 2, 3, 12, 13, 14, 15, 8, 9, 10, 11]
        );
    }

    /// Oferta de `de`, resposta de `para`.
    async fn negocia_teste(de: &PeerConnection, para: &PeerConnection) {
        let oferta = de
            .create_offer(opcoes_de_oferta_teste())
            .await
            .expect("offer");
        de.set_local_description(oferta.clone())
            .await
            .expect("local");
        para.set_remote_description(oferta).await.expect("remota");
        let resposta = para
            .create_answer(AnswerOptions::default())
            .await
            .expect("answer");
        para.set_local_description(resposta.clone())
            .await
            .expect("local");
        de.set_remote_description(resposta).await.expect("remota");
    }

    /// What the viewer gets of a stream's sound: rate sent and how much of the
    /// right channel leaks into the left. `ANTIGO=1`: as in 0.3.1.
    /// `cargo test -p linchat som_da_transmissao -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn som_da_transmissao_em_estereo() {
        let antigo = std::env::var_os("ANTIGO").is_some();
        let fabrica = PeerConnectionFactory::default();
        let a = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .unwrap();
        let b = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .unwrap();
        let (tx_a, mut rx_a) = mpsc::unbounded_channel();
        let (tx_b, mut rx_b) = mpsc::unbounded_channel();
        a.on_ice_candidate(Some(Box::new(move |c| drop(tx_a.send(c)))));
        b.on_ice_candidate(Some(Box::new(move |c| drop(tx_b.send(c)))));
        let (tx_t, mut rx_t) = mpsc::unbounded_channel();
        b.on_track(Some(Box::new(move |t| drop(tx_t.send(t)))));

        let fonte = NativeAudioSource::new(AudioSourceOptions::default(), TAXA, CANAIS, 0);
        let som = fabrica.create_audio_track("som", fonte.clone());
        let s = adiciona_em_transceptor_novo(&a, &som, &["lincast-tela-x"]).unwrap();
        if !antigo {
            configura_remetente_som(&s, TAXA_DO_SOM_DA_TELA);
        }

        let oferta = a.create_offer(opcoes_de_oferta_teste()).await.unwrap();
        a.set_local_description(oferta.clone()).await.unwrap();
        b.set_remote_description(oferta.clone()).await.unwrap();
        let mut resposta = b.create_answer(AnswerOptions::default()).await.unwrap();
        if !antigo {
            resposta = pede_estereo_da_tela(resposta, &oferta.to_string(), SdpType::Answer);
        }
        b.set_local_description(resposta.clone()).await.unwrap();
        a.set_remote_description(resposta).await.unwrap();
        let (a2, b2) = (a.clone(), b.clone());
        tokio::spawn(async move {
            while let Some(c) = rx_a.recv().await {
                let _ = b2.add_ice_candidate(c).await;
            }
        });
        tokio::spawn(async move {
            while let Some(c) = rx_b.recv().await {
                let _ = a2.add_ice_candidate(c).await;
            }
        });
        tokio::spawn(async move {
            let mut i = 0u32;
            let mut ritmo = tokio::time::interval(Duration::from_millis(10));
            loop {
                ritmo.tick().await;
                let mut q = AudioFrame::new(TAXA, CANAIS, TAXA / 100);
                for par in q.data.to_mut().chunks_mut(2) {
                    let t = i as f32 / TAXA as f32 * std::f32::consts::TAU;
                    par[0] = ((t * 440.0).sin() * 8000.0) as i16;
                    par[1] = ((t * 3000.0).sin() * 8000.0) as i16;
                    i += 1;
                }
                let _ = fonte.capture_frame(&q).await;
            }
        });
        let MediaStreamTrack::Audio(recebida) = rx_t.recv().await.unwrap().track else {
            panic!("sem som");
        };
        let mut fluxo = libwebrtc::audio_stream::native::NativeAudioStream::new(recebida, 48000, 2);
        let bytes = async || -> u64 {
            let l = a.get_stats().await.unwrap();
            l.iter()
                .find_map(|r| match r {
                    libwebrtc::stats::RtcStats::OutboundRtp(o) => Some(o.sent.bytes_sent),
                    _ => None,
                })
                .unwrap_or(0)
        };
        tokio::time::sleep(Duration::from_secs(3)).await;
        while tokio::time::timeout(Duration::from_millis(1), fluxo.next())
            .await
            .is_ok()
        {}
        let antes = bytes().await;
        let (mut esq, mut dir) = (Vec::new(), Vec::new());
        while esq.len() < 48_000 * 2 {
            let q = fluxo.next().await.unwrap();
            for p in q.data.chunks(2) {
                esq.push(f64::from(p[0]));
                dir.push(f64::from(p[1]));
            }
        }
        let kbps = (bytes().await - antes) as f64 * 8.0 / 2.0 / 1000.0;
        // Strength of one tone in a channel (Goertzel by hand).
        let tom = |d: &[f64], hz: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, x) in d.iter().enumerate() {
                let f = std::f64::consts::TAU * hz * i as f64 / 48_000.0;
                re += x * f.cos();
                im += x * f.sin();
            }
            (re * re + im * im).sqrt() * 2.0 / d.len() as f64
        };
        let (certo, vazou) = (tom(&esq, 440.0), tom(&esq, 3000.0));
        println!(
            "{kbps:.0} kbps; esquerda: 440 Hz {certo:.0}, 3 kHz {vazou:.0}; direita: 3 kHz {:.0}",
            tom(&dir, 3000.0)
        );
        if !antigo {
            assert!(kbps > 100.0 && vazou < certo * 0.1);
        }
    }

    /// As mesmas opções de oferta do app (`negocia`).
    fn opcoes_de_oferta_teste() -> OfferOptions {
        OfferOptions {
            offer_to_receive_audio: true,
            offer_to_receive_video: true,
            ..Default::default()
        }
    }

    /// Trilha de vídeo de tela (sem quadros: só ocupa o transceptor como no app).
    fn video_de_tela_teste(fabrica: &PeerConnectionFactory, rotulo: &str) -> MediaStreamTrack {
        let fonte = libwebrtc::video_source::native::NativeVideoSource::new(
            libwebrtc::video_source::VideoResolution {
                width: 1280,
                height: 720,
            },
            true,
        );
        MediaStreamTrack::Video(fabrica.create_video_track(rotulo, fonte))
    }

    fn fonte_de_apps_teste() -> NativeAudioSource {
        NativeAudioSource::new(
            AudioSourceOptions {
                echo_cancellation: false,
                noise_suppression: false,
                auto_gain_control: false,
            },
            TAXA,
            CANAIS,
            0,
        )
    }

    /// Diagnóstico do anel verde do próprio avatar (2026-10-18): uma trilha
    /// local do microfone escutada pelo app recebe 0 quadros, sozinha
    /// (`SO_MONITOR=1`), com chamada local ou sendo a própria trilha enviada
    /// (`NA_ENVIADA=1`); o `audioLevel` do `media-source` no `getStats` mede,
    /// inclusive com a trilha desligada. Fale durante o teste.
    /// `cargo test -p linchat monitor_mic_real -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn monitor_mic_real() {
        use futures_util::StreamExt;
        let fabrica = PeerConnectionFactory::default();
        assert!(fabrica.acquire_platform_adm(), "sem ADM da plataforma");
        fabrica.set_adm_recording_enabled(true);
        fabrica.set_adm_playout_enabled(true);
        let mut _pcs = Vec::new();
        let mut enviada = None;
        if std::env::var_os("SO_MONITOR").is_none() {
            let a = fabrica
                .create_peer_connection(RtcConfiguration::default())
                .expect("pc a");
            let b = fabrica
                .create_peer_connection(RtcConfiguration::default())
                .expect("pc b");
            let (tx_a, mut rx_a) = tokio::sync::mpsc::unbounded_channel();
            let (tx_b, mut rx_b) = tokio::sync::mpsc::unbounded_channel();
            a.on_ice_candidate(Some(Box::new(move |c| {
                let _ = tx_a.send(c);
            })));
            b.on_ice_candidate(Some(Box::new(move |c| {
                let _ = tx_b.send(c);
            })));
            let (a2, b2) = (a.clone(), b.clone());
            tokio::spawn(async move {
                while let Some(c) = rx_a.recv().await {
                    let _ = b2.add_ice_candidate(c).await;
                }
            });
            tokio::spawn(async move {
                while let Some(c) = rx_b.recv().await {
                    let _ = a2.add_ice_candidate(c).await;
                }
            });
            let mic = fabrica.create_device_audio_track("mic-a");
            a.add_track(MediaStreamTrack::Audio(mic.clone()), &["voz-a".to_string()])
                .expect("mic a");
            negocia_teste(&a, &b).await;
            tokio::time::sleep(Duration::from_secs(2)).await;
            println!("conexão: {:?}", a.connection_state());
            for i in 0..10 {
                if i == 5 {
                    mic.set_enabled(false);
                    println!("mic desligado");
                }
                if let Ok(st) = a.get_stats().await {
                    for r in st {
                        if let libwebrtc::stats::RtcStats::MediaSource(m) = r
                            && m.source.kind == "audio"
                        {
                            println!(
                                "media-source {}: nível {:.4} energia {:.4}",
                                m.source.track_identifier,
                                m.audio.audio_level,
                                m.audio.total_audio_energy
                            );
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            enviada = Some(mic);
            _pcs.push(a);
            _pcs.push(b);
        }
        // `NA_ENVIADA=1`: mede a própria trilha que vai na chamada.
        let track = match enviada {
            Some(m) if std::env::var_os("NA_ENVIADA").is_some() => m,
            _ => fabrica.create_device_audio_track("linchat-monitor-mic"),
        };
        let mut stream = libwebrtc::audio_stream::native::NativeAudioStream::new(track, 48000, 1);
        let (mut quadros, mut pico) = (0u32, 0f32);
        let _ = tokio::time::timeout(Duration::from_secs(4), async {
            while let Some(f) = stream.next().await {
                quadros += 1;
                for &s in f.data.iter() {
                    pico = pico.max((s as f32).abs() / 32768.0);
                }
            }
        })
        .await;
        println!("monitor: {quadros} quadros, pico {pico:.4}");
    }

    /// Reprodução dos itens 4 e 5 (crash ao transmitir com som): duas
    /// pontas com microfone do ADM e, depois de conectadas, o som dos apps
    /// entrando por renegociação, como no app. Core dump real (2026-10-18):
    /// `audio_send_stream.cc:404 Check failed: !race_checker.RaceDetected()`
    /// com a thread de gravação do Pulse (`AudioTransportImpl`) de um lado e
    /// o `capture_frame` do som dos apps do outro, no mesmo `AudioSendStream`.
    /// `CENARIO=sequencial` (A transmite, depois B) e `CENARIO=colisao` (os
    /// dois juntos, com rollback) caíam; `antes`, `renegocia` e `rollback`
    /// não. Por padrão usa a correção (`adiciona_em_transceptor_novo`); `ANTIGO=1`
    /// usa o `add_track` de antes. `SEM_ADM=1` desliga a gravação do ADM.
    /// `cargo test -p linchat corrida_adm -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn corrida_adm_com_som_de_apps() {
        let cenario = std::env::var("CENARIO").unwrap_or_else(|_| "renegocia".into());
        println!("cenário: {cenario}");
        let fabrica = PeerConnectionFactory::default();
        assert!(fabrica.acquire_platform_adm(), "sem ADM da plataforma");
        // Igual ao `entra_na_chamada` (o padrão é não gravar).
        fabrica.set_adm_recording_enabled(std::env::var_os("SEM_ADM").is_none());
        fabrica.set_adm_playout_enabled(true);
        let a = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .expect("pc a");
        let b = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .expect("pc b");
        let (tx_a, mut rx_a) = tokio::sync::mpsc::unbounded_channel();
        let (tx_b, mut rx_b) = tokio::sync::mpsc::unbounded_channel();
        a.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx_a.send(c);
        })));
        b.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx_b.send(c);
        })));
        let (tx_estado, mut rx_estado) = tokio::sync::mpsc::unbounded_channel();
        a.on_connection_state_change(Some(Box::new(move |e| {
            let _ = tx_estado.send(e);
        })));
        let (a2, b2) = (a.clone(), b.clone());
        tokio::spawn(async move {
            while let Some(c) = rx_a.recv().await {
                let _ = b2.add_ice_candidate(c).await;
            }
        });
        tokio::spawn(async move {
            while let Some(c) = rx_b.recv().await {
                let _ = a2.add_ice_candidate(c).await;
            }
        });

        // Microfone dos dois lados, como na chamada.
        let mic_a = fabrica.create_device_audio_track("mic-a");
        let mic_b = fabrica.create_device_audio_track("mic-b");
        a.add_track(MediaStreamTrack::Audio(mic_a), &["voz-a".to_string()])
            .expect("mic a");
        b.add_track(MediaStreamTrack::Audio(mic_b), &["voz-b".to_string()])
            .expect("mic b");
        let fonte_a = fonte_de_apps_teste();
        let fonte_b = fonte_de_apps_teste();
        let apps_a = fabrica.create_audio_track("apps-a", fonte_a.clone());
        let apps_b = fabrica.create_audio_track("apps-b", fonte_b.clone());
        // Como o app põe o som dos apps; `ANTIGO=1` volta ao `add_track` (o bug).
        let antigo = std::env::var_os("ANTIGO").is_some();
        let poe_apps = |pc: &PeerConnection, t: &RtcAudioTrack, id: &str| {
            if antigo {
                pc.add_track(MediaStreamTrack::Audio(t.clone()), &[id.to_string()])
                    .expect("apps (add_track)");
            } else {
                adiciona_em_transceptor_novo(pc, t, &[id]).expect("apps (transceptor novo)");
            }
        };
        if cenario == "antes" {
            a.add_track(
                video_de_tela_teste(&fabrica, "video-a"),
                &["tela-a".to_string()],
            )
            .expect("video a");
            poe_apps(&a, &apps_a, "tela-a");
        }
        negocia_teste(&a, &b).await;
        tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(e) = rx_estado.recv().await {
                println!("conexão: {e:?}");
                if e == PeerConnectionState::Connected {
                    break;
                }
            }
        })
        .await
        .expect("as duas pontas não conectaram");

        match cenario.as_str() {
            "antes" => {}
            "colisao" => {
                // Os dois começam a transmitir juntos: duas ofertas cruzadas.
                a.add_track(
                    video_de_tela_teste(&fabrica, "video-a"),
                    &["tela-a".to_string()],
                )
                .expect("video a");
                poe_apps(&a, &apps_a, "tela-a");
                b.add_track(
                    video_de_tela_teste(&fabrica, "video-b"),
                    &["tela-b".to_string()],
                )
                .expect("video b");
                poe_apps(&b, &apps_b, "tela-b");
                let oferta_a = a
                    .create_offer(opcoes_de_oferta_teste())
                    .await
                    .expect("offer a");
                a.set_local_description(oferta_a.clone())
                    .await
                    .expect("local a");
                let oferta_b = b
                    .create_offer(opcoes_de_oferta_teste())
                    .await
                    .expect("offer b");
                b.set_local_description(oferta_b).await.expect("local b");
                // B é o educado: desfaz a própria oferta e aceita a de A.
                let rb = SessionDescription::parse("", SdpType::Rollback).expect("rollback");
                b.set_local_description(rb).await.expect("rollback b");
                b.set_remote_description(oferta_a).await.expect("remota b");
                let resposta = b
                    .create_answer(AnswerOptions::default())
                    .await
                    .expect("answer b");
                b.set_local_description(resposta.clone())
                    .await
                    .expect("local b");
                a.set_remote_description(resposta).await.expect("remota a");
                // E renegocia a trilha que ficou pendente.
                negocia_teste(&b, &a).await;
            }
            "sequencial" => {
                // A transmite primeiro; depois B transmite (sem colisão).
                a.add_track(
                    video_de_tela_teste(&fabrica, "video-a"),
                    &["tela-a".to_string()],
                )
                .expect("video a");
                poe_apps(&a, &apps_a, "tela-a");
                negocia_teste(&a, &b).await;
                b.add_track(
                    video_de_tela_teste(&fabrica, "video-b"),
                    &["tela-b".to_string()],
                )
                .expect("video b");
                poe_apps(&b, &apps_b, "tela-b");
                negocia_teste(&b, &a).await;
            }
            "rollback" => {
                // Só o rollback: B oferece com a tela, desfaz e renegocia.
                b.add_track(
                    video_de_tela_teste(&fabrica, "video-b"),
                    &["tela-b".to_string()],
                )
                .expect("video b");
                poe_apps(&b, &apps_b, "tela-b");
                let oferta_b = b
                    .create_offer(opcoes_de_oferta_teste())
                    .await
                    .expect("offer b");
                b.set_local_description(oferta_b).await.expect("local b");
                let rb = SessionDescription::parse("", SdpType::Rollback).expect("rollback");
                b.set_local_description(rb).await.expect("rollback b");
                negocia_teste(&b, &a).await;
            }
            _ => {
                a.add_track(
                    video_de_tela_teste(&fabrica, "video-a"),
                    &["tela-a".to_string()],
                )
                .expect("video a");
                poe_apps(&a, &apps_a, "tela-a");
                negocia_teste(&a, &b).await;
            }
        }
        println!("negociado; empurrando o som dos apps por 20 s");

        let empurra = |fonte: NativeAudioSource| async move {
            let quadro = AudioFrame::new(TAXA, CANAIS, TAXA / 100);
            let mut ritmo = tokio::time::interval(Duration::from_millis(10));
            let fim = std::time::Instant::now() + Duration::from_secs(20);
            let mut n = 0u32;
            while std::time::Instant::now() < fim {
                ritmo.tick().await;
                let _ = fonte.capture_frame(&quadro).await;
                n += 1;
            }
            n
        };
        let (na, nb) = tokio::join!(
            tokio::spawn(empurra(fonte_a)),
            tokio::spawn(empurra(fonte_b))
        );
        println!(
            "sem crash: {} + {} quadros de som de apps em 20 s",
            na.unwrap_or(0),
            nb.unwrap_or(0)
        );
    }

    #[test]
    fn escada_bitrate_fracoes_e_piso() {
        let escada = EscadaBitrate::default();
        // Degrau 0: 100%
        assert_eq!(escada.bitrate_atual(2_500_000), 2_500_000);
        assert_eq!(escada.bitrate_atual(1_200_000), 1_200_000);
        assert_eq!(escada.bitrate_atual(4_000_000), 4_000_000);

        // Degrau 1: 50%
        let escada = EscadaBitrate {
            degrau: 1,
            amostras_boas: 0,
        };
        assert_eq!(escada.bitrate_atual(2_500_000), 1_250_000);

        // Degrau 2: 25%
        let escada = EscadaBitrate {
            degrau: 2,
            amostras_boas: 0,
        };
        assert_eq!(escada.bitrate_atual(2_500_000), 625_000);

        // Degrau 3: 12% (ou piso mínimo de 200 kbps)
        let escada = EscadaBitrate {
            degrau: 3,
            amostras_boas: 0,
        };
        assert_eq!(escada.bitrate_atual(2_500_000), 300_000);
        // Teto de 1.2M com 12% daria 144_000, mas o piso é 200_000
        assert_eq!(escada.bitrate_atual(1_200_000), BITRATE_MINIMO);
    }

    #[test]
    fn escada_bitrate_maquina_de_estados() {
        let mut escada = EscadaBitrate::default();
        assert_eq!(escada.degrau, 0);

        // Conexão ruim desce imediatamente
        assert!(escada.atualiza("ruim"));
        assert_eq!(escada.degrau, 1);
        assert_eq!(escada.amostras_boas, 0);

        // Outra amostra ruim desce mais um
        assert!(escada.atualiza("ruim"));
        assert_eq!(escada.degrau, 2);

        // Amostra média segura onde está
        assert!(!escada.atualiza("media"));
        assert_eq!(escada.degrau, 2);
        assert_eq!(escada.amostras_boas, 0);

        // Amostras boas: só sobe no 4º ciclo consecutivo
        assert!(!escada.atualiza("boa"));
        assert_eq!(escada.degrau, 2);
        assert_eq!(escada.amostras_boas, 1);

        assert!(!escada.atualiza("boa"));
        assert_eq!(escada.amostras_boas, 2);

        assert!(!escada.atualiza("boa"));
        assert_eq!(escada.amostras_boas, 3);

        // 4ª amostra boa: sobe um degrau
        assert!(escada.atualiza("boa"));
        assert_eq!(escada.degrau, 1);
        assert_eq!(escada.amostras_boas, 0);

        // Ruim desce logo de volta
        assert!(escada.atualiza("ruim"));
        assert_eq!(escada.degrau, 2);

        // Desce até o limite 3 e não passa dele
        assert!(escada.atualiza("ruim"));
        assert_eq!(escada.degrau, 3);
        assert!(!escada.atualiza("ruim"));
        assert_eq!(escada.degrau, 3);

        // Reiniciar zera tudo
        escada.reinicia();
        assert_eq!(escada.degrau, 0);
        assert_eq!(escada.amostras_boas, 0);
    }

    #[test]
    fn classificacao_de_conexao() {
        assert_eq!(classifica_conexao(None, None), "indefinido");
        assert_eq!(classifica_conexao(Some(0.005), Some(50)), "boa");
        assert_eq!(classifica_conexao(Some(0.03), Some(60)), "media");
        assert_eq!(classifica_conexao(Some(0.01), Some(200)), "media");
        assert_eq!(classifica_conexao(Some(0.09), Some(50)), "ruim");
        assert_eq!(classifica_conexao(Some(0.01), Some(400)), "ruim");
    }

    /// Troca de microfone no meio da chamada, com o mesmo caminho do app:
    /// a interface salvava a escolha enumerando com uma fábrica avulsa (outro
    /// ADM da plataforma) e o ator para/troca/religa a gravação e troca a
    /// trilha do remetente. `SEM_AVULSO=1` pula a fábrica avulsa; `ANTIGO=1`
    /// procura o remetente por `sender.track()` (o crash: SIGSEGV 3 de 3).
    /// `cargo test -p linchat troca_mic_na_chamada -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn troca_mic_na_chamada() {
        let fabrica = PeerConnectionFactory::default();
        assert!(fabrica.acquire_platform_adm(), "sem ADM da plataforma");
        fabrica.set_adm_recording_enabled(true);
        fabrica.set_adm_playout_enabled(true);
        let a = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .expect("pc a");
        let b = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .expect("pc b");
        let (tx_a, mut rx_a) = tokio::sync::mpsc::unbounded_channel();
        let (tx_b, mut rx_b) = tokio::sync::mpsc::unbounded_channel();
        a.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx_a.send(c);
        })));
        b.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx_b.send(c);
        })));
        let (tx_estado, mut rx_estado) = tokio::sync::mpsc::unbounded_channel();
        a.on_connection_state_change(Some(Box::new(move |e| {
            let _ = tx_estado.send(e);
        })));
        let (a2, b2) = (a.clone(), b.clone());
        tokio::spawn(async move {
            while let Some(c) = rx_a.recv().await {
                let _ = b2.add_ice_candidate(c).await;
            }
        });
        tokio::spawn(async move {
            while let Some(c) = rx_b.recv().await {
                let _ = a2.add_ice_candidate(c).await;
            }
        });
        let mic_a = fabrica.create_device_audio_track("mic-a");
        let mic_b = fabrica.create_device_audio_track("mic-b");
        let remetente_a = a
            .add_track(
                MediaStreamTrack::Audio(mic_a.clone()),
                &["voz-a".to_string()],
            )
            .expect("mic a");
        b.add_track(MediaStreamTrack::Audio(mic_b), &["voz-b".to_string()])
            .expect("mic b");
        // Como quando o outro lado transmite: transceptor sem trilha local.
        b.add_track(
            video_de_tela_teste(&fabrica, "video-b"),
            &["tela-b".to_string()],
        )
        .expect("video b");
        negocia_teste(&a, &b).await;
        negocia_teste(&b, &a).await;
        tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(e) = rx_estado.recv().await {
                if e == PeerConnectionState::Connected {
                    break;
                }
            }
        })
        .await
        .expect("as duas pontas não conectaram");
        let (entradas, _) = crate::dispositivos::lista_dispositivos(&fabrica);
        println!("conectado; {} entradas", entradas.len());
        let sem_avulso = std::env::var_os("SEM_AVULSO").is_some();
        let antigo_caminho = std::env::var_os("ANTIGO").is_some();
        let mut antigo = mic_a.id();
        for volta in 0..3 {
            for d in &entradas {
                println!("volta {volta}: {:?}", d.nome);
                if !sem_avulso {
                    // O que `Msg::SelecionaEntradaAudio` fazia na interface.
                    let _ = crate::dispositivos::lista_dispositivos_avulso();
                }
                let ok = crate::dispositivos::aplica_dispositivo_gravacao(&fabrica, &d.guid);
                let novo = fabrica.create_device_audio_track(&format!("mic-{volta}-{}", d.indice));
                if antigo_caminho {
                    // O de antes: procurava o remetente pela trilha.
                    for sender in a.senders() {
                        if let Some(MediaStreamTrack::Audio(t)) = sender.track()
                            && t.id() == antigo
                        {
                            let _ = sender.set_track(Some(MediaStreamTrack::Audio(novo.clone())));
                        }
                    }
                } else {
                    let _ = remetente_a.set_track(Some(MediaStreamTrack::Audio(novo.clone())));
                }
                antigo = novo.id();
                println!("   aplicado={ok}");
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        }
        println!("sobreviveu às trocas");
        a.close();
        b.close();
        fabrica.release_platform_adm();
    }

    /// Fps que o codificador entrega numa transmissão 1080p60 (par local, sem
    /// rede de verdade). `DEGRADA=resolucao|fps|equilibrado` troca a preferência.
    /// `cargo test --release -p linchat fps_da_transmissao -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn fps_da_transmissao() {
        use libwebrtc::prelude::{I420Buffer, VideoFrame, VideoRotation};
        let fabrica = PeerConnectionFactory::default();
        let a = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .expect("pc a");
        let b = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .expect("pc b");
        let (tx_a, mut rx_a) = tokio::sync::mpsc::unbounded_channel();
        let (tx_b, mut rx_b) = tokio::sync::mpsc::unbounded_channel();
        a.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx_a.send(c);
        })));
        b.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx_b.send(c);
        })));
        let (a2, b2) = (a.clone(), b.clone());
        tokio::spawn(async move {
            while let Some(c) = rx_a.recv().await {
                let _ = b2.add_ice_candidate(c).await;
            }
        });
        tokio::spawn(async move {
            while let Some(c) = rx_b.recv().await {
                let _ = a2.add_ice_candidate(c).await;
            }
        });
        let (w, h) = (1920u32, 1080u32);
        let fonte = libwebrtc::video_source::native::NativeVideoSource::new(
            libwebrtc::video_source::VideoResolution {
                width: w,
                height: h,
            },
            std::env::var_os("SCREENCAST0").is_none(),
        );
        let trilha = fabrica.create_video_track("tela", fonte.clone());
        let remetente = a
            .add_track(MediaStreamTrack::Video(trilha), &["tela".to_string()])
            .expect("tela");
        let perfil = captura_tela::PerfilTela {
            resolucao: captura_tela::ResolucaoTela::P1080,
            fps: 60,
            fonte_altura: h,
        };
        if std::env::var_os("ANTES").is_some() {
            configura_remetente_tela(&remetente, perfil, 0, 0);
        }
        negocia_teste(&a, &b).await;
        configura_remetente_tela(&remetente, perfil, 0, 0);
        if let Ok(d) = std::env::var("DEGRADA") {
            let mut params = remetente.parameters();
            params.set_degradation_preference(match d.as_str() {
                "resolucao" => libwebrtc::rtp_parameters::DegradationPreference::MaintainResolution,
                "fps" => libwebrtc::rtp_parameters::DegradationPreference::MaintainFramerate,
                _ => libwebrtc::rtp_parameters::DegradationPreference::Balanced,
            });
            remetente.set_parameters(params).expect("params");
        }
        if let Ok(f) = std::env::var("REDUZ") {
            let mut params = remetente.parameters();
            for enc in &mut params.encodings {
                enc.scale_resolution_down_by = f.parse().ok();
            }
            remetente.set_parameters(params).expect("params");
        }
        if let Ok(kbps) = std::env::var("BITRATE") {
            let mut params = remetente.parameters();
            for enc in &mut params.encodings {
                enc.max_bitrate = kbps.parse::<u64>().ok().map(|k| k * 1000);
            }
            remetente.set_parameters(params).expect("params");
        }
        for e in &remetente.parameters().encodings {
            println!(
                "encoding: max_bitrate={:?} max_fps={:?} reduz={:?} ativo={}",
                e.max_bitrate, e.max_framerate, e.scale_resolution_down_by, e.active
            );
        }
        // 60 quadros por segundo com conteúdo mudando (como um jogo).
        let parar = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let p2 = parar.clone();
        let pesado = std::env::var_os("PESADO").is_some();
        let gerador = std::thread::spawn(move || {
            let mut q = VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: 0,
                frame_metadata: None,
                buffer: I420Buffer::new(w, h),
            };
            let inicio = std::time::Instant::now();
            let mut n = 0u64;
            while !p2.load(std::sync::atomic::Ordering::Relaxed) {
                let (y, _, _) = q.buffer.data_mut();
                // Faixas diagonais andando 8 px por quadro: muda a tela toda,
                // mas comprime como imagem de verdade (ruído puro não).
                // `PESADO=1`: metade da tela com textura fina mudando (folhagem,
                // partículas de jogo), que estoura o bitrate.
                for (i, px) in y.iter_mut().enumerate() {
                    let (x, l) = (i as u64 % 1920, i as u64 / 1920);
                    *px = if pesado && l < 540 {
                        ((x * 31 + l * 17 + n * 13) % 256) as u8 ^ ((x ^ l) as u8)
                    } else {
                        ((x + l + n * 8) / 4 % 256) as u8
                    };
                }
                q.timestamp_us = inicio.elapsed().as_micros() as i64;
                fonte.capture_frame(&q);
                n += 1;
                let alvo = inicio + Duration::from_micros(n * 16_667);
                if let Some(e) = alvo.checked_duration_since(std::time::Instant::now()) {
                    std::thread::sleep(e);
                }
            }
            n as f64 / inicio.elapsed().as_secs_f64()
        });
        let segundos: u64 = std::env::var("SEGUNDOS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(12);
        for seg in 1..=segundos {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if seg % 6 != 0 {
                continue;
            }
            for st in a.get_stats().await.unwrap_or_default() {
                if let libwebrtc::stats::RtcStats::OutboundRtp(o) = st
                    && o.stream.kind == "video"
                {
                    println!(
                        "{seg}s envio {}x{} @ {:.0} fps, limite {:?}, {:.0} kbps alvo, {:.0} ms/quadro {}",
                        o.outbound.frame_width,
                        o.outbound.frame_height,
                        o.outbound.frames_per_second,
                        o.outbound.quality_limitation_reason,
                        o.outbound.target_bitrate / 1000.0,
                        o.outbound.total_encode_time * 1000.0
                            / o.outbound.frames_encoded.max(1) as f64,
                        o.outbound.encoder_implementation
                    );
                }
            }
            for st in b.get_stats().await.unwrap_or_default() {
                if let libwebrtc::stats::RtcStats::Codec(c) = &st
                    && seg == 3
                {
                    println!("codec {}", c.codec.mime_type);
                }
                if let libwebrtc::stats::RtcStats::InboundRtp(i) = st
                    && i.stream.kind == "video"
                {
                    println!(
                        "{seg}s recebe {}x{} @ {:.0} fps",
                        i.inbound.frame_width, i.inbound.frame_height, i.inbound.frames_per_second
                    );
                }
            }
        }
        parar.store(true, std::sync::atomic::Ordering::Relaxed);
        println!("gerador: {:.1} fps", gerador.join().unwrap());
        a.close();
        b.close();
    }

    /// One encoder serves every viewer (`vendor/webrtc-sys/src/shared_video_encoder.cpp`).
    /// Each frame carries its number in eight big squares; whoever arrives late,
    /// has a slow connection or stays after the first one left must read them
    /// all in order.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn codificador_compartilhado() {
        use iced::futures::StreamExt;
        use libwebrtc::prelude::{I420Buffer, VideoBuffer, VideoFrame, VideoRotation};
        use std::sync::{Arc, Mutex};
        const W: u32 = 1280;
        const H: u32 = 720;
        #[derive(Default, Clone, Debug)]
        struct Visto {
            quadros: u32,
            errados: u32,
            para_tras: u32,
            maior_pausa_ms: u128,
        }
        let fabrica = PeerConnectionFactory::default();
        let fonte = libwebrtc::video_source::native::NativeVideoSource::new(
            libwebrtc::video_source::VideoResolution {
                width: W,
                height: H,
            },
            true,
        );
        let trilha = fabrica.create_video_track("tela", fonte.clone());
        let parar = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let p = parar.clone();
        let gerador = std::thread::spawn(move || {
            let mut q = VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: 0,
                frame_metadata: None,
                buffer: I420Buffer::new(W, H),
            };
            let inicio = std::time::Instant::now();
            let mut n = 0u64;
            while !p.load(std::sync::atomic::Ordering::Relaxed) {
                let (y, u, v) = q.buffer.data_mut();
                u.fill(128);
                v.fill(128);
                for (i, px) in y.iter_mut().enumerate() {
                    let (x, l) = (i as u32 % W, i as u32 / W);
                    let bit = n >> (x / (W / 8)) & 1 == 1;
                    // Above, the number; in the middle its opposite; below, something moving.
                    *px = match l / (H / 3) {
                        0 => 40 + 160 * bit as u8,
                        1 => 200 - 160 * bit as u8,
                        _ => ((x as u64 + l as u64 + n * 8) / 4) as u8,
                    };
                }
                q.timestamp_us = inicio.elapsed().as_micros() as i64;
                fonte.capture_frame(&q);
                n += 1;
                let alvo = inicio + Duration::from_micros(n * 33_333);
                std::thread::sleep(alvo.saturating_duration_since(std::time::Instant::now()));
            }
        });
        let entra = |teto: u64| {
            let (fabrica, trilha) = (fabrica.clone(), trilha.clone());
            async move {
                let cria = || {
                    fabrica
                        .create_peer_connection(RtcConfiguration::default())
                        .expect("pc")
                };
                let (a, b) = (cria(), cria());
                for (de, para) in [(&a, b.clone()), (&b, a.clone())] {
                    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                    de.on_ice_candidate(Some(Box::new(move |c| {
                        let _ = tx.send(c);
                    })));
                    tokio::spawn(async move {
                        while let Some(c) = rx.recv().await {
                            let _ = para.add_ice_candidate(c).await;
                        }
                    });
                }
                let visto = Arc::new(Mutex::new(Visto::default()));
                let (v, rt) = (visto.clone(), tokio::runtime::Handle::current());
                b.on_track(Some(Box::new(move |t| {
                    let MediaStreamTrack::Video(t) = t.track else {
                        return;
                    };
                    let v = v.clone();
                    rt.spawn(async move {
                        let mut fluxo = NativeVideoStream::new(t);
                        let (mut antes, mut quando) = (None, std::time::Instant::now());
                        while let Some(q) = fluxo.next().await {
                            let b = q.buffer.to_i420();
                            let (y, _, _) = b.data();
                            let (w, h) = (b.width(), b.height());
                            let passo = b.strides().0;
                            let le = |l: u32| {
                                (0..8).fold(0u8, |n, i| {
                                    let x = w / 8 * i + w / 16;
                                    n | ((y[(l * passo + x) as usize] > 120) as u8) << i
                                })
                            };
                            let (n, oposto) = (le(h / 6), le(h / 2));
                            let mut v = v.lock().unwrap();
                            v.quadros += 1;
                            v.errados += (n != !oposto) as u32;
                            if let Some(a) = antes {
                                v.para_tras += (n.wrapping_sub(a) > 128) as u32;
                                v.maior_pausa_ms =
                                    v.maior_pausa_ms.max(quando.elapsed().as_millis());
                            }
                            (antes, quando) = (Some(n), std::time::Instant::now());
                        }
                    });
                })));
                let s = a
                    .add_track(MediaStreamTrack::Video(trilha), &["tela".to_string()])
                    .expect("tela");
                negocia_teste(&a, &b).await;
                let mut par = s.parameters();
                for e in &mut par.encodings {
                    e.max_bitrate = Some(teto);
                    e.max_framerate = Some(60.0);
                }
                s.set_parameters(par).expect("parametros");
                a.set_bitrate(BANDA_MINIMA_TELA.min(teto as i32), BANDA_INICIAL_TELA);
                (a, b, visto)
            }
        };
        let olha = |quem: &str, v: &Arc<Mutex<Visto>>, minimo: u32| {
            let v = std::mem::take(&mut *v.lock().unwrap());
            println!("{quem}: {v:?}");
            assert!(v.quadros >= minimo, "{quem}: poucos quadros");
            assert_eq!(v.errados, 0, "{quem}: imagem estragada");
            assert_eq!(v.para_tras, 0, "{quem}: voltou no tempo");
        };
        let espera = |s| tokio::time::sleep(Duration::from_secs(s));
        let primeiro = entra(4_000_000).await;
        espera(4).await;
        olha("primeiro, só ele", &primeiro.2, 60);
        let segundo = entra(4_000_000).await;
        espera(4).await;
        olha("primeiro, com o segundo entrando", &primeiro.2, 100);
        olha("segundo, chegou no meio", &segundo.2, 60);
        let lento = entra(400_000).await;
        espera(10).await;
        olha("primeiro, com um lento junto", &primeiro.2, 270);
        olha("segundo, com um lento junto", &segundo.2, 270);
        olha("lento", &lento.2, 60);
        primeiro.0.close();
        primeiro.1.close();
        espera(5).await;
        olha("segundo, depois que o primeiro saiu", &segundo.2, 130);
        olha("lento, depois que o primeiro saiu", &lento.2, 40);
        segundo.0.close();
        segundo.1.close();
        espera(8).await;
        olha("lento, sozinho", &lento.2, 60);
        lento.0.close();
        lento.1.close();
        parar.store(true, std::sync::atomic::Ordering::Relaxed);
        gerador.join().unwrap();
    }

    /// The second share of a call has to be measured by itself, not by the one
    /// that ended (always 0, which lowered the resolution for no reason).
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "real time, uses the network stack"]
    async fn fps_of_the_second_share() {
        use libwebrtc::prelude::{I420Buffer, VideoFrame, VideoRotation};
        let fabrica = PeerConnectionFactory::default();
        let cria = || {
            fabrica
                .create_peer_connection(RtcConfiguration::default())
                .expect("pc")
        };
        let (a, b) = (cria(), cria());
        for (de, para) in [(&a, b.clone()), (&b, a.clone())] {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            de.on_ice_candidate(Some(Box::new(move |c| {
                let _ = tx.send(c);
            })));
            tokio::spawn(async move {
                while let Some(c) = rx.recv().await {
                    let _ = para.add_ice_candidate(c).await;
                }
            });
        }
        for volta in 1..=3 {
            let fonte = libwebrtc::video_source::native::NativeVideoSource::new(
                libwebrtc::video_source::VideoResolution {
                    width: 320,
                    height: 192,
                },
                true,
            );
            let trilha = fabrica.create_video_track("tela", fonte.clone());
            let s = a
                .add_track(MediaStreamTrack::Video(trilha), &["tela"])
                .expect("trilha");
            negocia_teste(&a, &b).await;
            for n in 0..90 {
                fonte.capture_frame(&VideoFrame {
                    rotation: VideoRotation::VideoRotation0,
                    timestamp_us: n * 33_333,
                    frame_metadata: None,
                    buffer: I420Buffer::new(320, 192),
                });
                tokio::time::sleep(Duration::from_millis(33)).await;
            }
            let fps = fps_enviado(std::slice::from_ref(&s)).await;
            println!("volta {volta}: {fps:?}");
            assert!(fps.is_some_and(|f| f > 15.0));
            a.remove_track(s).expect("remove");
            negocia_teste(&a, &b).await;
        }
        a.close();
        b.close();
    }

    /// A call that can only go through the relay, once per way of reaching it.
    /// `TURN=<username>:<credential> cargo test -p linchat only_by_relay -- --ignored --nocapture`
    /// with `TURN_URLS="turn:host:3478?transport=udp turns:host:5349?transport=tcp"`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "needs a TURN server and a credential for it"]
    async fn only_by_relay() {
        use libwebrtc::peer_connection_factory::IceTransportsType;
        use libwebrtc::prelude::{I420Buffer, VideoFrame, VideoRotation};
        let cred = std::env::var("TURN").expect("TURN");
        // The username itself has colons.
        let (usuario, senha) = cred.rsplit_once(':').expect("TURN=username:credential");
        let fabrica = PeerConnectionFactory::default();
        for url in std::env::var("TURN_URLS").expect("TURN_URLS").split(' ') {
            let cria = || {
                let mut c = RtcConfiguration::default();
                c.ice_transport_type = IceTransportsType::Relay;
                c.ice_servers = vec![IceServer {
                    urls: vec![url.to_string()],
                    username: usuario.to_string(),
                    password: senha.to_string(),
                }];
                fabrica.create_peer_connection(c).expect("pc")
            };
            let (a, b) = (cria(), cria());
            for (de, para) in [(&a, b.clone()), (&b, a.clone())] {
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                de.on_ice_candidate(Some(Box::new(move |c| {
                    let _ = tx.send(c);
                })));
                tokio::spawn(async move {
                    while let Some(c) = rx.recv().await {
                        let _ = para.add_ice_candidate(c).await;
                    }
                });
            }
            let fonte = libwebrtc::video_source::native::NativeVideoSource::new(
                libwebrtc::video_source::VideoResolution {
                    width: 640,
                    height: 368,
                },
                true,
            );
            let trilha = fabrica.create_video_track("tela", fonte.clone());
            a.add_track(MediaStreamTrack::Video(trilha), &["tela"])
                .expect("trilha");
            let inicio = std::time::Instant::now();
            negocia_teste(&a, &b).await;
            let mut ligou = None;
            for n in 0..300 {
                fonte.capture_frame(&VideoFrame {
                    rotation: VideoRotation::VideoRotation0,
                    timestamp_us: n * 33_333,
                    frame_metadata: None,
                    buffer: I420Buffer::new(640, 368),
                });
                if ligou.is_none() && a.connection_state() == PeerConnectionState::Connected {
                    ligou = Some(inicio.elapsed());
                }
                tokio::time::sleep(Duration::from_millis(33)).await;
            }
            let mut quadros = 0;
            let mut rtt = 0.0;
            for s in b.get_stats().await.unwrap_or_default() {
                match s {
                    libwebrtc::stats::RtcStats::InboundRtp(i) => {
                        quadros = i.inbound.frames_decoded;
                    }
                    libwebrtc::stats::RtcStats::CandidatePair(c) if c.candidate_pair.nominated => {
                        rtt = c.candidate_pair.current_round_trip_time;
                    }
                    _ => {}
                }
            }
            println!("{url}: ligou em {ligou:?}, {quadros} quadros, rtt {rtt}");
            a.close();
            b.close();
        }
    }

    /// Sends the same 60 fps source to `PARES` peers (default 3), like a group
    /// call. `ALTURA` picks the size (1080 or 1016) and `CARGA` adds that many
    /// busy threads (a game). Prints fps sent, CPU used and the worst delay of a
    /// 10 ms timer: when that one grows, voice and UI are starved too.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn tela_para_varios_pares() {
        use libwebrtc::prelude::{I420Buffer, VideoFrame, VideoRotation};
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        let num = |n: &str, p: u32| {
            std::env::var(n)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(p)
        };
        let (pares, h, carga) = (num("PARES", 3), num("ALTURA", 1080), num("CARGA", 0));
        let w = if h >= 1080 { 1920 } else { 1888 };
        let fabrica = PeerConnectionFactory::default();
        let fonte = libwebrtc::video_source::native::NativeVideoSource::new(
            libwebrtc::video_source::VideoResolution {
                width: w,
                height: h,
            },
            true,
        );
        let trilha = fabrica.create_video_track("tela", fonte.clone());
        let perfil = captura_tela::PerfilTela {
            resolucao: captura_tela::ResolucaoTela::Original,
            fps: num("FPS", 60),
            fonte_altura: h,
        };
        let mut conexoes = Vec::new();
        for _ in 0..pares {
            let a = fabrica
                .create_peer_connection(RtcConfiguration::default())
                .expect("pc a");
            let b = fabrica
                .create_peer_connection(RtcConfiguration::default())
                .expect("pc b");
            for (de, para) in [(&a, b.clone()), (&b, a.clone())] {
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                de.on_ice_candidate(Some(Box::new(move |c| {
                    let _ = tx.send(c);
                })));
                tokio::spawn(async move {
                    while let Some(c) = rx.recv().await {
                        let _ = para.add_ice_candidate(c).await;
                    }
                });
            }
            let s = a
                .add_track(
                    MediaStreamTrack::Video(trilha.clone()),
                    &["tela".to_string()],
                )
                .expect("tela");
            if let Ok(cod) = std::env::var("COD") {
                let caps = fabrica.get_rtp_sender_capabilities(libwebrtc::MediaType::Video);
                let so: Vec<_> = caps
                    .codecs
                    .into_iter()
                    .filter(|c| c.mime_type.ends_with(&cod))
                    .collect();
                println!("{cod}: {} formatos", so.len());
                for t in a.transceivers() {
                    t.set_codec_preferences(so.clone()).expect("codec");
                }
            }
            negocia_teste(&a, &b).await;
            configura_remetente_tela(&s, perfil, 0, 0);
            if std::env::var_os("SEM_PISO").is_none() {
                a.set_bitrate(BANDA_MINIMA_TELA, BANDA_INICIAL_TELA);
            }
            conexoes.push((a, b));
        }
        let parar = std::sync::Arc::new(AtomicBool::new(false));
        let mut fios = Vec::new();
        for _ in 0..carga {
            let p = parar.clone();
            fios.push(std::thread::spawn(move || {
                while !p.load(Ordering::Relaxed) {
                    std::hint::spin_loop();
                }
            }));
        }
        let atraso = std::sync::Arc::new(AtomicU64::new(0));
        let (p, at) = (parar.clone(), atraso.clone());
        fios.push(std::thread::spawn(move || {
            while !p.load(Ordering::Relaxed) {
                let t = std::time::Instant::now();
                std::thread::sleep(Duration::from_millis(10));
                at.fetch_max(t.elapsed().as_millis() as u64 - 10, Ordering::Relaxed);
            }
        }));
        let p = parar.clone();
        fios.push(std::thread::spawn(move || {
            let mut q = VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: 0,
                frame_metadata: None,
                buffer: I420Buffer::new(w, h),
            };
            let inicio = std::time::Instant::now();
            let mut n = 0u64;
            while !p.load(Ordering::Relaxed) {
                let (y, _, _) = q.buffer.data_mut();
                for (l, linha) in y.chunks_exact_mut(w as usize).enumerate() {
                    for (x, px) in linha.iter_mut().enumerate() {
                        *px = ((x as u64 + l as u64 + n * 8) / 4) as u8;
                    }
                }
                q.timestamp_us = inicio.elapsed().as_micros() as i64;
                fonte.capture_frame(&q);
                n += 1;
                let alvo = inicio + Duration::from_micros(n * 16_667);
                if let Some(e) = alvo.checked_duration_since(std::time::Instant::now()) {
                    std::thread::sleep(e);
                }
            }
        }));
        let cpu = || {
            let s = std::fs::read_to_string("/proc/self/stat").unwrap();
            let c: Vec<&str> = s.rsplit(") ").next().unwrap().split(' ').collect();
            c[11].parse::<f64>().unwrap() + c[12].parse::<f64>().unwrap()
        };
        let (mut cpu0, mut t0) = (cpu(), std::time::Instant::now());
        for _ in 0..num("SEGUNDOS", 20) / 5 {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let mut fps = Vec::new();
            for (a, _) in &conexoes {
                let est = a.get_stats().await.unwrap_or_default();
                let pares_ice = est
                    .iter()
                    .filter(|e| matches!(e, libwebrtc::stats::RtcStats::CandidatePair(_)))
                    .count();
                fps.push(format!("{pares_ice} pares ICE"));
                for st in est {
                    if let libwebrtc::stats::RtcStats::OutboundRtp(o) = st
                        && o.stream.kind == "video"
                    {
                        fps.push(format!(
                            "{}x{}@{:.0} ({:.0} ms, {:.0} kbps)",
                            o.outbound.frame_width,
                            o.outbound.frame_height,
                            o.outbound.frames_per_second,
                            o.outbound.total_encode_time * 1000.0
                                / o.outbound.frames_encoded.max(1) as f64,
                            o.outbound.target_bitrate / 1000.0,
                        ));
                    }
                }
            }
            let c = cpu();
            println!(
                "CPU {:.1} núcleos | atraso máx {} ms | {}",
                (c - cpu0) / 100.0 / t0.elapsed().as_secs_f64() - f64::from(carga),
                atraso.swap(0, Ordering::Relaxed),
                fps.join(" | ")
            );
            (cpu0, t0) = (c, std::time::Instant::now());
        }
        parar.store(true, Ordering::Relaxed);
        for f in fios {
            let _ = f.join();
        }
        for (a, b) in conexoes {
            a.close();
            b.close();
        }
    }

    /// Playout gain of a received track (`RtcAudioTrack::set_volume`, patched
    /// into `vendor/`): A sends a 440 Hz tone, B plays it, and the RMS recorded
    /// from the playout sink must follow the gain. Run with a null sink:
    /// `pactl load-module module-null-sink sink_name=linchat_teste`, then
    /// `PULSE_SINK=linchat_teste cargo test -p linchat volume_de_quem_recebe -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn volume_de_quem_recebe() {
        let sink = std::env::var("PULSE_SINK").expect("PULSE_SINK (null sink)");
        let fabrica = PeerConnectionFactory::default();
        assert!(fabrica.acquire_platform_adm(), "sem ADM da plataforma");
        fabrica.set_adm_recording_enabled(false);
        fabrica.set_adm_playout_enabled(true);
        let a = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .expect("pc a");
        let b = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .expect("pc b");
        let (tx_a, mut rx_a) = tokio::sync::mpsc::unbounded_channel();
        let (tx_b, mut rx_b) = tokio::sync::mpsc::unbounded_channel();
        a.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx_a.send(c);
        })));
        b.on_ice_candidate(Some(Box::new(move |c| {
            let _ = tx_b.send(c);
        })));
        let (a2, b2) = (a.clone(), b.clone());
        tokio::spawn(async move {
            while let Some(c) = rx_a.recv().await {
                let _ = b2.add_ice_candidate(c).await;
            }
        });
        tokio::spawn(async move {
            while let Some(c) = rx_b.recv().await {
                let _ = a2.add_ice_candidate(c).await;
            }
        });
        let (tx_trilha, mut rx_trilha) = tokio::sync::mpsc::unbounded_channel();
        b.on_track(Some(Box::new(move |t| {
            if let MediaStreamTrack::Audio(au) = t.track {
                let _ = tx_trilha.send(au);
            }
        })));
        let fonte = fonte_de_apps_teste();
        let trilha = fabrica.create_audio_track("tom", fonte.clone());
        a.add_track(MediaStreamTrack::Audio(trilha), &["tom".to_string()])
            .expect("tom");
        negocia_teste(&a, &b).await;
        let recebida = tokio::time::timeout(Duration::from_secs(10), rx_trilha.recv())
            .await
            .expect("sem trilha")
            .expect("canal");

        let gerador = tokio::spawn(async move {
            let n = (TAXA / 100) as usize;
            let mut fase = 0f32;
            let mut ritmo = tokio::time::interval(Duration::from_millis(10));
            loop {
                ritmo.tick().await;
                let mut dados = Vec::with_capacity(n * CANAIS as usize);
                for _ in 0..n {
                    let v = (fase.sin() * 2000.0) as i16;
                    fase += 2.0 * std::f32::consts::PI * 440.0 / TAXA as f32;
                    for _ in 0..CANAIS {
                        dados.push(v);
                    }
                }
                let q = AudioFrame {
                    data: dados.into(),
                    sample_rate: TAXA,
                    num_channels: CANAIS,
                    samples_per_channel: n as u32,
                };
                let _ = fonte.capture_frame(&q).await;
            }
        });

        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut medidas = Vec::new();
        for ganho in [1.0f64, 3.0, 0.3, 4.0] {
            recebida.set_volume(ganho);
            tokio::time::sleep(Duration::from_millis(600)).await;
            let saida = std::process::Command::new("timeout")
                .args([
                    "2",
                    "pw-record",
                    "--raw",
                    "--target",
                    &sink,
                    "--rate",
                    "48000",
                ])
                .args(["--channels", "1", "--format", "s16"])
                .args(["-P", "{ stream.capture.sink=true }", "-"])
                .output()
                .expect("parec");
            let amostras: Vec<f64> = saida
                .stdout
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b) as f64)
                .collect();
            let rms =
                (amostras.iter().map(|v| v * v).sum::<f64>() / amostras.len().max(1) as f64).sqrt();
            println!("ganho {ganho}: rms {rms:.0} ({} amostras)", amostras.len());
            medidas.push(rms);
        }
        gerador.abort();
        a.close();
        b.close();
        assert!(medidas[0] > 50.0, "nada tocou");
        assert!(medidas[1] > medidas[0] * 2.0, "3x não aumentou");
        assert!(medidas[2] < medidas[0] * 0.5, "0.3x não diminuiu");
    }

    /// Preview -> "turn camera on" with a real camera (2026-10-21): the preview
    /// thread still held the device and `captura_camera::inicia` failed with
    /// EBUSY. `SEM_ESPERA=1` skips the join (the old behaviour).
    /// `cargo test -p linchat previa_depois_camera -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore]
    async fn previa_depois_camera() {
        use v4l::io::traits::CaptureStream;
        let (tx_parar, rx_parar) = std::sync::mpsc::channel::<()>();
        let fio = std::thread::spawn(move || {
            let dev = v4l::Device::new(0).expect("câmera 0");
            let mut stream =
                v4l::io::mmap::Stream::with_buffers(&dev, v4l::buffer::Type::VideoCapture, 2)
                    .expect("stream da prévia");
            while rx_parar.try_recv().is_err() {
                let _ = stream.next();
            }
        });
        std::thread::sleep(Duration::from_millis(800));
        let _ = tx_parar.send(());
        if std::env::var_os("SEM_ESPERA").is_none() {
            fio.join().unwrap();
        }
        let r = captura_camera::inicia(0, None);
        println!("câmera: {}", if r.is_ok() { "ok" } else { "falhou" });
        let c = r.expect("câmera não abriu");
        c.para();
    }

    /// Starts the real actor as `TOKEN_A` in `CONVERSA` on `SERVIDOR`, puts it
    /// in the call and returns its id, the command channel and its events.
    async fn ator_na_chamada_teste() -> (
        String,
        Servidor,
        String,
        mpsc::UnboundedSender<Comando>,
        mpsc::UnboundedReceiver<Evento>,
    ) {
        use futures_util::StreamExt as _;
        let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("falta {k}"));
        let servidor = Servidor {
            base: env("SERVIDOR"),
        };
        let conversa = env("CONVERSA");
        let (saida, mut eventos) = iced::futures::channel::mpsc::channel(64);
        tokio::spawn(roda(
            Entrada {
                servidor: servidor.clone(),
                token: env("TOKEN_A"),
                sala: conversa.clone(),
                nome: "A".into(),
                usuario: None,
            },
            saida,
        ));
        // Drains the UI channel (the actor blocks on a full one) and waits
        // for A to be in the call.
        let (tx_ev, mut rx_ev) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(e) = eventos.next().await {
                let _ = tx_ev.send(e);
            }
        });
        let mut id_a = String::new();
        let mut ui = None;
        let ate = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < ate {
            match tokio::time::timeout(Duration::from_secs(1), rx_ev.recv()).await {
                Ok(Some(Evento::Pronta(tx))) => ui = Some(tx),
                Ok(Some(Evento::Entrou { meu_id })) => {
                    id_a = meu_id;
                    ui.as_ref().unwrap().send(Comando::EntrarNaChamada).unwrap();
                }
                Ok(Some(Evento::MeuEstado {
                    na_chamada: true, ..
                })) => break,
                Ok(Some(Evento::Aviso(a))) => println!("aviso: {a}"),
                _ => {}
            }
        }
        assert!(!id_a.is_empty(), "A não entrou na conversa");
        println!("A = {id_a}, na chamada");
        (id_a, servidor, conversa, ui.unwrap(), rx_ev)
    }

    /// Someone who reconnects mid-call joins with `espectador:false`, so the
    /// people already in the call see a `peer-joined` instead of a
    /// `mode-state`. One side must still offer, by the same id comparison.
    /// Runs the real actor (A, in the call) against a local server; a raw
    /// WebSocket plays B reconnecting with an id lower than A's, so A must
    /// offer. Needs `SERVIDOR`, `TOKEN_A`, `TOKEN_B`, `CONVERSA` and the ADM
    /// (use `PULSE_SOURCE=@DEFAULT_MONITOR@` to keep the real mic closed).
    /// `cargo test -p linchat reconexao_alguem_oferece -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn reconexao_alguem_oferece() {
        use futures_util::{SinkExt as _, StreamExt as _};
        let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("falta {k}"));
        let (id_a, servidor, conversa, _ui, mut rx_ev) = ator_na_chamada_teste().await;
        tokio::spawn(async move { while rx_ev.recv().await.is_some() {} });

        for tentativa in 1..=40 {
            let mut pedido = servidor.url_ws().into_client_request().unwrap();
            pedido.headers_mut().insert(
                "Cookie",
                format!("session={}", env("TOKEN_B")).parse().unwrap(),
            );
            let (mut ws, _) = tokio_tungstenite::connect_async(pedido).await.unwrap();
            ws.send(Message::Text(
                json!({ "type": "join", "conversa": conversa, "espectador": false })
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let mut id_b = String::new();
            let mut oferta = false;
            let ate = std::time::Instant::now() + Duration::from_secs(5);
            while std::time::Instant::now() < ate {
                let Ok(Some(Ok(Message::Text(t)))) =
                    tokio::time::timeout(Duration::from_millis(500), ws.next()).await
                else {
                    continue;
                };
                let v: Value = serde_json::from_str(&t).unwrap_or_default();
                match v["type"].as_str() {
                    Some("room-info") => {
                        id_b = v["id"].as_str().unwrap_or("").to_string();
                        if id_b.as_str() > id_a.as_str() {
                            break; // B would offer itself: not the case under test.
                        }
                    }
                    Some("offer") if v["from"] == id_a.as_str() => {
                        oferta = true;
                        break;
                    }
                    _ => {}
                }
            }
            let _ = ws.close(None).await;
            if id_b.as_str() > id_a.as_str() {
                tokio::time::sleep(Duration::from_millis(300)).await;
                continue;
            }
            println!("tentativa {tentativa}: B = {id_b} < A; oferta de A: {oferta}");
            assert!(oferta, "ninguém ofereceu depois da reconexão");
            return;
        }
        panic!("nenhum id de B menor que o de A em 40 tentativas");
    }

    /// Someone else's screen that this person did not click to watch shows a
    /// grey tile: the actor must not convert every frame of it. A raw peer B
    /// sends a 30 fps screen track to the real actor A; counts the screen
    /// frames A hands to the interface, unwatched and then watched. Same env
    /// as `reconexao_alguem_oferece`.
    /// `cargo test -p linchat tela_nao_assistida -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn tela_nao_assistida_nao_converte() {
        use futures_util::{SinkExt as _, StreamExt as _};
        use libwebrtc::prelude::{I420Buffer, VideoFrame, VideoRotation};
        let (id_a, servidor, conversa, ui, mut rx_ev) = ator_na_chamada_teste().await;

        // B: WebSocket + its own peer connection with a screen track.
        let mut pedido = servidor.url_ws().into_client_request().unwrap();
        pedido.headers_mut().insert(
            "Cookie",
            format!(
                "session={}",
                std::env::var("TOKEN_B").expect("falta TOKEN_B")
            )
            .parse()
            .unwrap(),
        );
        let (ws, _) = tokio_tungstenite::connect_async(pedido).await.unwrap();
        let (mut ws_tx, mut ws_rx) = ws.split();
        let (tx_b, mut rx_b) = mpsc::unbounded_channel::<Value>();
        tokio::spawn(async move {
            while let Some(v) = rx_b.recv().await {
                if ws_tx
                    .send(Message::Text(v.to_string().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
        let fluxo = "lincast-tela-teste";
        tx_b.send(json!({ "type": "join", "conversa": conversa, "espectador": false }))
            .unwrap();
        let mut id_b = String::new();
        while id_b.is_empty() {
            if let Some(Ok(Message::Text(t))) = ws_rx.next().await {
                let v: Value = serde_json::from_str(&t).unwrap_or_default();
                if v["type"] == "room-info" {
                    id_b = v["id"].as_str().unwrap().to_string();
                }
            }
        }
        println!("B = {id_b}");
        tx_b.send(json!({ "type": "screen-state", "streamId": fluxo, "active": true }))
            .unwrap();

        let fabrica = PeerConnectionFactory::default();
        let pc = fabrica
            .create_peer_connection(RtcConfiguration::default())
            .unwrap();
        let fonte = libwebrtc::video_source::native::NativeVideoSource::new(
            libwebrtc::video_source::VideoResolution {
                width: 640,
                height: 360,
            },
            true,
        );
        pc.add_track(
            MediaStreamTrack::Video(fabrica.create_video_track("tela-teste", fonte.clone())),
            &[fluxo],
        )
        .unwrap();
        let parar = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let parar = parar.clone();
            std::thread::spawn(move || {
                let mut q = VideoFrame {
                    rotation: VideoRotation::VideoRotation0,
                    timestamp_us: 0,
                    frame_metadata: None,
                    buffer: I420Buffer::new(640, 360),
                };
                let inicio = std::time::Instant::now();
                while !parar.load(std::sync::atomic::Ordering::Relaxed) {
                    q.timestamp_us = inicio.elapsed().as_micros() as i64;
                    fonte.capture_frame(&q);
                    std::thread::sleep(Duration::from_millis(33));
                }
            });
        }
        {
            let (tx, de) = (tx_b.clone(), id_a.clone());
            pc.on_ice_candidate(Some(Box::new(move |c| {
                let _ = tx.send(json!({ "type": "ice-candidate", "to": de, "candidate": {
                    "candidate": c.candidate(), "sdpMid": c.sdp_mid(),
                    "sdpMLineIndex": c.sdp_mline_index() } }));
            })));
        }
        if id_b > id_a {
            let o = pc.create_offer(opcoes_de_oferta_teste()).await.unwrap();
            pc.set_local_description(o.clone()).await.unwrap();
            tx_b.send(json!({ "type": "offer", "to": id_a,
                "sdp": { "type": "offer", "sdp": o.to_string() } }))
                .unwrap();
        }
        // B's signaling: answer A's offer, take A's answer and candidates.
        {
            let (pc, tx, de) = (pc.clone(), tx_b.clone(), id_a.clone());
            tokio::spawn(async move {
                while let Some(Ok(Message::Text(t))) = ws_rx.next().await {
                    let v: Value = serde_json::from_str(&t).unwrap_or_default();
                    match v["type"].as_str() {
                        Some(tipo @ ("offer" | "answer")) => {
                            let sdp = v["sdp"]["sdp"].as_str().unwrap();
                            let tipo_sdp = if tipo == "offer" {
                                SdpType::Offer
                            } else {
                                SdpType::Answer
                            };
                            let d = SessionDescription::parse(sdp, tipo_sdp).unwrap();
                            pc.set_remote_description(d).await.unwrap();
                            if tipo == "offer" {
                                let r = pc.create_answer(AnswerOptions::default()).await.unwrap();
                                pc.set_local_description(r.clone()).await.unwrap();
                                let _ = tx.send(json!({ "type": "answer", "to": de,
                                    "sdp": { "type": "answer", "sdp": r.to_string() } }));
                            }
                        }
                        Some("ice-candidate") => {
                            let c = &v["candidate"];
                            if let Ok(c) = IceCandidate::parse(
                                c["sdpMid"].as_str().unwrap_or("0"),
                                c["sdpMLineIndex"].as_i64().unwrap_or(0) as i32,
                                c["candidate"].as_str().unwrap_or(""),
                            ) {
                                let _ = pc.add_ice_candidate(c).await;
                            }
                        }
                        _ => {}
                    }
                }
            });
        }

        // Screen frames from B reaching the interface during `segundos`.
        async fn conta(rx: &mut mpsc::UnboundedReceiver<Evento>, dono: &str, segundos: u64) -> u32 {
            let ate = tokio::time::Instant::now() + Duration::from_secs(segundos);
            let mut n = 0;
            while let Ok(Some(e)) = tokio::time::timeout_at(ate, rx.recv()).await {
                if let Evento::Quadro(q) = e
                    && q.de_tela
                    && q.dono == dono
                {
                    n += 1;
                }
            }
            n
        }
        // Wait for the first frame (connection up), then measure.
        let ate = tokio::time::Instant::now() + Duration::from_secs(15);
        loop {
            match tokio::time::timeout_at(ate, rx_ev.recv()).await {
                Ok(Some(Evento::Quadro(q))) if q.de_tela && q.dono == id_b => break,
                Ok(Some(_)) => {}
                _ => panic!("nenhum quadro de tela de B chegou"),
            }
        }
        let sem_assistir = conta(&mut rx_ev, &id_b, 4).await;
        ui.send(Comando::Assistindo(id_b.clone(), true)).unwrap();
        let assistindo = conta(&mut rx_ev, &id_b, 4).await;
        ui.send(Comando::Assistindo(id_b.clone(), false)).unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let depois = conta(&mut rx_ev, &id_b, 4).await;
        parar.store(true, std::sync::atomic::Ordering::Relaxed);
        println!(
            "quadros de tela em 4 s: sem assistir {sem_assistir}, assistindo {assistindo}, parou de assistir {depois}"
        );
        assert!(sem_assistir <= 6, "converteu tela que ninguém assiste");
        assert!(
            assistindo >= 60,
            "assistindo deveria passar todos os quadros"
        );
        assert!(depois <= 6, "parar de assistir não parou a conversão");
    }
}
