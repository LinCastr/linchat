//! One Linchat per session: opening it again brings the window of the one
//! already running, which may be only in the tray.

use futures_util::sink::SinkExt;
use iced::futures::channel::mpsc::Sender;

use crate::Msg;

const NOME: &str = "io.github.lincastr.Linchat";
const CAMINHO: &str = "/io/github/lincastr/Linchat";

#[zbus::proxy(
    interface = "io.github.lincastr.Linchat",
    default_service = "io.github.lincastr.Linchat",
    default_path = "/io/github/lincastr/Linchat"
)]
trait Aberto {
    fn mostra(&self, ficha: &str) -> zbus::Result<()>;
}

struct Servico(Sender<Msg>);

#[zbus::interface(name = "io.github.lincastr.Linchat")]
impl Servico {
    /// `ficha` is the xdg-activation token the launcher gave, or empty.
    async fn mostra(&mut self, ficha: &str) {
        if !ficha.is_empty() {
            smithay_clipboard::activate(ficha.to_owned());
        }
        let _ = self.0.send(Msg::MostraJanela).await;
    }
}

/// Asks the running Linchat, if there is one, to show its window.
pub fn mostra_a_aberta() -> bool {
    // Reopened by its own update: the old one is still on its way out.
    if std::env::var_os("LINCHAT_ATUALIZADO").is_some() {
        return false;
    }
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return false;
    };
    let pede = async {
        let bus = zbus::Connection::session().await?;
        let ficha = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
        AbertoProxy::new(&bus).await?.mostra(&ficha).await
    };
    rt.block_on(async {
        let espera = std::time::Duration::from_secs(2);
        matches!(tokio::time::timeout(espera, pede).await, Ok(Ok(())))
    })
}

pub fn eventos(_: &()) -> impl iced::futures::Stream<Item = Msg> + use<> {
    iced::stream::channel(4, |saida: Sender<Msg>| async move {
        if let Err(e) = atende(saida).await {
            log::warn!("[instancia] {e}");
        }
    })
}

async fn atende(saida: Sender<Msg>) -> zbus::Result<()> {
    let bus = zbus::Connection::session().await?;
    bus.object_server().at(CAMINHO, Servico(saida)).await?;
    // No flags: waits in line for the name while an old one is closing.
    bus.request_name_with_flags(NOME, Default::default())
        .await?;
    std::future::pending().await
}
