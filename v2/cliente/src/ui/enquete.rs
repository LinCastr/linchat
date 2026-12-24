use std::collections::HashMap;

use crate::sala::Enquete;
use crate::tema::media;
use crate::ui::efeitos::ico;
use crate::ui::fluido::{button, scrollable};
use crate::{Msg, fraco, icones, tema};
use iced::widget::{column, container, pick_list, row, space, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length};

pub const MAX_OPCOES_ENQUETE: usize = 6;
pub const MIN_OPCOES_ENQUETE: usize = 2;
/// How long a poll stays open when nobody says it.
pub const HORAS_PADRAO: u32 = 24;

/// How long the voting stays open, in hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Duracao(pub u32);

const DURACOES: [Duracao; 7] = [
    Duracao(1),
    Duracao(4),
    Duracao(8),
    Duracao(HORAS_PADRAO),
    Duracao(3 * 24),
    Duracao(7 * 24),
    Duracao(14 * 24),
];

impl std::fmt::Display for Duracao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (n, um, varios) = match self.0 {
            h if h >= 7 * 24 => (h / (7 * 24), "semana", "semanas"),
            h if h > 24 => (h / 24, "dia", "dias"),
            h => (h, "hora", "horas"),
        };
        write!(f, "{n} {}", if n == 1 { um } else { varios })
    }
}

/// What I am doing in one poll of the chat.
#[derive(Debug, Clone, Default)]
pub struct Votando {
    /// Marked, not sent yet.
    pub escolha: Option<usize>,
    /// Looking at the results without having voted.
    pub resultados: bool,
    /// Share of each answer before the last change, where the bars start from.
    pub antes: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct EstadoCriadorEnquete {
    pub aberto: bool,
    pub pergunta: String,
    pub opcoes: Vec<String>,
    pub duracao: Duracao,
    pub erro: Option<String>,
}

impl Default for EstadoCriadorEnquete {
    fn default() -> Self {
        Self {
            aberto: false,
            pergunta: String::new(),
            opcoes: vec![String::new(), String::new()],
            duracao: Duracao(HORAS_PADRAO),
            erro: None,
        }
    }
}

impl EstadoCriadorEnquete {
    pub fn abrir(&mut self) {
        self.aberto = true;
        self.pergunta.clear();
        self.opcoes = vec![String::new(), String::new()];
        self.duracao = Duracao(HORAS_PADRAO);
        self.erro = None;
    }

    pub fn fechar(&mut self) {
        self.aberto = false;
        self.erro = None;
    }

    pub fn adicionar_opcao(&mut self) {
        if self.opcoes.len() < MAX_OPCOES_ENQUETE {
            self.opcoes.push(String::new());
        }
    }

    pub fn remover_opcao(&mut self, indice: usize) {
        if self.opcoes.len() > MIN_OPCOES_ENQUETE && indice < self.opcoes.len() {
            self.opcoes.remove(indice);
        }
    }

    pub fn validar(&self) -> Result<(String, Vec<String>), String> {
        let p = self.pergunta.trim().to_string();
        if p.is_empty() {
            return Err("Digite a pergunta da enquete.".to_string());
        }
        let ops: Vec<String> = self
            .opcoes
            .iter()
            .map(|o| o.trim().to_string())
            .filter(|o| !o.is_empty())
            .collect();

        if ops.len() < MIN_OPCOES_ENQUETE {
            return Err("A enquete precisa de pelo menos duas opções preenchidas.".to_string());
        }

        Ok((p, ops))
    }
}

#[derive(Debug, Clone)]
pub enum EnqueteMsg {
    Pergunta(String),
    Opcao(usize, String),
    AdicionarOpcao,
    RemoverOpcao(usize),
    Duracao(Duracao),
    Criar,
    Fechar,
    /// Marks an answer of the poll in this message.
    Escolhe(String, usize),
    /// Shows or hides the results before voting.
    Resultados(String),
}

fn chave(id: &str) -> String {
    format!("enquete:{id}")
}

pub fn anima(id: &str) {
    crate::anim::dispara(&chave(id), std::time::Duration::from_millis(320));
}

/// Share of the votes each answer has, from 0 to 1.
pub fn fracoes(e: &Enquete, votos: &HashMap<String, usize>) -> Vec<f32> {
    let total = votos.len().max(1) as f32;
    (0..e.opcoes.len())
        .map(|i| votos.values().filter(|&&v| v == i).count() as f32 / total)
        .collect()
}

/// "23h restantes", rounded down like a clock; `None` when it never closes.
fn restante(ate: Option<i64>, agora: i64) -> Option<String> {
    let min = (ate? - agora) / 60_000;
    Some(match min {
        i64::MIN..0 => "Encerrada".into(),
        0 => "menos de 1min".into(),
        1..60 => format!("{min}min restantes"),
        60..2880 => format!("{}h restantes", min / 60),
        _ => format!("{}d restantes", min / 1440),
    })
}

fn quantos(n: usize) -> String {
    format!("{n} {}", if n > 1 { "votos" } else { "voto" })
}

/// The round mark at the right of an answer.
fn bolinha<'a>(marcada: bool) -> Element<'a, Msg> {
    let cor = if marcada {
        tema::borda_escolhida()
    } else {
        tema::cores().texto
    };
    let miolo = container(space())
        .width(10)
        .height(10)
        .style(move |_| container::Style {
            background: marcada.then_some(cor.into()),
            border: Border {
                radius: 5.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
    container(miolo)
        .center(20)
        .style(move |_| container::Style {
            border: Border {
                color: cor,
                width: 2.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
}

/// One answer with its votes; the background fills up to its share.
fn resultado<'a>(
    opcao: &'a str,
    n: usize,
    fracao: f32,
    barra: f32,
    minha: bool,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let base = tema::resposta();
    let mut linha = row![
        text(opcao).size(14).font(media()).width(Length::Fill),
        text(quantos(n)).size(12).font(media()),
        text(format!("{:.0}%", fracao * 100.0))
            .size(15)
            .font(media()),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if minha {
        linha = linha.push(
            container(ico(icones::check(), 13.0, c.sobre_destaque))
                .center(22)
                .style(move |_| container::Style {
                    background: Some(c.destaque.into()),
                    border: Border {
                        radius: 11.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }
    let cheio = if minha {
        tema::mistura(base, c.destaque, 0.22)
    } else {
        tema::realca(base, 0.06)
    };
    let parte = (barra.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let mut fundo = row![].height(Length::Fill);
    if parte > 0 {
        fundo = fundo.push(
            container(space())
                .width(Length::FillPortion(parte))
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(cheio.into()),
                    border: Border {
                        radius: (tema::RAIO - 1.0).into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }
    if parte < 1000 {
        fundo = fundo.push(space().width(Length::FillPortion(1000 - parte)));
    }
    let contorno = if minha {
        tema::borda_escolhida()
    } else {
        Color::TRANSPARENT
    };
    container(
        stack![
            container(linha)
                .padding([0, 16])
                .width(Length::Fill)
                .center_y(48)
        ]
        .push_under(fundo),
    )
    // Room for the border, which the bar would cover.
    .padding(1)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(base.into()),
        border: Border {
            color: contorno,
            width: 1.0,
            radius: tema::RAIO.into(),
        },
        ..Default::default()
    })
    .into()
}

/// The poll of a message: choose and vote, or the results.
pub fn cartao<'a>(
    id: &str,
    e: &'a Enquete,
    votos: &HashMap<String, usize>,
    minha_chave: &str,
    votando: Option<&Votando>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let agora = crate::sala::agora_ms();
    let aberta = e.ate.is_none_or(|a| a > agora);
    let meu = votos.get(minha_chave).copied();
    let resultados = !aberta || meu.is_some() || votando.is_some_and(|v| v.resultados);
    let escolha = votando.and_then(|v| v.escolha);

    let mut opcoes = column![].spacing(8);
    let partes = fracoes(e, votos);
    // Ease-out from the previous shares.
    let p = crate::anim::progresso(&chave(id)).map_or(1.0, |p| 1.0 - (1.0 - p).powi(3));
    for (i, opcao) in e.opcoes.iter().enumerate() {
        opcoes = opcoes.push(if resultados {
            let de = votando.and_then(|v| v.antes.get(i)).copied().unwrap_or(0.0);
            let n = votos.values().filter(|&&v| v == i).count();
            let barra = de + (partes[i] - de) * p;
            resultado(opcao, n, partes[i], barra, meu == Some(i))
        } else {
            let marcada = escolha == Some(i);
            button(
                row![
                    text(opcao).size(14).font(media()).width(Length::Fill),
                    bolinha(marcada),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([16, 17])
            .width(Length::Fill)
            .style(tema::opcao_enquete(marcada))
            .on_press(Msg::Enquete(EnqueteMsg::Escolhe(id.to_string(), i)))
            .into()
        });
    }

    let mut estado = row![text(quantos(votos.len())).size(14)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(r) = restante(e.ate, agora) {
        estado = estado
            .push(text("•").size(12).style(fraco))
            .push(text(r).size(14).style(fraco));
    }
    // The buttons keep their size; in a narrow card the state takes two lines.
    let mut rodape = row![container(estado.wrap()).width(Length::Fill)]
        .spacing(8)
        .align_y(Alignment::Center);
    let rotulo = |t: &'static str| text(t).size(14).font(media());
    let alterna = Msg::Enquete(EnqueteMsg::Resultados(id.to_string()));
    let vota = |opcao| Msg::VotaEnquete {
        id: id.to_string(),
        opcao,
    };
    rodape = match (aberta, meu) {
        (false, _) => rodape,
        // The same answer again takes the vote back.
        (true, Some(i)) => rodape.push(
            button(rotulo("Remover voto"))
                .padding([7, 12])
                .style(tema::botao_secundario)
                .on_press(vota(i)),
        ),
        (true, None) if resultados => rodape.push(
            button(rotulo("Voltar para os votos"))
                .padding([7, 12])
                .style(tema::botao_secundario)
                .on_press(alterna),
        ),
        (true, None) => rodape
            .push(
                button(rotulo("Exibir os resultados"))
                    .padding([7, 8])
                    .style(|t, s| button::Style {
                        text_color: tema::cores().texto,
                        ..tema::botao_icone(false, false)(t, s)
                    })
                    .on_press(alterna),
            )
            .push(
                button(rotulo("Votar"))
                    .padding([7, 13])
                    .style(tema::botao_primario)
                    .on_press_maybe(escolha.map(vota)),
            ),
    };

    container(
        column![
            text(&e.pergunta).size(16).font(media()),
            text(if aberta {
                "Selecionar uma resposta"
            } else {
                "Votação encerrada"
            })
            .size(14)
            .style(fraco),
            container(opcoes).padding(iced::Padding::ZERO.top(4).bottom(12)),
            rodape.height(32),
        ]
        .spacing(4),
    )
    .padding(16)
    .width(Length::Fill)
    .max_width(472)
    .style(move |_| container::Style {
        background: Some(c.elevado.into()),
        border: Border {
            color: tema::mistura(c.elevado, c.texto, 0.07),
            width: 1.0,
            radius: tema::RAIO.into(),
        },
        ..Default::default()
    })
    .into()
}

/// Renderiza o modal de criação de enquetes
pub fn modal_criador_enquete<'a>(estado: &'a EstadoCriadorEnquete) -> Element<'a, EnqueteMsg> {
    let topo = crate::ui::efeitos::cabeca_de_janela("Nova enquete", EnqueteMsg::Fechar);

    let campo_pergunta = text_input("Qual é a pergunta da enquete?", &estado.pergunta)
        .on_input(EnqueteMsg::Pergunta)
        .padding([10, 12])
        .size(15)
        .style(tema::campo);

    let mut lista_opcoes = column![].spacing(8);
    for (i, op) in estado.opcoes.iter().enumerate() {
        let placeholder = format!("Opção {}", i + 1);
        let campo_op = text_input(&placeholder, op)
            .on_input(move |val| EnqueteMsg::Opcao(i, val))
            .padding([9, 12])
            .size(14)
            .style(tema::campo);

        let mut linha_op = row![campo_op].spacing(8).align_y(iced::Alignment::Center);

        if estado.opcoes.len() > MIN_OPCOES_ENQUETE {
            let btn_del = button(crate::ui::efeitos::ico(
                crate::icones::fechar(),
                12.0,
                tema::cores().texto_medio,
            ))
            .padding([6, 10])
            .style(tema::botao_icone(false, false))
            .on_press(EnqueteMsg::RemoverOpcao(i));
            linha_op = linha_op.push(btn_del);
        }

        lista_opcoes = lista_opcoes.push(linha_op);
    }

    let mut acoes = row![].spacing(10).align_y(iced::Alignment::Center);

    if estado.opcoes.len() < MAX_OPCOES_ENQUETE {
        let btn_add = button(text("Adicionar opção").size(14))
            .padding([8, 12])
            .style(tema::botao_secundario)
            .on_press(EnqueteMsg::AdicionarOpcao);
        acoes = acoes.push(btn_add);
    }

    acoes = acoes.push(space().width(Length::Fill));

    let btn_criar = button(text("Criar enquete").size(14))
        .padding([10, 20])
        .style(tema::botao_primario)
        .on_press(EnqueteMsg::Criar);

    acoes = acoes.push(btn_criar);

    let mut conteudo = column![
        topo,
        text("Pergunta").size(14).font(crate::negrito()),
        campo_pergunta,
        text("Opções").size(14).font(crate::negrito()),
        scrollable(lista_opcoes).style(tema::rolagem),
        text("Duração").size(14).font(crate::negrito()),
        pick_list(DURACOES, Some(estado.duracao), EnqueteMsg::Duracao)
            .width(Length::Fill)
            .padding([9, 12])
            .text_size(14)
            .style(tema::lista_suspensa)
            .menu_style(tema::menu_suspenso),
        acoes,
    ]
    .spacing(12)
    .padding(20)
    .width(Length::Fixed(460.0));

    if let Some(err) = &estado.erro {
        conteudo = conteudo.push(text(err).size(12).color(tema::cores().perigo_texto()));
    }

    container(conteudo).style(tema::flutuante).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testa_validacao_criador_enquete() {
        let mut estado = EstadoCriadorEnquete::default();
        assert!(estado.validar().is_err());

        estado.pergunta = "Qual seu editor favorito?".to_string();
        assert!(estado.validar().is_err());

        estado.opcoes[0] = "Neovim".to_string();
        assert!(estado.validar().is_err());

        estado.opcoes[1] = "VS Code".to_string();
        let ok = estado.validar().expect("validacao");
        assert_eq!(ok.0, "Qual seu editor favorito?");
        assert_eq!(ok.1, vec!["Neovim", "VS Code"]);
    }

    #[test]
    fn time_left_and_shares() {
        let h = 3_600_000;
        assert_eq!(restante(None, 0), None);
        assert_eq!(restante(Some(24 * h - 1), 0).unwrap(), "23h restantes");
        assert_eq!(restante(Some(72 * h), 0).unwrap(), "3d restantes");
        assert_eq!(restante(Some(5 * 60_000), 0).unwrap(), "5min restantes");
        assert_eq!(restante(Some(0), 2 * 60_000).unwrap(), "Encerrada");
        let nomes: Vec<String> = DURACOES.iter().map(ToString::to_string).collect();
        assert_eq!(
            nomes,
            [
                "1 hora",
                "4 horas",
                "8 horas",
                "24 horas",
                "3 dias",
                "1 semana",
                "2 semanas"
            ]
        );

        let e = Enquete::nova("?".into(), vec!["a".into(), "b".into()], 1);
        let votos = HashMap::from([("x".to_string(), 1)]);
        assert_eq!(fracoes(&e, &votos), [0.0, 1.0]);
        assert_eq!(fracoes(&e, &HashMap::new()), [0.0, 0.0]);
    }

    #[test]
    fn testa_limites_de_opcoes() {
        let mut estado = EstadoCriadorEnquete::default();
        assert_eq!(estado.opcoes.len(), 2);
        estado.remover_opcao(0);
        assert_eq!(estado.opcoes.len(), 2); // Não remove abaixo de 2

        for _ in 0..10 {
            estado.adicionar_opcao();
        }
        assert_eq!(estado.opcoes.len(), MAX_OPCOES_ENQUETE); // Teto de 6

        estado.remover_opcao(1);
        assert_eq!(estado.opcoes.len(), 5);
    }
}
