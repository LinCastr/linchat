//! Peças da tela de conversa (C3): cabeçalho, separador de dia, mensagem de
//! sistema e o texto de data das mensagens.

use crate::ui::fluido::button;
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use iced::widget::{container, row, space, svg, text};
use iced::{Alignment, Background, Border, Element, Length};

use crate::avisos::{Conversa, Membro};
use crate::estado::PainelFlutuante;
use crate::ui::texto_sel::texto_sel;
use crate::{Msg, botao_icone, fraco, icones, negrito, tema, ui};

const MESES: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

/// "13 de outubro de 2026".
pub fn data_por_extenso(d: NaiveDate) -> String {
    format!(
        "{} de {} de {}",
        d.day(),
        MESES[d.month0() as usize],
        d.year()
    )
}

fn dia_local(ts_ms: i64) -> Option<NaiveDate> {
    Local
        .timestamp_millis_opt(ts_ms)
        .single()
        .map(|d| d.date_naive())
}

/// Os dois instantes caem no mesmo dia (no fuso do usuário)?
pub fn mesmo_dia(a_ms: i64, b_ms: i64) -> bool {
    dia_local(a_ms) == dia_local(b_ms)
}

/// Horário da mensagem como no Discord: só a hora hoje ("22:54"),
/// "Ontem às 22:41" ontem e a data inteira antes ("19/10/2026, 22:41").
pub fn quando(ts_ms: i64) -> String {
    quando_em(ts_ms, Local::now().date_naive())
}

/// Only the hour: "22:54".
pub fn hora(ts_ms: i64) -> String {
    let d = Local.timestamp_millis_opt(ts_ms).single();
    d.map(|d| d.format("%H:%M").to_string()).unwrap_or_default()
}

fn quando_em(ts_ms: i64, hoje: NaiveDate) -> String {
    let Some(d) = Local.timestamp_millis_opt(ts_ms).single() else {
        return String::new();
    };
    let hora = d.format("%H:%M");
    match (hoje - d.date_naive()).num_days() {
        0 => hora.to_string(),
        1 => format!("Ontem às {hora}"),
        _ => format!("{}, {hora}", d.format("%d/%m/%Y")),
    }
}

/// Linha fina com a data no meio, entre dias diferentes.
pub fn separador_de_dia<'a>(ts_ms: i64) -> Element<'a, Msg> {
    let c = tema::cores();
    let rotulo = dia_local(ts_ms).map(data_por_extenso).unwrap_or_default();
    let linha = || {
        container(space().height(1))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.borda)),
                ..Default::default()
            })
    };
    container(
        row![linha(), text(rotulo).size(12).style(fraco), linha()]
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .padding(iced::Padding::from([0, 16]).top(16))
    .into()
}

/// O texto da linha de sistema com o nome de `quem` clicável (abre a prévia do
/// perfil). Sem `quem`, ou se o nome não aparece no texto, vai como texto puro.
fn texto_com_nome<'a>(conteudo: &str, quem: Option<&str>, cor: iced::Color) -> Element<'a, Msg> {
    let Some((nome, pos)) = quem
        .filter(|q| !q.is_empty())
        .and_then(|q| conteudo.find(q).map(|p| (q, p)))
    else {
        return texto_sel(conteudo, 16.0, cor).into();
    };
    let (antes, depois) = (&conteudo[..pos], &conteudo[pos + nome.len()..]);
    let id = format!("sis-nome-{nome}");
    let t = crate::anim::t(&id);
    // Como no Discord: a frase apagada, o nome em destaque.
    let cor_nome = tema::mistura(tema::texto_forte(), tema::cores().destaque, t);
    row![
        texto_sel(antes, 16.0, cor),
        crate::ui::efeitos::com_hover(
            &id,
            iced::widget::mouse_area(
                text(nome.to_string())
                    .size(16)
                    .font(tema::media())
                    .color(cor_nome)
            )
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(Msg::AbrePrevia {
                uid: None,
                nome: nome.to_string(),
                app: false,
            }),
        ),
        texto_sel(depois, 16.0, cor),
    ]
    .wrap()
    .into()
}

/// Mensagem de sistema. O ícone diz o tipo (chamada verde, perdida vermelha,
/// entrada seta verde, saída seta vermelha); o texto é sempre apagado.
pub fn linha_de_sistema<'a>(
    tipo: &str,
    texto: &'a str,
    ts_ms: i64,
    extra: &'a crate::sala::MensagemExtra,
    meu_uid: Option<&str>,
) -> Element<'a, Msg> {
    if tipo == "fixou" {
        return linha_de_fixada(ts_ms, extra);
    }
    let c = tema::cores();
    let perdi = tipo == "chamada"
        && meu_uid.is_some_and(|u| extra.perdeu.iter().any(|p| p == u))
        && extra.quem.is_some()
        && extra.duracao.is_some();
    let (icone, cor_icone, cor_texto, conteudo): (_, _, _, String) = if perdi {
        (
            icones::chamada_perdida(),
            c.perigo,
            c.texto_fraco,
            format!(
                "Você perdeu uma chamada de {} que durou {}.",
                extra.quem.as_deref().unwrap_or(""),
                extra.duracao.as_deref().unwrap_or("")
            ),
        )
    } else {
        match tipo {
            "chamada" => (
                icones::chamada(),
                c.sucesso_forte,
                c.texto_fraco,
                texto.to_string(),
            ),
            "perdida" => (
                icones::chamada_perdida(),
                c.perigo,
                c.texto_fraco,
                texto.to_string(),
            ),
            _ if texto.contains(" adicionou ") || texto.contains(" entrou ") => (
                icones::seta_direita(),
                c.sucesso_forte,
                c.texto_fraco,
                texto.to_string(),
            ),
            _ if texto.contains(" removeu ") || texto.contains(" saiu ") => (
                icones::esquerda(),
                c.perigo,
                c.texto_fraco,
                texto.to_string(),
            ),
            _ => (
                icones::mensagem(),
                c.texto_fraco,
                c.texto_fraco,
                texto.to_string(),
            ),
        }
    };
    container(
        row![
            // Same columns as the messages: icon under the pictures.
            container(
                svg(icone)
                    .width(18)
                    .height(18)
                    .style(tema::icone_cor(cor_icone))
            )
            .center_x(40),
            space().width(16),
            // Narrow window: what does not fit goes to the next line.
            row![
                texto_com_nome(&conteudo, extra.quem.as_deref(), cor_texto),
                texto_sel(quando(ts_ms), 12.0, tema::texto_apagado()),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap(),
        ]
        .align_y(Alignment::Center),
    )
    .padding(iced::Padding::from([8, 16]).bottom(4))
    .into()
}

/// "X fixou uma mensagem": the message and the list of them are links.
fn linha_de_fixada<'a>(ts_ms: i64, extra: &'a crate::sala::MensagemExtra) -> Element<'a, Msg> {
    use iced::widget::span;
    let c = tema::cores();
    let link = |t: &'a str, msg| {
        span::<Msg, iced::Font>(t)
            .font(tema::media())
            .color(tema::texto_forte())
            .link(msg)
    };
    let quem = extra.quem.as_deref().unwrap_or("Alguém");
    let previa = Msg::AbrePrevia {
        uid: None,
        nome: quem.to_string(),
        app: false,
    };
    let alvo = extra.alvo.clone().unwrap_or_default();
    let frase = iced::widget::rich_text![
        link(quem, previa),
        span(" fixou "),
        link(
            "uma mensagem",
            Msg::Historico(ui::historico::HistoricoMsg::VaiAte(alvo))
        ),
        span(" nesta conversa. Ver todas as "),
        link(
            "mensagens fixadas",
            Msg::AlternaPainel(PainelFlutuante::Fixadas)
        ),
        span(". "),
        span(quando(ts_ms)).size(12).color(tema::texto_apagado()),
    ]
    .size(16)
    .color(c.texto_fraco)
    .on_link_click(|m| m);
    container(
        row![
            container(ui::efeitos::ico(icones::pin(), 18.0, c.texto_fraco)).center_x(40),
            container(frase).width(Length::Fill),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .padding(iced::Padding::from([8, 16]).bottom(4))
    .into()
}

/// O que o cabeçalho sabe da conversa (vem do canal de avisos).
pub struct InfoConversa<'a> {
    pub conversa: &'a Conversa,
    pub meu_usuario: Option<&'a str>,
    /// Full profile of the other person, once it arrived (direct conversations).
    pub perfil: Option<&'a crate::api::PerfilCompleto>,
}

impl InfoConversa<'_> {
    fn outros(&self) -> Vec<&Membro> {
        self.conversa
            .membros
            .iter()
            .filter(|m| m.usuario.as_deref() != self.meu_usuario)
            .collect()
    }
}

/// What an empty conversation shows: who it is with and that it starts here.
pub fn comeco<'a>(info: Option<&InfoConversa<'a>>, titulo: &str) -> Element<'a, Msg> {
    let grupo = info.is_some_and(|i| i.conversa.tipo == "grupo");
    iced::widget::column![
        icone_da_conversa(info, titulo, 80.0, tema::cores().fundo),
        text(titulo.to_string()).size(28).font(negrito()),
        text(if grupo {
            format!("Este é o começo do grupo {titulo}.")
        } else {
            format!("Este é o começo da sua conversa com {titulo}.")
        })
        .size(15)
        .style(fraco),
    ]
    .spacing(10)
    .padding(16)
    .into()
}

/// O ícone da conversa em `tamanho` px (foto da pessoa, ou ícone do grupo).
pub fn icone_da_conversa<'a>(
    info: Option<&InfoConversa<'a>>,
    nome: &str,
    tamanho: f32,
    fundo: iced::Color,
) -> Element<'a, Msg> {
    let Some(info) = info else {
        return ui::avatar::avatar(None, nome, nome, tamanho, None, fundo);
    };
    let outros = info.outros();
    if info.conversa.tipo == "grupo" {
        let membros: Vec<ui::avatar::MembroDoIcone<'_>> = outros
            .iter()
            .map(|m| ui::avatar::MembroDoIcone {
                chave: &m.uid,
                nome: &m.name,
                url: m.avatar.as_deref(),
            })
            .collect();
        ui::avatar::icone_grupo(info.conversa.icone.as_deref(), &membros, tamanho, fundo)
    } else {
        let m = outros.first();
        ui::avatar::avatar(
            m.and_then(|m| m.avatar.as_deref()),
            m.map_or(nome, |m| m.uid.as_str()),
            nome,
            tamanho,
            m.and_then(|m| m.status.as_deref()),
            fundo,
        )
    }
}

/// O menu do botão "+" do campo de texto.
pub fn menu_mais<'a>(pode_anexar: bool, em_chamada: bool, eh_grupo: bool) -> Element<'a, Msg> {
    let c = tema::cores();
    let item = |icone: iced::widget::svg::Handle, rotulo: &'static str, msg: Option<Msg>| {
        let ativo = msg.is_some();
        button(
            row![
                svg(icone)
                    .width(18)
                    .height(18)
                    .style(tema::icone_cor(c.texto_medio)),
                text(rotulo).size(14),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 12])
        .style(move |_, st| button::Style {
            background: matches!(st, button::Status::Hovered).then_some(Background::Color(c.forte)),
            text_color: if ativo { c.texto } else { c.texto_fraco },
            border: Border {
                radius: tema::RAIO.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press_maybe(msg.clone())
    };
    let mut itens = iced::widget::column![
        item(
            icones::anexo(),
            "Enviar arquivo",
            pode_anexar.then_some(Msg::EscolheArquivoImagem)
        ),
        item(
            icones::grafico(),
            "Criar enquete",
            Some(Msg::AlternarCriadorEnquete)
        ),
        item(icones::roda(), "Roleta", Some(Msg::AlternarRoletas)),
        item(icones::lapis(), "Quadro branco", Some(Msg::AlternarQuadro)),
    ]
    .spacing(2);
    if eh_grupo {
        itens = itens.push(item(
            icones::grade_3x3(),
            "Wordle",
            Some(Msg::Wordle(crate::ui::wordle::WordleMsg::Inicia)),
        ));
    }
    itens = itens.push(item(
        icones::fone(),
        "Sussurrar",
        Some(Msg::AlternaMenuSussurro),
    ));
    itens = itens.push(item(
        icones::smile(),
        "Reações na tela",
        Some(Msg::AlternaMenuReacoesFlutuantes),
    ));
    // Os sons só existem dentro de uma chamada.
    let itens = if em_chamada {
        itens.push(item(
            icones::musica(),
            "Sons",
            Some(Msg::AlternaPainelSoundboard),
        ))
    } else {
        itens
    };
    container(itens)
        .padding(6)
        .width(240)
        .style(tema::flutuante)
        .into()
}

/// The bar on top of a conversation and the search field on its right.
pub const ALTURA_DA_BARRA: f32 = 48.0;
pub fn largura_da_busca(estreita: bool) -> f32 {
    if estreita { 160.0 } else { 244.0 }
}

pub struct EstadoCabecalho<'a> {
    pub painel_aberto: bool,
    /// The panel does not fit beside the chat (see `painel::cabe`).
    pub estreita: bool,
    /// Texto do campo de busca do cabeçalho.
    pub busca: &'a str,
    pub fixadas_abertas: bool,
    pub na_chamada: bool,
}

pub fn cabecalho<'a>(
    titulo: &'a str,
    info: Option<&InfoConversa<'a>>,
    est: &EstadoCabecalho<'a>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let eh_grupo = info.is_some_and(|i| i.conversa.tipo == "grupo");
    let icone = icone_da_conversa(info, titulo, 24.0, c.fundo);
    let identidade = row![
        icone,
        crate::ui::uma_linha::uma_linha(titulo)
            .size(16)
            .font(tema::media())
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let esquerda: Element<'a, Msg> = if eh_grupo {
        // No grupo, nome e ícone abrem "Editar grupo".
        button(identidade)
            .padding([4, 6])
            .style(move |_, st| button::Style {
                background: matches!(st, button::Status::Hovered)
                    .then_some(Background::Color(c.elevado)),
                text_color: c.texto,
                border: Border {
                    radius: tema::RAIO.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Msg::AbreEditarGrupo(
                info.map(|i| i.conversa.id.clone()).unwrap_or_default(),
            ))
            .into()
    } else {
        let alvo = info
            .and_then(|i| {
                i.outros()
                    .first()
                    .map(|m| m.usuario.clone().unwrap_or_else(|| m.name.clone()))
            })
            .unwrap_or_else(|| titulo.to_string());
        button(identidade)
            .padding([4, 6])
            .style(move |_, st| button::Style {
                background: matches!(st, button::Status::Hovered)
                    .then_some(Background::Color(c.elevado)),
                text_color: c.texto,
                border: Border {
                    radius: tema::RAIO.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Msg::AbrePerfilUsuario(alvo))
            .into()
    };
    // O nome cede lugar aos botões quando a janela é estreita.
    let esquerda: Element<'a, Msg> = container(esquerda)
        .width(Length::Shrink)
        .max_width(10_000)
        .clip(true)
        .into();
    let tooltip_pessoas = if eh_grupo {
        Msg::AbreAdicionarPessoas(info.map(|i| i.conversa.id.clone()).unwrap_or_default())
    } else {
        // Da conversa direta, cria um grupo já com esta pessoa marcada.
        let uid = info.and_then(|i| i.outros().first().map(|m| m.uid.clone()));
        Msg::AbreCriarGrupo(uid)
    };
    row![
        container(esquerda).width(Length::Fill).clip(true),
        crate::ui::efeitos::com_dica(
            botao_icone(
                icones::chamada(),
                est.na_chamada,
                false,
                (!est.na_chamada).then_some(Msg::LigarConversa),
            ),
            if est.na_chamada {
                "Em chamada"
            } else {
                "Iniciar chamada de voz"
            },
            iced::widget::tooltip::Position::Bottom
        ),
        crate::ui::efeitos::com_dica(
            botao_icone(
                icones::pin(),
                est.fixadas_abertas,
                false,
                Some(Msg::AlternaPainel(PainelFlutuante::Fixadas)),
            ),
            "Mensagens fixadas",
            iced::widget::tooltip::Position::Bottom
        ),
        crate::ui::efeitos::com_dica(
            botao_icone(icones::usuario_mais(), false, false, Some(tooltip_pessoas)),
            "Adicionar pessoas ao grupo",
            iced::widget::tooltip::Position::Bottom
        ),
        crate::ui::efeitos::com_dica(
            botao_icone(
                icones::amigos(),
                est.painel_aberto,
                false,
                Some(Msg::AlternaPainelDireito(est.estreita)),
            ),
            "Mostrar lista de membros",
            iced::widget::tooltip::Position::Bottom
        ),
        // The field keeps the press for itself, not the release.
        iced::widget::mouse_area(
            container(ui::efeitos::busca_da_barra(
                ui::historico::ID_BUSCA,
                &format!("Buscar {titulo}"),
                est.busca,
                Msg::BuscaChatInput,
                Some(Msg::Historico(ui::historico::HistoricoMsg::Busca)),
            ))
            .width(largura_da_busca(est.estreita))
        )
        .on_release(Msg::Historico(ui::historico::HistoricoMsg::AbreBusca)),
    ]
    .spacing(4)
    .height(ALTURA_DA_BARRA)
    .align_y(Alignment::Center)
    .into()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn data_em_portugues() {
        let d = NaiveDate::from_ymd_opt(2026, 10, 13).unwrap();
        assert_eq!(data_por_extenso(d), "13 de outubro de 2026");
        let d = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        assert_eq!(data_por_extenso(d), "1 de março de 2026");
    }

    #[test]
    fn mesmo_dia_no_fuso_local() {
        let meio = Local
            .with_ymd_and_hms(2026, 10, 13, 12, 0, 0)
            .single()
            .unwrap()
            .timestamp_millis();
        assert!(mesmo_dia(meio, meio + 60_000));
        assert!(!mesmo_dia(meio, meio + 24 * 3600 * 1000));
    }

    #[test]
    fn quando_hoje_e_ontem() {
        let ts = |d: u32, h: u32, m: u32| {
            Local
                .with_ymd_and_hms(2026, 10, d, h, m, 0)
                .single()
                .unwrap()
                .timestamp_millis()
        };
        let hoje = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        assert_eq!(quando_em(ts(21, 22, 54), hoje), "22:54");
        assert_eq!(quando_em(ts(21, 0, 5), hoje), "00:05");
        assert_eq!(quando_em(ts(20, 22, 41), hoje), "Ontem às 22:41");
        assert_eq!(quando_em(ts(19, 22, 41), hoje), "19/10/2026, 22:41");
    }
}
