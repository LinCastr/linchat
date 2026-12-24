//! Older messages of a conversation: loading them while scrolling up, going to
//! the message a reply points at, and searching what is not on the screen.

use std::time::Duration;

use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::advanced::widget::{Id, operate};
use iced::widget::scrollable::{AbsoluteOffset, Viewport};
use iced::widget::{container, row, space, text};
use iced::{Alignment, Element, Length, Rectangle, Task, Vector};

use crate::api::{self, PedidoMensagens};
use crate::estado::{Msg, PainelFlutuante, SalaAberta};
use crate::sala::Mensagem;
use crate::tarefas::em_segundo_plano;
use crate::{anim, tema};

pub const ID_ROLAGEM: &str = "chat-rolagem";
pub const ID_BUSCA: &str = "busca-chat";
/// Event: the message just reached by a jump lights up for a moment.
const PISCA: &str = "destaca-mensagem";
/// Pixels from the top at which the next page is asked for.
const PERTO_DO_TOPO: f32 = 500.0;
/// Pixels from the bottom up to which the chat still follows new messages.
const NO_FIM: f32 = 40.0;

#[derive(Debug, Clone)]
pub enum HistoricoMsg {
    Rolou(Viewport),
    /// Conversation, message to go to afterwards, page and whether there is more.
    Chegaram(
        String,
        Option<String>,
        Result<(Vec<Mensagem>, bool), String>,
    ),
    VaiAte(String),
    /// Back to the newest message.
    Presente,
    /// The search field was clicked, or a filter was chosen (the new text).
    AbreBusca,
    EscreveBusca(String),
    Busca,
    /// Search again, the oldest ones first or not.
    Ordena(bool),
    /// Conversation, term searched, oldest first, and what was found.
    Achou(String, String, bool, Result<(Vec<Mensagem>, bool), String>),
    /// Conversation and its pinned messages.
    Fixadas(String, Result<(Vec<Mensagem>, bool), String>),
}

/// The answer of a search.
#[derive(Debug)]
pub struct Achadas {
    pub termo: String,
    pub mensagens: Vec<Mensagem>,
    /// There are more than the ones here.
    pub mais: bool,
    pub antigas_primeiro: bool,
}

#[derive(Debug, Default)]
pub struct Historico {
    /// The server has messages before the first one here.
    pub mais: bool,
    pub carregando: bool,
    pub achadas: Option<Achadas>,
    /// The pinned messages, once their popup asked for them.
    pub fixadas: Option<Vec<Mensagem>>,
    destacada: Option<String>,
    /// Pixels scrolled up from the newest message, and chat areas.
    acima: f32,
    telas: f32,
    /// What arrived meanwhile.
    novas: usize,
}

impl Historico {
    /// Messages shown outside the chat: they may not be in it.
    pub fn fora_do_chat(&self) -> impl Iterator<Item = &Mensagem> {
        let achadas = self.achadas.iter().flat_map(|a| &a.mensagens);
        achadas.chain(self.fixadas.iter().flatten())
    }

    pub fn no_fim(&self) -> bool {
        self.acima <= NO_FIM
    }

    /// How strongly the message `id` is lit, from 0 to 1.
    pub fn destaque(&self, id: &str) -> f32 {
        if self.destacada.as_deref() != Some(id) {
            return 0.0;
        }
        anim::progresso(PISCA).map_or(0.0, |p| (1.0 - p).min(1.0 / 3.0) * 3.0)
    }
}

impl SalaAberta {
    /// A message is about to enter the list. Who is reading the old ones stays
    /// where they are; who sent it, or was at the end, sees it.
    pub(crate) fn acompanha(&mut self, eh_minha: bool) -> Task<Msg> {
        if self.historico.no_fim() {
            anim::dispara(anim::CHEGOU, anim::EMPURRA);
            return Task::none();
        }
        if eh_minha {
            return ao_fim();
        }
        self.historico.novas += 1;
        match anim::altura(&id_do_chat(&self.entrada.sala)) {
            Some(antes) => operate(Segura { antes }),
            None => Task::none(),
        }
    }

    /// Over the field while the old messages are on the screen.
    pub(crate) fn barra_do_presente<'a>(&self) -> Option<Element<'a, Msg>> {
        let n = self.historico.novas;
        if n == 0 && self.historico.telas < 1.5 {
            return None;
        }
        let aviso = match n {
            0 => "Você está vendo mensagens antigas".to_string(),
            1 => "1 mensagem nova".to_string(),
            n => format!("{n} mensagens novas"),
        };
        let c = tema::cores();
        Some(super::fluido::viaja_e_cresce(
            "barra-do-presente".into(),
            super::fluido::button(
                row![
                    text(aviso).size(14).font(tema::media()),
                    space().width(Length::Fill),
                    text("Ir para o presente").size(14).font(tema::media()),
                    super::efeitos::ico(crate::icones::seta_baixo(), 16.0, c.texto),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 14])
            .style(tema::botao_do_presente)
            .on_press(Msg::Historico(HistoricoMsg::Presente)),
        ))
    }

    fn pede_antigas(&mut self, desde: Option<String>) -> Task<Msg> {
        let Some(antes) = self.mensagens.first().map(|m| m.id.clone()) else {
            return Task::none();
        };
        if self.historico.carregando || !self.historico.mais {
            return Task::none();
        }
        self.historico.carregando = true;
        let (srv, token, sala) = (
            self.entrada.servidor.clone(),
            self.entrada.token.clone(),
            self.entrada.sala.clone(),
        );
        let conversa = sala.clone();
        em_segundo_plano(
            move || {
                let pedido = PedidoMensagens::Antes {
                    antes: &antes,
                    desde: desde.as_deref(),
                };
                let r =
                    api::mensagens(&srv, &token, &conversa, pedido).map_err(|e| format!("{e:#}"));
                (desde, r)
            },
            move |(ate, r)| Msg::Historico(HistoricoMsg::Chegaram(sala.clone(), ate, r)),
        )
    }

    pub(crate) fn aplica_historico(&mut self, msg: HistoricoMsg) -> Task<Msg> {
        match msg {
            HistoricoMsg::Rolou(v) => {
                // Anchored to the bottom: the offset counts from there.
                let ate_o_topo =
                    v.content_bounds().height - v.bounds().height - v.absolute_offset().y;
                self.historico.acima = v.absolute_offset().y;
                self.historico.telas = v.absolute_offset().y / v.bounds().height.max(1.0);
                if self.historico.no_fim() {
                    self.historico.novas = 0;
                }
                if ate_o_topo < PERTO_DO_TOPO {
                    return self.pede_antigas(None);
                }
            }
            HistoricoMsg::Chegaram(sala, ate, r) => {
                if sala != self.entrada.sala {
                    return Task::none();
                }
                self.historico.carregando = false;
                match r {
                    Ok((mut antigas, mais)) => {
                        self.historico.mais = mais;
                        antigas.retain(|a| self.mensagens.iter().all(|m| m.id != a.id));
                        antigas.append(&mut self.mensagens);
                        self.mensagens = antigas;
                        self.sincroniza_selecionaveis();
                        let extras = self.prepara_mensagens();
                        return match ate {
                            Some(id) => Task::batch([extras, vai_ate(id)]),
                            None => extras,
                        };
                    }
                    Err(e) => self.aviso = Some(format!("Não deu para carregar: {e}")),
                }
            }
            HistoricoMsg::Presente => {
                self.nao_lidas = 0;
                self.primeira_nao_lida_id = None;
                self.historico.novas = 0;
                return ao_fim();
            }
            HistoricoMsg::VaiAte(id) => {
                self.painel = None;
                self.historico.destacada = Some(id.clone());
                if self.mensagens.iter().any(|m| m.id == id) {
                    return vai_ate(id);
                }
                if !self.historico.mais {
                    self.aviso = Some("Essa mensagem não existe mais.".into());
                    return Task::none();
                }
                return self.pede_antigas(Some(id));
            }
            HistoricoMsg::AbreBusca => {
                self.painel = Some(PainelFlutuante::Busca);
                return foca_busca();
            }
            HistoricoMsg::EscreveBusca(termo) => {
                self.busca_chat = termo;
                return foca_busca();
            }
            HistoricoMsg::Busca => {
                let antigas = self
                    .historico
                    .achadas
                    .as_ref()
                    .is_some_and(|a| a.antigas_primeiro);
                return self.busca(self.busca_chat.trim().to_string(), antigas);
            }
            HistoricoMsg::Ordena(antigas) => {
                if let Some(a) = &self.historico.achadas {
                    return self.busca(a.termo.clone(), antigas);
                }
            }
            HistoricoMsg::Achou(sala, termo, antigas_primeiro, r) => {
                // The field was cleared (or the conversation left) meanwhile.
                if sala != self.entrada.sala || self.busca_chat.is_empty() {
                    return Task::none();
                }
                match r {
                    Ok((mut mensagens, mais)) => {
                        // They come in the order of the conversation.
                        if !antigas_primeiro {
                            mensagens.reverse();
                        }
                        self.historico.achadas = Some(Achadas {
                            termo,
                            mensagens,
                            mais,
                            antigas_primeiro,
                        });
                        return self.indexa_imagens();
                    }
                    Err(e) => self.aviso = Some(format!("A busca falhou: {e}")),
                }
            }
            HistoricoMsg::Fixadas(sala, r) => {
                if sala != self.entrada.sala {
                    return Task::none();
                }
                match r {
                    Ok((fixadas, _)) => {
                        self.historico.fixadas = Some(fixadas);
                        return self.indexa_imagens();
                    }
                    Err(e) => {
                        self.painel = None;
                        self.aviso = Some(format!("Não deu para ver as fixadas: {e}"));
                    }
                }
            }
        }
        Task::none()
    }

    fn busca(&mut self, termo: String, antigas_primeiro: bool) -> Task<Msg> {
        if termo.is_empty() {
            return Task::none();
        }
        self.painel = None;
        let (srv, token, sala) = (
            self.entrada.servidor.clone(),
            self.entrada.token.clone(),
            self.entrada.sala.clone(),
        );
        let (conversa, t) = (sala.clone(), termo.clone());
        em_segundo_plano(
            move || {
                let pedido = PedidoMensagens::Busca {
                    termo: &t,
                    antigas_primeiro,
                };
                api::mensagens(&srv, &token, &conversa, pedido).map_err(|e| format!("{e:#}"))
            },
            move |r| {
                Msg::Historico(HistoricoMsg::Achou(
                    sala.clone(),
                    termo.clone(),
                    antigas_primeiro,
                    r,
                ))
            },
        )
    }

    pub(crate) fn pede_fixadas(&self) -> Task<Msg> {
        let (srv, token, sala) = (
            self.entrada.servidor.clone(),
            self.entrada.token.clone(),
            self.entrada.sala.clone(),
        );
        let conversa = sala.clone();
        em_segundo_plano(
            move || {
                api::mensagens(&srv, &token, &conversa, PedidoMensagens::Fixadas)
                    .map_err(|e| format!("{e:#}"))
            },
            move |r| Msg::Historico(HistoricoMsg::Fixadas(sala.clone(), r)),
        )
    }
}

fn foca_busca() -> Task<Msg> {
    use iced::widget::operation::{focus, move_cursor_to_end};
    Task::batch([focus(ID_BUSCA), move_cursor_to_end(ID_BUSCA)])
}

/// Line over the oldest message while there are more on the server.
pub fn carregando<'a>() -> Element<'a, Msg> {
    container(
        text("Carregando mensagens antigas…")
            .size(14)
            .color(tema::texto_apagado()),
    )
    .center_x(Length::Fill)
    .align_y(Alignment::Center)
    .padding(16)
    .into()
}

pub fn id_da_linha(id: &str) -> Id {
    Id::from(format!("linha-{id}"))
}

/// Scrolls until the message is in the middle of the chat and lights it.
fn vai_ate(id: String) -> Task<Msg> {
    operate(Acha {
        alvo: id_da_linha(&id),
        vista: None,
        linha: None,
    })
    .then(|y| {
        anim::dispara(PISCA, Duration::from_millis(1800));
        iced::widget::operation::scroll_to(ID_ROLAGEM, AbsoluteOffset { x: 0.0, y })
    })
}

fn ao_fim() -> Task<Msg> {
    iced::widget::operation::scroll_to(ID_ROLAGEM, AbsoluteOffset { x: 0.0, y: 0.0 })
}

pub fn id_do_chat(sala: &str) -> String {
    format!("chat-{sala}")
}

/// The content grew at its end since it was `antes` tall: scrolls up as much,
/// so that what is on the screen stays there.
struct Segura {
    antes: f32,
}

impl Operation<Msg> for Segura {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Msg>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        conteudo: Rectangle,
        translacao: Vector,
        estado: &mut dyn Scrollable,
    ) {
        if id == Some(&Id::new(ID_ROLAGEM)) {
            let do_fim = conteudo.height - bounds.height - translacao.y;
            estado.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(do_fim + (conteudo.height - self.antes).max(0.0)),
            });
        }
    }
}

/// Finds how far from the bottom the chat must be to center a message.
struct Acha {
    alvo: Id,
    /// Chat area and its content.
    vista: Option<(Rectangle, Rectangle)>,
    linha: Option<Rectangle>,
}

impl Operation<f32> for Acha {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.alvo) {
            self.linha = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        conteudo: Rectangle,
        _: Vector,
        _: &mut dyn Scrollable,
    ) {
        if id == Some(&Id::new(ID_ROLAGEM)) {
            self.vista = Some((bounds, conteudo));
        }
    }

    fn finish(&self) -> Outcome<f32> {
        match (self.vista, self.linha) {
            (Some((vista, conteudo)), Some(linha)) => {
                Outcome::Some(do_fundo(vista.height, conteudo, linha))
            }
            _ => Outcome::None,
        }
    }
}

fn do_fundo(vista: f32, conteudo: Rectangle, linha: Rectangle) -> f32 {
    let maximo = (conteudo.height - vista).max(0.0);
    let topo = linha.y - conteudo.y - (vista - linha.height) / 2.0;
    (maximo - topo).clamp(0.0, maximo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::{Point, Size};

    #[test]
    fn centers_the_message_counting_from_the_bottom() {
        let r = |y, h| Rectangle::new(Point::new(0.0, y), Size::new(500.0, h));
        let conteudo = r(100.0, 2000.0);
        // In the middle of the content: 1000 from its top, view of 400.
        assert_eq!(do_fundo(400.0, conteudo, r(1080.0, 40.0)), 800.0);
        // First and last messages stop at the ends.
        assert_eq!(do_fundo(400.0, conteudo, r(100.0, 40.0)), 1600.0);
        assert_eq!(do_fundo(400.0, conteudo, r(2060.0, 40.0)), 0.0);
        // Everything fits: nothing to scroll.
        assert_eq!(do_fundo(400.0, r(0.0, 300.0), r(20.0, 40.0)), 0.0);
    }
}
