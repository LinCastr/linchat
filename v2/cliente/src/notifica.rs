//! System notifications (`org.freedesktop.Notifications`): one per
//! conversation, with the person's picture, gone when the conversation is read,
//! and a click opens what it is about.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use futures_util::StreamExt;
use futures_util::sink::SinkExt;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use zbus::zvariant::Value;

use crate::Msg;

/// What the notification is about, and where a click goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alvo {
    Conversa(String),
    Amigos,
    /// Somebody calling in this conversation.
    Toque(String),
}

#[derive(Debug, Clone)]
pub struct Notificacao {
    pub titulo: String,
    pub corpo: String,
    /// Address of the picture to show, if it was already downloaded.
    pub foto: Option<String>,
    pub alvo: Alvo,
    /// Low urgency: some desktops do not light the screen for it.
    pub discreta: bool,
}

enum Pedido {
    Mostra(Notificacao),
    Retira(Alvo),
}

/// How many messages of one conversation fit in its notification.
const LINHAS: usize = 4;

type Fila = (
    UnboundedSender<Pedido>,
    Mutex<Option<UnboundedReceiver<Pedido>>>,
);

fn fila() -> &'static Fila {
    static FILA: OnceLock<Fila> = OnceLock::new();
    FILA.get_or_init(|| {
        let (tx, rx) = unbounded_channel();
        (tx, Mutex::new(Some(rx)))
    })
}

pub fn mostra(n: Notificacao) {
    let _ = fila().0.send(Pedido::Mostra(n));
}

/// Takes from the screen what is about `alvo`.
pub fn retira(alvo: Alvo) {
    let _ = fila().0.send(Pedido::Retira(alvo));
}

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notificacoes {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: &HashMap<&str, Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;
    fn close_notification(&self, id: u32) -> zbus::Result<()>;
    fn get_capabilities(&self) -> zbus::Result<Vec<String>>;
    #[zbus(signal)]
    fn action_invoked(&self, id: u32, action_key: String) -> zbus::Result<()>;
    #[zbus(signal)]
    fn activation_token(&self, id: u32, token: String) -> zbus::Result<()>;
    #[zbus(signal)]
    fn notification_closed(&self, id: u32, reason: u32) -> zbus::Result<()>;
}

/// One notification on the screen.
struct NaTela {
    alvo: Alvo,
    titulo: String,
    linhas: Vec<String>,
}

pub fn eventos(_: &()) -> impl iced::futures::Stream<Item = Msg> + use<> {
    iced::stream::channel(
        8,
        |saida: iced::futures::channel::mpsc::Sender<Msg>| async move {
            let Some(rx) = fila().1.lock().unwrap().take() else {
                return;
            };
            if let Err(e) = atende(rx, saida).await {
                log::warn!("[notifica] no notifications: {e}");
            }
        },
    )
}

async fn atende(
    mut rx: UnboundedReceiver<Pedido>,
    mut saida: iced::futures::channel::mpsc::Sender<Msg>,
) -> zbus::Result<()> {
    let bus = zbus::Connection::session().await?;
    let p = NotificacoesProxy::new(&bus).await?;
    let mut acoes = p.receive_action_invoked().await?;
    let mut fichas = p.receive_activation_token().await?;
    let mut fechadas = p.receive_notification_closed().await?;
    let mut na_tela: HashMap<u32, NaTela> = HashMap::new();
    loop {
        tokio::select! {
            // The token comes right before the action it is for.
            biased;
            Some(s) = fichas.next() => {
                if let Ok(a) = s.args()
                    && na_tela.contains_key(&a.id)
                {
                    smithay_clipboard::activate(a.token);
                }
            }
            Some(s) = acoes.next() => {
                let Ok(a) = s.args() else { continue };
                let Some(n) = na_tela.remove(&a.id) else { continue };
                let _ = p.close_notification(a.id).await;
                let m = match (&n.alvo, a.action_key.as_str()) {
                    (Alvo::Toque(c), "atende") => Msg::AtendeToque(c.clone()),
                    (Alvo::Toque(c), "recusa") => Msg::RecusaToque(c.clone()),
                    _ => Msg::AbreNotificacao(n.alvo),
                };
                let _ = saida.send(m).await;
            }
            Some(s) = fechadas.next() => {
                if let Ok(a) = s.args() {
                    na_tela.remove(&a.id);
                }
            }
            r = rx.recv() => match r {
                None => return Ok(()),
                Some(Pedido::Retira(alvo)) => {
                    let ids: Vec<u32> = na_tela
                        .iter()
                        .filter(|(_, n)| n.alvo == alvo)
                        .map(|(id, _)| *id)
                        .collect();
                    for id in ids {
                        na_tela.remove(&id);
                        let _ = p.close_notification(id).await;
                    }
                }
                Some(Pedido::Mostra(n)) => {
                    let mesma = na_tela
                        .iter()
                        .find(|(_, v)| v.alvo == n.alvo && v.titulo == n.titulo)
                        .map(|(id, _)| *id);
                    let mut linhas = mesma
                        .and_then(|id| na_tela.remove(&id))
                        .map_or(Vec::new(), |v| v.linhas);
                    junta(&mut linhas, n.corpo.clone());
                    // Desktops that read markup would swallow "<3".
                    let marcas = p
                        .get_capabilities()
                        .await
                        .is_ok_and(|c| c.iter().any(|c| c == "body-markup"));
                    let corpo = linhas.join("\n");
                    let corpo = if marcas { escapa(&corpo) } else { corpo };
                    match manda(&p, &n, mesma.unwrap_or(0), &corpo).await {
                        Ok(id) => {
                            na_tela.insert(id, NaTela { alvo: n.alvo, titulo: n.titulo, linhas });
                        }
                        Err(e) => log::warn!("[notifica] {e}"),
                    }
                }
            }
        }
    }
}

async fn manda(
    p: &NotificacoesProxy<'_>,
    n: &Notificacao,
    no_lugar_de: u32,
    corpo: &str,
) -> zbus::Result<u32> {
    let toque = matches!(n.alvo, Alvo::Toque(_));
    let mut dicas: HashMap<&str, Value> = HashMap::from([
        (
            "urgency",
            Value::U8(match toque {
                true => 2,
                false => u8::from(!n.discreta),
            }),
        ),
        ("desktop-entry", "linchat".into()),
        (
            "category",
            if toque {
                "call.incoming"
            } else {
                "im.received"
            }
            .into(),
        ),
        // The app plays its own sounds.
        ("suppress-sound", true.into()),
    ]);
    let foto = n.foto.as_deref().and_then(crate::avatar::no_disco);
    if let Some(f) = foto {
        dicas.insert("image-path", format!("file://{}", f.display()).into());
    }
    let acoes: &[&str] = if toque {
        &["default", "Abrir", "atende", "Atender", "recusa", "Recusar"]
    } else {
        &["default", "Abrir"]
    };
    p.notify(
        "Linchat",
        no_lugar_de,
        "linchat",
        &n.titulo,
        corpo,
        acoes,
        &dicas,
        -1,
    )
    .await
}

fn junta(linhas: &mut Vec<String>, nova: String) {
    linhas.push(nova);
    if linhas.len() > LINHAS {
        linhas.drain(..linhas.len() - LINHAS);
    }
}

fn escapa(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Brings the window to the front on Hyprland, which only marks it as urgent
/// when a program asks for focus. Elsewhere the activation token does it.
pub fn foca_no_hyprland() {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return;
    }
    std::thread::spawn(|| {
        let janela = format!("pid:{}", std::process::id());
        let despacha = |args: &[&str]| {
            std::process::Command::new("hyprctl")
                .arg("dispatch")
                .args(args)
                .output()
                .is_ok_and(|s| s.stdout.trim_ascii() == b"ok")
        };
        // 0.55 and newer speak Lua; the older ones, words.
        let _ = despacha(&[&format!("hl.dsp.focus({{ window = \"{janela}\" }})")])
            || despacha(&["focuswindow", &janela]);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_lines_and_escapes_markup() {
        let mut l = Vec::new();
        for i in 0..6 {
            junta(&mut l, i.to_string());
        }
        assert_eq!(l, ["2", "3", "4", "5"]);
        assert_eq!(escapa("a <3 b & c"), "a &lt;3 b &amp; c");
    }
}
