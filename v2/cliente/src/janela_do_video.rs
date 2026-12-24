//! A video in a window of its own, for the other monitor. The call says which
//! one ([`SalaAberta::video_solto`]); this opens, draws and closes the window.

use super::*;
use iced::keyboard::{Event as Tecla, Key, key::Named};
use iced::window::{self, Mode};

impl App {
    /// The video that should be in its own window, and its call: the open
    /// conversation or the one in the background.
    fn video_solto(&self) -> Option<(&SalaAberta, &Video)> {
        let aberta = match &self.tela {
            Tela::Sala(s) => Some(&**s),
            _ => None,
        };
        aberta
            .into_iter()
            .chain(self.chamada_ativa.as_deref())
            .find_map(|s| Some((s, s.video_na_outra_janela()?)))
    }

    /// Opens or closes the window to match the call. Runs after every message:
    /// the video may end in many ways (the person stops, leaves, I leave).
    pub(crate) fn acerta_janela_do_video(&mut self) -> Task<Msg> {
        match (&self.janela_do_video, self.video_solto()) {
            (None, Some((_, v))) => {
                let proporcao = v.largura.max(1) as f32 / v.altura.max(1) as f32;
                let mut w = janela(iced::Size::new(960.0, (960.0 / proporcao).round()));
                w.min_size = Some(iced::Size::new(320.0, 180.0));
                let (id, abre) = window::open(w);
                self.janela_do_video = Some(JanelaDoVideo {
                    id,
                    inteira: false,
                    movimento: std::time::Instant::now(),
                });
                abre.discard()
            }
            (Some(j), None) => {
                let id = j.id;
                self.janela_do_video = None;
                if let Tela::Sala(s) = &mut self.tela {
                    s.video_solto = None;
                }
                if let Some(s) = &mut self.chamada_ativa {
                    s.video_solto = None;
                }
                window::close(id)
            }
            _ => Task::none(),
        }
    }

    pub(crate) fn titulo_da_janela(&self, id: window::Id) -> String {
        match self.video_solto() {
            Some((s, v)) if self.e_a_janela_do_video(id) => {
                let nome = (s.pessoas.iter().find(|p| p.id == v.dono))
                    .map_or("Chamada", |p| p.nome.as_str());
                if v.de_tela {
                    format!("Tela de {nome} — Linchat")
                } else {
                    format!("{nome} — Linchat")
                }
            }
            _ => self.titulo(),
        }
    }

    fn e_a_janela_do_video(&self, id: window::Id) -> bool {
        self.janela_do_video.as_ref().is_some_and(|j| j.id == id)
    }

    pub(crate) fn vista_da_janela(&self, id: window::Id) -> Element<'_, Msg> {
        if id == self.janela_id {
            return self.view();
        }
        match (&self.janela_do_video, self.video_solto()) {
            (Some(j), Some((s, v))) if j.id == id => s
                .palco_da_janela(v, j.inteira)
                .map(|m| Msg::DaJanelaDoVideo(Box::new(m))),
            // Closing.
            _ => space().into(),
        }
    }

    pub(crate) fn msg_da_janela_do_video(&mut self, m: Msg) -> Task<Msg> {
        match m {
            // For its call, even with another conversation open.
            Msg::SoltaVideo(_) | Msg::AjustaVolume(..) | Msg::AjustaVolumeTela(..) => {
                match (&mut self.tela, &mut self.chamada_ativa) {
                    (Tela::Sala(s), _) if s.video_solto.is_some() => s.update(m),
                    (_, Some(s)) => s.update(m),
                    _ => Task::none(),
                }
            }
            m => self.atualiza(m),
        }
    }

    /// Events of any window but the main one. What comes back is handled as if
    /// it had happened there.
    pub(crate) fn evento_da_janela_do_video(
        &mut self,
        id: window::Id,
        ev: iced::Event,
    ) -> Option<Msg> {
        let j = self.janela_do_video.as_mut().filter(|j| j.id == id)?;
        match &ev {
            iced::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => {
                j.movimento = std::time::Instant::now();
                None
            }
            iced::Event::Window(window::Event::CloseRequested | window::Event::Closed) => {
                Some(Msg::DaJanelaDoVideo(Box::new(Msg::SoltaVideo(None))))
            }
            // The key release will not reach us: do not leave the mic open.
            iced::Event::Window(window::Event::Unfocused) if self.ptt.ativo => {
                Some(Msg::PttTransmitindo(false))
            }
            iced::Event::Keyboard(Tecla::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) => j.inteira.then_some(Msg::VideoSoltoInteiro),
            iced::Event::Keyboard(Tecla::KeyPressed {
                key: Key::Named(Named::F11),
                ..
            }) => Some(Msg::VideoSoltoInteiro),
            // Push to talk and the shortcuts, but not typing.
            iced::Event::Keyboard(Tecla::KeyPressed {
                key,
                modifiers,
                physical_key,
                ..
            }) => {
                let fala = self.ptt.ativo
                    && ptt::corresponde_completo(&self.ptt.tecla, key, Some(physical_key));
                let atalho = atalhos::combo_de_evento_completo(key, Some(physical_key), *modifiers)
                    .and_then(|c| self.atalhos.acao_na_janela(&c))
                    .is_some();
                (fala || atalho).then_some(Msg::EventoIced(ev))
            }
            iced::Event::Keyboard(Tecla::KeyReleased { .. }) => Some(Msg::EventoIced(ev)),
            _ => None,
        }
    }
}

pub(crate) fn modo_inteiro(inteira: bool) -> Mode {
    if inteira {
        Mode::Fullscreen
    } else {
        Mode::Windowed
    }
}
