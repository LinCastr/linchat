//! Janela "Encaminhar para": escolhe uma ou várias conversas, mensagem
//! opcional e envia. O servidor copia a mensagem original (o cliente só diz qual).

use crate::ui::fluido::button;
use iced::widget::{column, container, row, text, text_input};
use iced::{Alignment, Background, Element, Length};

use crate::avisos::Conversa;
use crate::ui::conversa::{InfoConversa, icone_da_conversa};
use crate::ui::efeitos::ico;
use crate::ui::escolha;
use crate::{Msg, fraco, icones, nome_da_conversa, tema, texto_perigo};

#[derive(Debug, Clone)]
pub struct EstadoEncaminhar {
    /// Conversa onde a mensagem está e id dela.
    pub origem: String,
    pub mensagem: String,
    /// Resumo mostrado na janela ("1 imagem", trecho do texto…).
    pub resumo: String,
    pub miniatura: Option<iced::widget::image::Handle>,
    pub busca: String,
    pub marcadas: Vec<String>,
    pub extra: String,
    pub enviando: bool,
    pub erro: Option<String>,
}

impl EstadoEncaminhar {
    pub fn novo(
        origem: String,
        mensagem: String,
        resumo: String,
        miniatura: Option<iced::widget::image::Handle>,
    ) -> Self {
        Self {
            origem,
            mensagem,
            resumo,
            miniatura,
            busca: String::new(),
            marcadas: Vec::new(),
            extra: String::new(),
            enviando: false,
            erro: None,
        }
    }

    pub fn alterna(&mut self, id: &str) {
        if let Some(i) = self.marcadas.iter().position(|c| c == id) {
            self.marcadas.remove(i);
        } else {
            self.marcadas.push(id.to_string());
        }
    }
}

/// Conversas que casam com a busca (nome da conversa ou de quem está nela).
pub fn filtra<'a>(
    conversas: &'a [Conversa],
    busca: &str,
    meu_usuario: Option<&str>,
) -> Vec<&'a Conversa> {
    let b = busca.trim().to_lowercase();
    conversas
        .iter()
        .filter(|c| {
            b.is_empty()
                || nome_da_conversa(c, meu_usuario).to_lowercase().contains(&b)
                || c.membros.iter().any(|m| m.name.to_lowercase().contains(&b))
        })
        .collect()
}

fn subtitulo(c: &Conversa, meu_usuario: Option<&str>) -> String {
    if c.tipo == "grupo" {
        let nomes: Vec<&str> = c
            .membros
            .iter()
            .filter(|m| m.usuario.as_deref() != meu_usuario)
            .map(|m| m.name.as_str())
            .collect();
        match nomes.len() {
            0..=3 => nomes.join(", "),
            n => format!("{}, {} e {} outros", nomes[0], nomes[1], n - 2),
        }
    } else {
        c.membros
            .iter()
            .find(|m| m.usuario.as_deref() != meu_usuario)
            .and_then(|m| m.usuario.clone())
            .unwrap_or_default()
    }
}

pub fn modal<'a>(
    est: &'a EstadoEncaminhar,
    conversas: &'a [Conversa],
    meu_usuario: Option<&'a str>,
    app: iced::Size,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let linhas = filtra(conversas, &est.busca, meu_usuario)
        .into_iter()
        .map(|conv| {
            let nome = nome_da_conversa(conv, meu_usuario);
            let info = InfoConversa {
                conversa: conv,
                meu_usuario,
                perfil: None,
            };
            escolha::linha(
                icone_da_conversa(Some(&info), &nome, 32.0, c.elevado),
                nome,
                subtitulo(conv, meu_usuario),
                est.marcadas.contains(&conv.id),
                Msg::EncaminhaAlterna(conv.id.clone()),
            )
        })
        .collect();
    let n = est.marcadas.len();
    let enviar = button(
        row![
            text("Enviar").size(16).font(tema::media()),
            ico(icones::enviar(), 20.0, c.sobre_destaque),
        ]
        .spacing(8)
        .height(Length::Fill)
        .align_y(Alignment::Center),
    )
    .height(40)
    .padding([0, 16])
    .style(tema::botao_primario)
    .on_press_maybe((n > 0 && !est.enviando).then_some(Msg::EncaminhaEnvia));

    // The message, quoted: a bar on the left and its picture on the right.
    let figura = est.miniatura.is_some();
    let previa = row![
        container(iced::widget::space().width(4).height(Length::Fill)).style(move |_| {
            container::Style {
                background: Some(Background::Color(c.forte)),
                border: iced::border::rounded(2),
                ..Default::default()
            }
        })
    ]
    .extend(figura.then(|| ico(icones::imagem(), 20.0, c.texto_medio)))
    .push(
        container(text(&est.resumo).size(16).style(fraco))
            .width(Length::Fill)
            .clip(true),
    )
    .extend(est.miniatura.clone().map(|h| {
        iced::widget::image(h)
            .width(56)
            .height(56)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(tema::RAIO / 2.0)
            .into()
    }))
    .spacing(12)
    .height(if figura { 56 } else { 40 })
    .align_y(Alignment::Center);
    let mut rodape = column![
        previa,
        row![
            text_input("Adicione uma mensagem opcional…", &est.extra)
                .on_input(Msg::EncaminhaExtra)
                .on_submit(Msg::EncaminhaEnvia)
                .padding([9, 16])
                .size(16)
                .style(tema::campo_escuro),
            enviar,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(16);
    if let Some(e) = &est.erro {
        rodape = rodape.push(text(e.clone()).size(14).style(texto_perigo));
    }
    escolha::Janela {
        titulo: "Encaminhar para",
        subtitulo: "Selecione onde você quer compartilhar esta mensagem.",
        busca: crate::ui::efeitos::campo_de_busca(
            "busca-encaminhar",
            "Buscar",
            &est.busca,
            Msg::EncaminhaBusca,
            None,
        ),
        linhas,
        vazio: "Nenhuma conversa encontrada.",
        rodape: rodape.into(),
        altura_do_rodape: 160.0,
        fecha: Msg::FechaEncaminhar,
        app,
    }
    .cartao()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn alterna_marca_e_desmarca() {
        let mut e = EstadoEncaminhar::novo("a".into(), "m".into(), "x".into(), None);
        e.alterna("c1");
        e.alterna("c2");
        e.alterna("c1");
        assert_eq!(e.marcadas, vec!["c2".to_string()]);
    }
}
