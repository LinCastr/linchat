//! Linchat v2 — cliente desktop nativo.
//!
//! Primeira versão com janela: entrar na conta, ver e entrar em salas, chat,
//! voz e compartilhar tela com o som dos apps escolhidos. Conversa com o
//! servidor ATUAL (v1), então convive na mesma sala com quem usa o site.

mod anim;
mod api;
mod app_evento;
mod app_geral;
mod app_update;
mod app_view;
mod apps_instalados;
mod atalhos;
mod atividade;
mod avatar;
mod avisos;
mod captura_camera;
mod captura_tela;
mod cosmeticos;
mod desempenho;
mod dispositivos;
mod eco;
mod escuta;
mod estado;
mod gifanim;
mod glibc;
mod icones;
mod instancia;
mod janela_do_video;
mod jogos_detectaveis;
mod jogos_registrados;
mod migracao;
mod notifica;
mod portal_tela;
mod prefs_conversas;
mod ptt;
mod relatorio;
mod ruido;
mod sala;
#[cfg(test)]
mod sala_testes;
mod sala_update;
mod sala_view;
mod sistema_audio;
mod som;
mod tarefas;
mod telas;
mod tema;
mod timbre;
mod ui;
mod volumes;

use std::collections::HashMap;

use crate::ui::fluido::{button, scrollable};
use iced::widget::{Column, container, image, row, space, svg, text, text_input};
use iced::{Alignment, Element, Font, Length, Subscription, Task, font};
use tokio::sync::mpsc;

use api::{Eu, Servidor};
use ptt::PttConfig;
use sala::{Comando, Evento, Mensagem, Pessoa};

pub(crate) use estado::*;
pub(crate) use tarefas::*;
pub(crate) use telas::*;

fn main() -> iced::Result {
    // O iced pede a GPU de alto desempenho quando nada é dito, e num notebook
    // híbrido isso acorda a dedicada só pra desenhar a janela. A integrada dá
    // conta e gasta menos bateria. Quem quiser a dedicada define a variável.
    if std::env::var_os("WGPU_POWER_PREF").is_none() {
        // SAFETY: primeira linha do main, antes de existir qualquer outra thread.
        unsafe { std::env::set_var("WGPU_POWER_PREF", "low") };
    }
    if instancia::mostra_a_aberta() {
        return Ok(());
    }
    migracao::roda();
    desempenho::carrega();
    relatorio::carrega();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(
        "info,iced_winit=warn,winit=warn,wgpu=warn,naga=warn,zbus=warn,tracing=warn,fontdb=error",
    ))
    .format_timestamp_millis()
    .target(relatorio::alvo_do_log())
    .init();
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::capture();
        log::error!("PANIC DETECTADO: {info}\n{bt:?}");
        eprintln!("PANIC DETECTADO: {info}\n{bt:?}");
    }));
    let _ = rustls::crypto::ring::default_provider().install_default();
    tema::carrega_tema_salvo();

    // A daemon, not an application: it goes on without a window, in the tray.
    let mut app =
        iced::daemon(App::novo, App::update, App::vista_da_janela).title(App::titulo_da_janela);
    // One static file per weight: the variable font registers as "Light", so
    // every regular text silently fell back to the system font.
    for f in tema::ARQUIVOS_DA_FONTE {
        app = app.font(f);
    }
    // Fontes do "Estilo do nome exibido".
    for f in ui::nome::ARQUIVOS {
        app = app.font(f);
    }
    app.default_font(tema::FONTE)
        .subscription(App::subscription)
        .theme(|_: &App, _| tema::tema_iced())
        .run()
}

/// Arguments the entry in `~/.config/autostart` may have.
pub(crate) const NA_BANDEJA: &str = "--na-bandeja";

pub(crate) fn janela(tamanho: iced::Size) -> iced::window::Settings {
    #[allow(unused_mut)] // só é mexido no Linux
    let mut w = iced::window::Settings {
        size: tamanho,
        min_size: Some(iced::Size::new(760.0, 480.0)),
        icon: iced::window::icon::from_file_data(include_bytes!("../assets/icone-256.png"), None)
            .ok(),
        exit_on_close_request: false,
        ..Default::default()
    };
    // No Wayland o ícone da barra de tarefas não vem da janela: vem do
    // arquivo `.desktop` cujo nome bate com este id (linchat.desktop).
    #[cfg(target_os = "linux")]
    {
        w.platform_specific.application_id = "linchat".into();
    }
    w
}
