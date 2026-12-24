//! Popup over the message field: people after an `@`, commands after a `/`,
//! emoji after a `:`.
//! Arrows move the selection, Tab or Enter picks it, Esc closes.

use iced::widget::{Column, container, mouse_area, row, space, text};
use iced::{Alignment, Element, Length};

use super::chat::{self, SugestaoComando};
use super::fluido::button;
use super::seletor::Emoji;
use crate::avisos::{Conversa, EstadoAvisos, Membro};
use crate::{Msg, fraco, negrito, tema};

pub enum Sugestao<'a> {
    Pessoa(&'a Membro),
    Comando(SugestaoComando),
    Emoji(&'static Emoji),
}

impl Sugestao<'_> {
    pub fn escolhe(&self) -> Msg {
        match self {
            Self::Pessoa(m) => Msg::CompletaMencao(m.name.clone()),
            Self::Comando(c) => Msg::AplicaComandoChat(c.preenche.to_string()),
            Self::Emoji(e) => Msg::CompletaEmoji(e.emoji),
        }
    }

    /// Already typed in full: Enter sends instead of completing.
    pub fn completa(&self, rascunho: &str) -> bool {
        matches!(self, Self::Comando(c) if c.nome == rascunho.trim())
    }
}

pub fn para<'a>(
    rascunho: &str,
    conversa: Option<&'a Conversa>,
    meu_usuario: Option<&str>,
) -> Vec<Sugestao<'a>> {
    let Some(conversa) = conversa else {
        return Vec::new();
    };
    if let Some(filtro) = chat::detecta_comando_rascunho(rascunho) {
        // Só sugere: quem decide é o servidor (login "val47").
        let eh_dev = meu_usuario == Some("val47");
        return chat::filtra_comandos_chat(filtro, eh_dev, conversa.tipo == "grupo")
            .into_iter()
            .map(Sugestao::Comando)
            .collect();
    }
    match chat::detecta_mencao_rascunho(rascunho) {
        Some(p) => chat::filtra_candidatos_mencao(p, &conversa.membros, meu_usuario)
            .into_iter()
            .map(Sugestao::Pessoa)
            .collect(),
        None => super::seletor::detecta(rascunho)
            .map(super::seletor::sugere)
            .unwrap_or_default()
            .into_iter()
            .map(Sugestao::Emoji)
            .collect(),
    }
}

pub fn popup<'a>(
    itens: &[Sugestao<'a>],
    selecionada: usize,
    avisos: &'a EstadoAvisos,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let titulo = match itens.first() {
        Some(Sugestao::Comando(_)) => "Comandos",
        Some(Sugestao::Emoji(_)) => "Emoji",
        _ => "Membros",
    };
    let linhas = itens.iter().enumerate().map(|(i, s)| {
        let ativa = i == selecionada;
        let conteudo = match s {
            Sugestao::Pessoa(m) => row![
                super::avatar::avatar(
                    m.avatar.as_deref(),
                    &m.uid,
                    &m.name,
                    24.0,
                    Some(super::painel::status_de(m, avisos)),
                    if ativa { c.forte } else { c.elevado },
                ),
                text(m.name.as_str()).size(15),
                space().width(Length::Fill),
                text(m.usuario.as_deref().unwrap_or_default())
                    .size(13)
                    .style(fraco),
            ],
            Sugestao::Emoji(e) => row![
                container(text(e.emoji).font(tema::FONTE_EMOJI).size(18)).center_x(24),
                text(format!(":{}:", e.nome)).size(15),
            ],
            Sugestao::Comando(cmd) => row![
                text(cmd.sintaxe).size(15).font(negrito()),
                space().width(Length::Fill),
                text(cmd.descricao).size(13).style(fraco),
            ],
        };
        mouse_area(crate::ui::efeitos::com_marca(
            "sugestao",
            ativa,
            button(conteudo.spacing(10).align_y(Alignment::Center))
                .width(Length::Fill)
                .padding([8, 10])
                .style(tema::aba_solta(ativa))
                .on_press(s.escolhe()),
        ))
        .on_enter(Msg::SelecionaSugestao(i))
        .into()
    });
    let cartao = container(
        Column::new()
            .push(container(text(titulo).size(13).font(negrito()).style(fraco)).padding([4, 10]))
            .extend(linhas)
            .spacing(1),
    )
    .width(Length::Fill)
    .padding(8)
    .style(tema::flutuante);
    super::efeitos::entrada_de("sugestoes", cartao, (0.5, 1.0))
}
