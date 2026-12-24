//! Files on their way to the server. They belong to the app and not to the open
//! conversation: changing conversation neither stops nor misplaces them.

use super::fluido::button;
use crate::api::{self, Servidor};
use crate::{Msg, icones, tarefas::em_segundo_plano, tema};
use iced::widget::{column, container, progress_bar, row, text};
use iced::{Alignment, Element, Length, Task};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone)]
struct Envio {
    id: u64,
    conversa: String,
    nome: String,
    caminho: PathBuf,
    /// What was written in the field when the file was chosen.
    texto: String,
    tam: u64,
    enviado: Arc<AtomicU64>,
    cancelado: Arc<AtomicBool>,
    erro: Option<String>,
}

static ENVIOS: Mutex<Vec<Envio>> = Mutex::new(Vec::new());

fn envios() -> MutexGuard<'static, Vec<Envio>> {
    ENVIOS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Counts what has been read, and stops when the person cancels.
struct Contado {
    arquivo: std::fs::File,
    enviado: Arc<AtomicU64>,
    cancelado: Arc<AtomicBool>,
}

impl Read for Contado {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cancelado.load(Relaxed) {
            return Err(std::io::Error::other("cancelado"));
        }
        let n = self.arquivo.read(buf)?;
        self.enviado.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
}

pub fn comeca(
    srv: Servidor,
    token: String,
    conversa: String,
    nome: String,
    caminho: PathBuf,
    texto: String,
) -> Task<Msg> {
    let tam = std::fs::metadata(&caminho).map_or(0, |m| m.len());
    let envio = Envio {
        id: fastrand::u64(..),
        conversa,
        nome,
        caminho,
        texto,
        tam,
        enviado: Default::default(),
        cancelado: Default::default(),
        erro: None,
    };
    envios().push(envio.clone());
    manda(srv, token, envio)
}

fn manda(srv: Servidor, token: String, e: Envio) -> Task<Msg> {
    let id = e.id;
    em_segundo_plano(
        move || {
            let arquivo =
                std::fs::File::open(&e.caminho).map_err(|_| "não consegui abrir o arquivo")?;
            let corpo = Contado {
                arquivo,
                enviado: e.enviado,
                cancelado: e.cancelado,
            };
            api::envia_arquivo(&srv, &token, &e.conversa, &e.nome, e.tam, corpo, &e.texto)
                .map_err(|e| format!("{e:#}"))
        },
        move |r| Msg::EnvioAcabou(id, r),
    )
}

pub fn acabou(id: u64, r: Result<(), String>) {
    let mut v = envios();
    match r {
        Ok(()) => v.retain(|e| e.id != id),
        Err(erro) => {
            log::warn!("envio de arquivo: {erro}");
            if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                e.erro = Some(erro);
            }
        }
    }
}

pub fn cancela(id: u64) {
    envios().retain(|e| {
        if e.id == id {
            e.cancelado.store(true, Relaxed);
        }
        e.id != id
    });
}

pub fn repete(srv: Servidor, token: String, id: u64) -> Task<Msg> {
    let mut v = envios();
    let Some(e) = v.iter_mut().find(|e| e.id == id && e.erro.is_some()) else {
        return Task::none();
    };
    e.erro = None;
    e.enviado.store(0, Relaxed);
    let e = e.clone();
    drop(v);
    manda(srv, token, e)
}

/// Stops everything (logging out).
pub fn cancela_tudo() {
    for e in envios().drain(..) {
        e.cancelado.store(true, Relaxed);
    }
}

/// Something is moving on the screen.
pub fn andando() -> bool {
    envios().iter().any(|e| e.erro.is_none())
}

/// The cards at the end of the chat of `conversa`.
pub fn cartoes(conversa: &str) -> Vec<Element<'static, Msg>> {
    let v = envios();
    let desta = v.iter().filter(|e| e.conversa == conversa);
    desta.map(cartao).collect()
}

fn cartao(e: &Envio) -> Element<'static, Msg> {
    let c = tema::cores();
    let enviado = e.enviado.load(Relaxed).min(e.tam);
    let legivel = super::chat::tamanho_legivel;
    let estado = match &e.erro {
        Some(erro) => text(format!("Não foi enviado: {erro}"))
            .size(12)
            .color(c.perigo),
        None if enviado == e.tam => text("Terminando…").size(12).color(c.texto_fraco),
        None => text(format!("{} de {}", legivel(enviado), legivel(e.tam)))
            .size(12)
            .color(c.texto_fraco),
    };
    let mut meio = column![
        text(super::chat::trunca_trecho(&e.nome, 44))
            .size(14)
            .font(crate::negrito()),
        estado
    ]
    .spacing(4)
    .width(Length::Fill);
    if e.erro.is_none() {
        meio = meio.push(
            progress_bar(0.0..=e.tam.max(1) as f32, enviado as f32)
                .girth(6)
                .style(move |_| progress_bar::Style {
                    background: c.forte.into(),
                    bar: c.destaque.into(),
                    border: iced::border::rounded(3),
                }),
        );
    }
    let mut linha = row![
        super::efeitos::ico(icones::arquivo(), 30.0, c.destaque),
        meio
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if e.erro.is_some() {
        linha = linha.push(
            button(text("Tentar de novo").size(13))
                .padding([6, 12])
                .style(tema::botao_secundario)
                .on_press(Msg::RepeteEnvio(e.id)),
        );
    }
    let fecha = button(super::efeitos::ico(icones::fechar(), 16.0, c.texto_medio))
        .padding(8)
        .style(tema::botao_icone(false, false))
        .on_press(Msg::CancelaEnvio(e.id));
    let dica = if e.erro.is_some() {
        "Descartar"
    } else {
        "Cancelar envio"
    };
    linha = linha.push(super::efeitos::com_dica(
        fecha,
        dica,
        iced::widget::tooltip::Position::Top,
    ));
    container(
        container(linha)
            .padding(12)
            .max_width(460)
            .style(cartao_estilo),
    )
    .padding(iced::Padding::ZERO.left(72).right(16).top(6).bottom(2))
    .into()
}

/// The box of a file in the chat, sent or on its way.
pub fn cartao_estilo(_: &iced::Theme) -> container::Style {
    container::Style {
        background: Some(tema::cores().lateral.into()),
        border: iced::border::rounded(tema::RAIO_GRANDE),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_stops_the_reading() {
        let caminho = std::env::temp_dir().join(format!("linchat-envio-{}", std::process::id()));
        std::fs::write(&caminho, [7u8; 100]).unwrap();
        let mut c = Contado {
            arquivo: std::fs::File::open(&caminho).unwrap(),
            enviado: Default::default(),
            cancelado: Default::default(),
        };
        let mut buf = [0; 40];
        assert_eq!(c.read(&mut buf).unwrap(), 40);
        assert_eq!(c.enviado.load(Relaxed), 40);
        c.cancelado.store(true, Relaxed);
        assert!(c.read(&mut buf).is_err());
        let _ = std::fs::remove_file(caminho);
    }
}
