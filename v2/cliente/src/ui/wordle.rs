//! Wordle (em inglês, como o do Discord): a palavra do dia é do servidor, que
//! valida cada tentativa e devolve só as cores. Aqui ficam o jogo, a barra de
//! controles, a mensagem de "app" no chat e o estado do que está na tela.

use crate::ui::fluido::button;
use iced::widget::{Column, column, container, row, space, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Task};

use crate::api::{EstadoWordle, GrupoWordle, JogadorWordle};
use crate::sala::Mensagem;
use crate::tarefas::em_segundo_plano;
use crate::ui::efeitos::ico;
use crate::ui::texto_sel::texto_sel;
use crate::ui::wordle_opcoes;
use crate::{Msg, SalaAberta, anim, api, fraco, icones, negrito, tema};

const CINZA: Color = tema::rgb(0x3a3a3c);
const VAZIO: Color = tema::rgb(0x565758);

/// Letter in the right place.
fn verde() -> Color {
    tema::rgb(if wordle_opcoes::atuais().contraste {
        0xf5793a
    } else {
        0x538d4e
    })
}

/// Letter that exists somewhere else.
fn amarelo() -> Color {
    tema::rgb(if wordle_opcoes::atuais().contraste {
        0x85c0f9
    } else {
        0xb59f3b
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoWordle {
    /// Ocupa o lugar do palco, com o chat embaixo.
    Normal,
    /// Só o cartão na coluna da esquerda; o jogo continua guardado.
    Minimizado,
    /// Ocupa a área toda (sem chat).
    Expandido,
}

#[derive(Debug, Clone)]
pub struct EstadoUiWordle {
    pub estado: Option<EstadoWordle>,
    pub atual: String,
    pub erro: Option<String>,
    pub modo: ModoWordle,
    pub enviando: bool,
    pub rodada_dia: Option<String>,
    /// The end screen (card and group statistics) is over the board.
    pub resultado: bool,
    /// The praise note goes away once the result screen was seen.
    pub viu_resultado: bool,
    /// Help, statistics or options over the board.
    pub folha: Option<Folha>,
    /// The result already went to the chat.
    pub compartilhado: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folha {
    Ajuda,
    Estatisticas,
    Opcoes,
}

impl EstadoUiWordle {
    pub fn novo() -> Self {
        Self {
            estado: None,
            atual: String::new(),
            erro: None,
            modo: ModoWordle::Normal,
            enviando: false,
            rodada_dia: None,
            resultado: false,
            viu_resultado: false,
            folha: None,
            compartilhado: false,
        }
    }
}

impl EstadoUiWordle {
    fn ganhou(&self) -> bool {
        (self.estado.as_ref()).is_some_and(|e| e.fim.as_deref() == Some("ganhou"))
    }
}

/// Winning: the row jumps and the confetti falls.
const FESTA: &str = "wordle-festa";

#[derive(Debug, Clone)]
pub enum WordleMsg {
    /// "Play now!" na mensagem: abre o jogo de hoje ou da rodada específica.
    Abre(Option<String>),
    /// /wordle ou botão em Atividades: garante a mensagem do dia e abre o jogo.
    Inicia,
    Iniciado(Result<(), String>),
    Carregado(Result<EstadoWordle, String>),
    Tecla(char),
    Apaga,
    Envia,
    Resposta(Result<EstadoWordle, (String, String)>),
    Modo(ModoWordle),
    Fecha,
    /// From the tile in the call: back to my game, or starts one.
    Entra,
    MostraResultado(bool),
    Folha(Option<Folha>),
    Opcoes(wordle_opcoes::Opcoes),
    /// Sends the colored squares (no letters) to the conversation.
    Compartilha,
    Festeja,
    CarregaGrupo(Option<String>),
    Grupo(Result<GrupoWordle, String>),
}

/// Só letras a–z, em minúsculas, no máximo cinco.
#[allow(dead_code)]
pub fn filtra_entrada(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .take(5)
        .collect()
}

/// Hard mode: what `palavra` leaves out of what was already revealed.
fn falta_no_dificil(tentativas: &[crate::api::TentativaWordle], palavra: &str) -> Option<String> {
    let nova: Vec<char> = palavra.chars().collect();
    let pares = || {
        tentativas
            .iter()
            .flat_map(|t| t.palavra.chars().zip(t.cores.chars()).enumerate())
    };
    if let Some((i, (l, _))) =
        pares().find(|(i, (l, c))| *c == 'g' && nova.get(*i).is_none_or(|n| n != l))
    {
        return Some(format!(
            "A {}ª letra precisa ser {}",
            i + 1,
            l.to_ascii_uppercase()
        ));
    }
    pares()
        .find(|(_, (l, c))| *c == 'y' && !nova.contains(l))
        .map(|(_, (l, _))| format!("A palavra precisa ter {}", l.to_ascii_uppercase()))
}

/// "Wordle 357 4/6" and the colored squares, never the letters.
fn texto_do_resultado(e: &EstadoWordle) -> Option<String> {
    let n = match e.fim.as_deref()? {
        "ganhou" => e.tentativas.len().to_string(),
        _ => "X".into(),
    };
    let o = wordle_opcoes::atuais();
    let (g, y) = if o.contraste {
        ("🟧", "🟦")
    } else {
        ("🟩", "🟨")
    };
    let linhas: Vec<String> = e
        .tentativas
        .iter()
        .map(|t| {
            t.cores
                .chars()
                .map(|c| match c {
                    'g' => g,
                    'y' => y,
                    _ => "⬛",
                })
                .collect()
        })
        .collect();
    Some(format!(
        "Wordle {} {n}/{}{}\n{}",
        e.numero,
        e.max,
        if o.dificil { "*" } else { "" },
        linhas.join("\n")
    ))
}

/// Melhor cor já vista de cada letra (verde > amarelo > cinza).
pub fn cores_do_teclado(est: &EstadoWordle) -> std::collections::HashMap<char, char> {
    let valor = |c: char| match c {
        'g' => 3,
        'y' => 2,
        _ => 1,
    };
    let mut m: std::collections::HashMap<char, char> = std::collections::HashMap::new();
    for t in &est.tentativas {
        for (l, c) in t.palavra.chars().zip(t.cores.chars()) {
            let e = m.entry(l).or_insert(c);
            if valor(c) > valor(*e) {
                *e = c;
            }
        }
    }
    m
}

/// Dia do Wordle no servidor: dias desde 1970 no horário de Brasília
/// (`server.js::wordleDia`).
fn dia_hoje() -> i64 {
    (chrono::Utc::now().timestamp_millis() - 3 * 3600 * 1000).div_euclid(86_400_000)
}

/// A rodada `dia` ("20743" ou "20743_r2") é de um dia anterior a `hoje`?
fn de_dia_anterior(dia: &str, hoje: i64) -> bool {
    dia.split('_')
        .next()
        .and_then(|b| b.parse::<i64>().ok())
        .is_some_and(|b| b < hoje)
}

fn mensagem_do_codigo(codigo: &str, texto: &str) -> String {
    match codigo {
        "curta" => "Faltam letras".into(),
        "invalida" => "Essa palavra não está na lista".into(),
        "fim" => "Você já terminou a palavra de hoje".into(),
        _ => texto.to_string(),
    }
}

impl SalaAberta {
    pub(crate) fn wordle_update(&mut self, m: WordleMsg) -> Task<Msg> {
        let antes = self.wordle.is_some();
        let t = self.aplica_wordle(m);
        let agora = self.wordle.is_some();
        if antes != agora {
            self.manda(crate::sala::Comando::NoWordle(agora));
        }
        t
    }

    fn aplica_wordle(&mut self, m: WordleMsg) -> Task<Msg> {
        let (srv, token) = (self.entrada.servidor.clone(), self.entrada.token.clone());
        match m {
            WordleMsg::Inicia => {
                let conversa = self.entrada.sala.clone();
                if !conversa.starts_with("grp_") {
                    self.aviso = Some("O Wordle só está disponível em grupos.".to_string());
                    return Task::none();
                }
                self.wordle = Some(EstadoUiWordle::novo());
                return em_segundo_plano(
                    move || {
                        api::wordle_inicia(&srv, &token, &conversa).map_err(|e| format!("{e:#}"))
                    },
                    |r| Msg::Wordle(WordleMsg::Iniciado(r)),
                );
            }
            WordleMsg::Iniciado(r) => {
                if let Err(e) = r
                    && let Some(w) = &mut self.wordle
                {
                    w.erro = Some(e);
                }
                return Task::batch([
                    Task::done(Msg::Wordle(WordleMsg::Abre(None))),
                    Task::done(Msg::Wordle(WordleMsg::CarregaGrupo(None))),
                ]);
            }
            WordleMsg::Abre(Some(d)) if de_dia_anterior(&d, dia_hoje()) => {
                // Mensagem de outro dia: como no Discord, joga-se a palavra de
                // hoje, e a partida ganha a mensagem do dia no grupo.
                return self.wordle_update(WordleMsg::Inicia);
            }
            WordleMsg::Abre(dia_opt) => {
                if self.wordle.is_none() {
                    self.wordle = Some(EstadoUiWordle::novo());
                }
                if let Some(w) = &mut self.wordle {
                    w.modo = ModoWordle::Normal;
                    if dia_opt.is_some() {
                        w.rodada_dia = dia_opt.clone();
                    }
                }
                let dia_para_busca =
                    dia_opt.or_else(|| self.wordle.as_ref().and_then(|w| w.rodada_dia.clone()));
                anim::dispara("wordle-abre", std::time::Duration::from_millis(240));
                return em_segundo_plano(
                    move || {
                        api::wordle_estado(&srv, &token, dia_para_busca.as_deref())
                            .map_err(|e| format!("{e:#}"))
                    },
                    |r| Msg::Wordle(WordleMsg::Carregado(r)),
                );
            }
            WordleMsg::Carregado(r) => {
                if let Some(w) = &mut self.wordle {
                    match r {
                        Ok(e) => {
                            w.resultado = e.fim.is_some();
                            w.viu_resultado = w.resultado;
                            w.estado = Some(e);
                        }
                        Err(e) => w.erro = Some(e),
                    }
                }
            }
            WordleMsg::Tecla(c) => {
                if let Some(w) = &mut self.wordle
                    && w.atual.len() < 5
                {
                    w.atual.push(c.to_ascii_lowercase());
                    w.erro = None;
                    anim::dispara(
                        &format!("wordle-pula-{}", w.atual.len() - 1),
                        std::time::Duration::from_millis(130),
                    );
                }
            }
            WordleMsg::Apaga => {
                if let Some(w) = &mut self.wordle {
                    w.atual.pop();
                    w.erro = None;
                }
            }
            WordleMsg::Envia => {
                let Some(w) = &mut self.wordle else {
                    return Task::none();
                };
                if w.enviando || w.estado.as_ref().is_some_and(|e| e.fim.is_some()) {
                    return Task::none();
                }
                if w.atual.len() < 5 {
                    w.erro = Some("Faltam letras".into());
                    anim::dispara("wordle-treme", std::time::Duration::from_millis(450));
                    return Task::none();
                }
                if wordle_opcoes::atuais().dificil
                    && let Some(falta) = w
                        .estado
                        .as_ref()
                        .and_then(|e| falta_no_dificil(&e.tentativas, &w.atual))
                {
                    w.erro = Some(falta);
                    anim::dispara("wordle-treme", std::time::Duration::from_millis(450));
                    return Task::none();
                }
                w.enviando = true;
                let palavra = w.atual.clone();
                let dia_envio = w.rodada_dia.clone();
                return em_segundo_plano(
                    move || api::wordle_tenta(&srv, &token, &palavra, dia_envio.as_deref()),
                    |r| Msg::Wordle(WordleMsg::Resposta(r)),
                );
            }
            WordleMsg::Resposta(r) => {
                let mut acabou = false;
                let dia_opt = self.wordle.as_ref().and_then(|w| w.rodada_dia.clone());
                if let Some(w) = &mut self.wordle {
                    w.enviando = false;
                    match r {
                        Ok(e) => {
                            acabou = e.fim.is_some();
                            if let Some(i) = e.tentativas.len().checked_sub(1) {
                                anim::dispara(&format!("wordle-revela-{i}"), REVELA);
                            }
                            w.estado = Some(e);
                            w.atual.clear();
                            w.erro = None;
                        }
                        Err((codigo, texto)) => {
                            anim::dispara("wordle-treme", std::time::Duration::from_millis(450));
                            w.erro = Some(mensagem_do_codigo(&codigo, &texto));
                        }
                    }
                }
                // O resumo do grupo (cores de quem jogou) muda a cada tentativa.
                let grupo = Task::done(Msg::Wordle(WordleMsg::CarregaGrupo(dia_opt)));
                if !acabou {
                    return grupo;
                }
                // Lets the row finish turning and the party play before the
                // end screen comes over the board.
                return Task::batch([
                    grupo,
                    Task::perform(tokio::time::sleep(REVELA), |()| {
                        Msg::Wordle(WordleMsg::Festeja)
                    }),
                    Task::perform(tokio::time::sleep(REVELA * 2), |()| {
                        Msg::Wordle(WordleMsg::MostraResultado(true))
                    }),
                ]);
            }
            WordleMsg::Modo(modo) => {
                if let Some(w) = &mut self.wordle {
                    w.modo = modo;
                }
            }
            WordleMsg::Fecha => self.wordle = None,
            WordleMsg::Entra => match &mut self.wordle {
                Some(w) => w.modo = ModoWordle::Normal,
                None => return self.aplica_wordle(WordleMsg::Inicia),
            },
            WordleMsg::Festeja => {
                if self.wordle.as_ref().is_some_and(EstadoUiWordle::ganhou) {
                    anim::dispara(FESTA, std::time::Duration::from_millis(2600));
                }
            }
            WordleMsg::MostraResultado(sim) => {
                if let Some(w) = &mut self.wordle
                    && w.estado.as_ref().is_some_and(|e| e.fim.is_some())
                {
                    w.resultado = sim;
                    w.viu_resultado |= sim;
                    anim::dispara("wordle-resultado", std::time::Duration::from_millis(260));
                }
            }
            WordleMsg::Folha(f) => {
                if let Some(w) = &mut self.wordle {
                    w.folha = f;
                    anim::dispara("wordle-folha", std::time::Duration::from_millis(180));
                }
            }
            WordleMsg::Opcoes(o) => wordle_opcoes::muda(o),
            WordleMsg::Compartilha => {
                if let Some(w) = &mut self.wordle
                    && !w.compartilhado
                    && let Some(texto) = w.estado.as_ref().and_then(texto_do_resultado)
                {
                    w.compartilhado = true;
                    self.manda_texto(texto);
                }
            }
            WordleMsg::CarregaGrupo(dia_opt) => {
                let conversa = self.entrada.sala.clone();
                let dia_busca =
                    dia_opt.or_else(|| self.wordle.as_ref().and_then(|w| w.rodada_dia.clone()));
                return em_segundo_plano(
                    move || {
                        api::wordle_grupo(&srv, &token, &conversa, dia_busca.as_deref())
                            .map_err(|e| format!("{e:#}"))
                    },
                    |r| Msg::Wordle(WordleMsg::Grupo(r)),
                );
            }
            WordleMsg::Grupo(r) => match r {
                Ok(g) => {
                    self.wordle_grupo.insert(g.dia.clone(), g);
                }
                Err(e) => log::warn!("[wordle] resumo do grupo: {e}"),
            },
        }
        Task::none()
    }
}

fn cor_da_letra(c: char) -> Color {
    match c {
        'g' => verde(),
        'y' => amarelo(),
        // No tema claro o cinza do Wordle é mais leve (#787c7e), como no original.
        _ if tema::luminancia(tema::cores().fundo) > 0.5 => tema::rgb(0x787c7e),
        _ => CINZA,
    }
}

/// Duração do giro de uma linha revelada (5 peças, uma depois da outra).
const REVELA: std::time::Duration = std::time::Duration::from_millis(1500);

/// Quanto a peça `k` já girou (0 … 1) com a linha em `p` da animação.
fn virada(p: f32, k: usize) -> f32 {
    ((p * 1500.0 - k as f32 * 250.0) / 350.0).clamp(0.0, 1.0)
}

/// Espaço fixo da peça, para a animação não mexer no resto do tabuleiro.
fn celula<'a>(peca: Element<'a, Msg>, lado: f32) -> Element<'a, Msg> {
    container(peca)
        .width(lado)
        .height(lado)
        .center_x(lado)
        .center_y(lado)
        .into()
}

/// Peça achatada na vertical (`altura` 0 … 1, o giro) e aumentada (`escala`,
/// o pulo ao digitar).
fn tile_escalado<'a>(
    letra: Option<char>,
    cor: Option<char>,
    lado: f32,
    altura: f32,
    escala: f32,
) -> Element<'a, Msg> {
    tile_com(letra, cor, lado * escala, (lado * escala * altura).max(1.0))
}

fn tile<'a>(letra: Option<char>, cor: Option<char>, lado: f32) -> Element<'a, Msg> {
    tile_com(letra, cor, lado, lado)
}

fn tile_com<'a>(letra: Option<char>, cor: Option<char>, lado: f32, alto: f32) -> Element<'a, Msg> {
    let fundo = cor.map(cor_da_letra);
    container(
        text(
            letra
                .map(|l| l.to_ascii_uppercase().to_string())
                .unwrap_or_default(),
        )
        .size(alto.min(lado) * 0.5)
        .font(negrito())
        .color(Color::WHITE),
    )
    .width(lado)
    .height(alto)
    .center_x(lado)
    .center_y(alto)
    .style(move |_| container::Style {
        background: fundo.map(Background::Color),
        border: Border {
            color: if fundo.is_some() {
                Color::TRANSPARENT
            } else if letra.is_some() {
                VAZIO
            } else {
                CINZA
            },
            width: 2.0,
            ..Default::default()
        },
        ..Default::default()
    })
    .into()
}

fn tecla<'a>(
    rotulo: impl Into<Element<'a, Msg>>,
    msg: Msg,
    cor: Option<char>,
    largura: f32,
    altura: f32,
) -> Element<'a, Msg> {
    let fundo = cor.map(cor_da_letra).unwrap_or(tema::rgb(0x818384));
    button(container(rotulo).center(Length::Fill))
        .width(largura)
        .height(altura)
        .padding(0)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(match st {
                button::Status::Active => fundo,
                button::Status::Pressed => tema::mistura(fundo, Color::BLACK, 0.2),
                _ => tema::mistura(fundo, Color::WHITE, 0.14),
            })),
            text_color: Color::WHITE,
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(msg)
        .into()
}

/// Icon in the bar over the board: grey, white with the mouse.
fn botao_da_barra<'a>(
    icone: iced::widget::svg::Handle,
    dica: &'static str,
    ativo: bool,
    msg: WordleMsg,
) -> Element<'a, Msg> {
    let b = button(ico(icone, 22.0, Color::WHITE))
        .padding(7)
        .style(move |_, st| button::Style {
            background: match st {
                _ if ativo => Some(tema::rgb(0x3d3f44).into()),
                button::Status::Active => None,
                _ => Some(tema::rgb(0x2a2b2e).into()),
            },
            border: iced::border::rounded(tema::RAIO),
            ..Default::default()
        })
        .on_press(Msg::Wordle(msg));
    crate::ui::efeitos::com_dica(b, dica, iced::widget::tooltip::Position::Bottom)
}

/// The game over the stage: bar on top, board and keyboard in the middle.
pub fn tela_jogo<'a>(
    w: &'a EstadoUiWordle,
    grupo: Option<&'a GrupoWordle>,
    meu_uid: Option<&'a str>,
) -> Element<'a, Msg> {
    let numero = w.estado.as_ref().map(|e| format!("Nº {}", e.numero));
    let acabou = w.estado.as_ref().is_some_and(|e| e.fim.is_some());
    let folha = |f: Folha| WordleMsg::Folha((w.folha != Some(f)).then_some(f));
    let mut topo = row![
        text("Wordle").size(24).font(negrito()).color(Color::WHITE),
        text(numero.unwrap_or_default()).size(14).color(APAGADO),
        space().width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if acabou {
        topo = topo.push(
            button(
                text(if w.resultado {
                    "Voltar ao tabuleiro"
                } else {
                    "Ver resultado"
                })
                .size(14),
            )
            .padding([6, 12])
            .style(|_, st| button::Style {
                background: None,
                text_color: match st {
                    button::Status::Active => Color::WHITE,
                    _ => APAGADO,
                },
                ..Default::default()
            })
            .on_press(Msg::Wordle(WordleMsg::MostraResultado(!w.resultado))),
        );
    }
    let expandido = w.modo == ModoWordle::Expandido;
    let topo = topo
        .push(
            row![
                botao_da_barra(
                    icones::grafico(),
                    "Estatísticas",
                    w.folha == Some(Folha::Estatisticas),
                    folha(Folha::Estatisticas)
                ),
                botao_da_barra(
                    icones::ajuda(),
                    "Como jogar",
                    w.folha == Some(Folha::Ajuda),
                    folha(Folha::Ajuda)
                ),
                botao_da_barra(
                    icones::configuracoes(),
                    "Opções",
                    w.folha == Some(Folha::Opcoes),
                    folha(Folha::Opcoes)
                ),
            ]
            .spacing(6),
        )
        .push(
            container(space().width(1).height(24)).style(|_| container::Style {
                background: Some(CINZA.into()),
                ..Default::default()
            }),
        )
        .push(
            row![
                botao_da_barra(
                    icones::seta_baixo(),
                    "Minimizar",
                    false,
                    WordleMsg::Modo(ModoWordle::Minimizado)
                ),
                botao_da_barra(
                    if expandido {
                        icones::minimizar()
                    } else {
                        icones::maximizar()
                    },
                    if expandido {
                        "Mostrar o chat"
                    } else {
                        "Ocupar a tela"
                    },
                    false,
                    WordleMsg::Modo(if expandido {
                        ModoWordle::Normal
                    } else {
                        ModoWordle::Expandido
                    })
                ),
                botao_da_barra(icones::sair(), "Sair do jogo", false, WordleMsg::Fecha),
            ]
            .spacing(6),
        );
    let topo = container(topo).center_y(52).padding([0, 16]);
    let risco = container(space().width(Length::Fill).height(1)).style(|_| container::Style {
        background: Some(CINZA.into()),
        ..Default::default()
    });
    let miolo = iced::widget::responsive(move |tam| {
        let cena = if w.resultado {
            resultado(w, grupo, meu_uid, tam)
        } else {
            jogo_no_tamanho(w, tam)
        };
        // Same shape with and without confetti, so the tree does not change.
        let confete = confete(anim::progresso(FESTA));
        let folha: Element<'_, Msg> = match w.folha {
            Some(f) => folha_por_cima(f, w),
            None => space().into(),
        };
        iced::widget::stack![cena, confete, folha].into()
    })
    .width(Length::Fill)
    .height(Length::Fill);
    let p = anim::progresso("wordle-abre").unwrap_or(1.0);
    let escala = 0.94 + 0.06 * (1.0 - (1.0 - p).powi(3));
    container(column![
        topo,
        risco,
        crate::ui::fluido::cresce(miolo, escala, (0.5, 0.5))
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .clip(true)
    .style(|_| container::Style {
        background: Some(Background::Color(FUNDO)),
        ..Default::default()
    })
    .into()
}

fn numero<'a>(valor: String, nome: &'static str) -> Element<'a, Msg> {
    column![
        text(valor).size(30).font(negrito()).color(Color::WHITE),
        text(nome).size(13).color(APAGADO),
    ]
    .align_x(Alignment::Center)
    .into()
}

/// Help, statistics or options: a card over the dimmed board.
fn folha_por_cima<'a>(f: Folha, w: &'a EstadoUiWordle) -> Element<'a, Msg> {
    let (titulo, corpo) = match f {
        Folha::Ajuda => ("Como jogar", ajuda()),
        Folha::Estatisticas => ("Estatísticas", estatisticas(w)),
        Folha::Opcoes => ("Opções", opcoes()),
    };
    let cartao = container(
        column![
            row![
                text(titulo)
                    .size(20)
                    .font(negrito())
                    .color(Color::WHITE)
                    .width(Length::Fill),
                botao_da_barra(icones::fechar(), "Fechar", false, WordleMsg::Folha(None)),
            ]
            .align_y(Alignment::Center),
            crate::ui::fluido::scrollable(container(corpo).padding(iced::Padding::ZERO.right(4)))
                .style(tema::rolagem),
        ]
        .spacing(12),
    )
    .max_width(460)
    .padding(20)
    .style(|_| container::Style {
        background: Some(tema::rgb(0x1f1f22).into()),
        border: iced::border::rounded(tema::RAIO_GRANDE),
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 24.0,
        },
        ..Default::default()
    });
    let p = anim::progresso("wordle-folha").unwrap_or(1.0);
    let escala = 0.92 + 0.08 * (1.0 - (1.0 - p).powi(3));
    let fora = iced::widget::mouse_area(
        container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.6).into()),
                ..Default::default()
            }),
    )
    .on_press(Msg::Wordle(WordleMsg::Folha(None)));
    iced::widget::stack![
        fora,
        container(crate::ui::fluido::cresce(
            iced::widget::opaque(cartao),
            escala,
            (0.5, 0.5)
        ))
        .center(Length::Fill)
        .padding(12)
    ]
    .into()
}

fn ajuda<'a>() -> Element<'a, Msg> {
    let exemplo = |palavra: &'static str, qual: usize, cor: char, diz: &'static str| {
        column![
            row(palavra.chars().enumerate().map(|(i, l)| tile(
                Some(l),
                (i == qual).then_some(cor),
                34.0
            )))
            .spacing(4),
            text(diz).size(14).color(Color::WHITE),
        ]
        .spacing(6)
    };
    column![
        text(
            "Descubra a palavra em 6 tentativas. Cada tentativa é uma palavra em inglês de \
             5 letras. Depois de cada uma, as cores mostram o quanto você chegou perto."
        )
        .size(14)
        .color(Color::WHITE),
        exemplo("weary", 0, 'g', "O W está na palavra e no lugar certo."),
        exemplo("pills", 1, 'y', "O I está na palavra, mas em outro lugar."),
        exemplo("vague", 3, 'x', "O U não está na palavra."),
        text("A palavra é a mesma para todo mundo e muda à meia-noite.")
            .size(14)
            .color(APAGADO),
    ]
    .spacing(18)
    .into()
}

fn estatisticas<'a>(w: &'a EstadoUiWordle) -> Element<'a, Msg> {
    let Some(m) = w.estado.as_ref().and_then(|e| e.minhas.as_ref()) else {
        return text("As estatísticas ainda não chegaram do servidor.")
            .size(14)
            .color(APAGADO)
            .into();
    };
    let coluna = |v: String, n: &'static str| container(numero(v, n)).center_x(Length::Fill);
    let topo = row![
        coluna(m.jogos.to_string(), "Jogos"),
        coluna(format!("{}%", m.vitorias), "Vitórias"),
        coluna(m.atual.to_string(), "Sequência"),
        coluna(m.melhor.to_string(), "Recorde"),
    ];
    let maior = m.dist.iter().copied().max().unwrap_or(0).max(1);
    let hoje = (w.estado.as_ref())
        .filter(|_| w.ganhou())
        .map(|e| e.tentativas.len());
    let p = anim::progresso("wordle-folha").unwrap_or(1.0);
    let barras = m.dist.iter().enumerate().map(|(i, n)| {
        let cheio = (*n as f32 / maior as f32 * p * 1000.0) as u16;
        let cor = if hoje == Some(i + 1) { verde() } else { VAZIO };
        let barra = container(
            text(n.to_string())
                .size(13)
                .font(negrito())
                .color(Color::WHITE),
        )
        .width(Length::FillPortion(cheio.max(70)))
        .align_x(Alignment::End)
        .padding([3, 8])
        .style(move |_| container::Style {
            background: Some(cor.into()),
            border: iced::border::rounded(3),
            ..Default::default()
        });
        row![
            text((i + 1).to_string())
                .size(14)
                .font(negrito())
                .color(Color::WHITE)
                .width(16),
            barra,
            space().width(Length::FillPortion(1000 - cheio.clamp(70, 999))),
        ]
        .align_y(Alignment::Center)
        .into()
    });
    column![
        topo,
        text("Em quantas tentativas você acertou")
            .size(14)
            .font(negrito())
            .color(Color::WHITE),
        column(barras).spacing(5),
        text(format!("Próxima palavra em {}", ate_a_proxima()))
            .size(14)
            .color(APAGADO),
    ]
    .spacing(16)
    .into()
}

/// Time left until the word changes (midnight, UTC-3, as on the server).
fn ate_a_proxima() -> String {
    let minutos = (chrono::Utc::now().timestamp() - 3 * 3600).div_euclid(60);
    let falta = 24 * 60 - minutos.rem_euclid(24 * 60);
    match falta / 60 {
        0 => format!("{falta} min"),
        h => format!("{h} h {:02} min", falta % 60),
    }
}

fn opcoes<'a>() -> Element<'a, Msg> {
    let o = wordle_opcoes::atuais();
    let linha = |titulo: &'static str, diz: &'static str, ligado: bool, muda| {
        row![
            column![
                text(titulo)
                    .size(16)
                    .font(tema::media())
                    .color(Color::WHITE),
                text(diz).size(13).color(APAGADO),
            ]
            .spacing(2)
            .width(Length::Fill),
            crate::ui::fluido::interruptor(ligado, Msg::Wordle(WordleMsg::Opcoes(muda))),
        ]
        .spacing(16)
        .align_y(Alignment::Center)
    };
    column![
        linha(
            "Modo difícil",
            "As letras reveladas precisam entrar nas próximas tentativas.",
            o.dificil,
            wordle_opcoes::Opcoes {
                dificil: !o.dificil,
                ..o
            },
        ),
        linha(
            "Alto contraste",
            "Laranja e azul no lugar de verde e amarelo.",
            o.contraste,
            wordle_opcoes::Opcoes {
                contraste: !o.contraste,
                ..o
            },
        ),
    ]
    .spacing(20)
    .into()
}

const FUNDO: Color = tema::rgb(0x121213);
const APAGADO: Color = tema::rgb(0xa7a9ad);

/// Falling paper; nothing while `p` is `None`.
struct Confete(Option<f32>);

impl<M> iced::widget::canvas::Program<M> for Confete {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        limites: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        let Some(p) = self.0 else {
            return Vec::new();
        };
        let mut quadro = iced::widget::canvas::Frame::new(renderer, limites.size());
        // Same seed every frame: each piece keeps its own path.
        let mut sorte = fastrand::Rng::with_seed(23);
        let t = p * 2.6;
        let (meio, chao) = (limites.width / 2.0, limites.height);
        for i in 0..90 {
            let vx = (sorte.f32() - 0.5) * limites.width.min(900.0) * 0.9;
            let vy = -chao * (0.75 + 0.7 * sorte.f32());
            let giro = (sorte.f32() - 0.5) * 14.0;
            let lado = 5.0 + 5.0 * sorte.f32();
            let x = meio + vx * (1.0 - (-1.4 * t).exp());
            let y = chao * 0.62 + vy * (1.0 - (-2.0 * t).exp()) / 1.6 + 0.42 * chao * t * t * 0.7;
            let cor = [
                verde(),
                amarelo(),
                tema::rgb(0x5865f2),
                tema::rgb(0xeb6aa8),
                Color::WHITE,
            ][i % 5];
            quadro.with_save(|q| {
                q.translate(iced::Vector::new(x, y));
                q.rotate(giro * t);
                // Turning over on itself: the height goes through zero.
                let alto = lado * 0.6 * (giro * t * 1.3).cos().abs().max(0.15);
                q.fill_rectangle(
                    iced::Point::new(-lado / 2.0, -alto / 2.0),
                    iced::Size::new(lado, alto),
                    Color {
                        a: ((1.0 - p) * 4.0).min(1.0),
                        ..cor
                    },
                );
            });
        }
        vec![quadro.into_geometry()]
    }
}

pub(super) fn confete<'a>(p: Option<f32>) -> Element<'a, Msg> {
    iced::widget::canvas(Confete(p))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// End screen: my card with the colors, sharing it and how the group is doing.
fn resultado<'a>(
    w: &'a EstadoUiWordle,
    grupo: Option<&'a GrupoWordle>,
    meu_uid: Option<&str>,
    tam: iced::Size,
) -> Element<'a, Msg> {
    let frase = match w.estado.as_ref() {
        Some(e) if w.ganhou() => format!("Você acertou em {}/{}", e.tentativas.len(), e.max),
        Some(e) => format!(
            "A palavra era {}",
            e.resposta.as_deref().unwrap_or_default().to_uppercase()
        ),
        None => String::new(),
    };
    let mut col = column![].spacing(18).align_x(Alignment::Center);
    let baixo = tam.height < 430.0;
    let eu = grupo.and_then(|g| g.hoje.iter().find(|j| Some(j.uid.as_str()) == meu_uid));
    if let Some(j) = eu {
        let lado = if baixo { 40.0 } else { 84.0 };
        let cartao = container(
            column![
                crate::ui::avatar::avatar(j.avatar.as_deref(), &j.uid, &j.name, lado, None, FUNDO),
                mini_grade(j, false, 16.0),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .padding(iced::Padding::from([if baixo { 12 } else { 20 }, 20]).bottom(30))
        .style(|_| container::Style {
            border: Border {
                color: Color::WHITE,
                width: 2.0,
                radius: 20.0.into(),
            },
            ..Default::default()
        });
        let enviado = w.compartilhado;
        let compartilha = button(
            row![
                text(if enviado { "No chat" } else { "Compartilhar" })
                    .size(14)
                    .font(tema::media())
                    .color(Color::WHITE),
                ico(
                    if enviado {
                        icones::check()
                    } else {
                        icones::compartilha()
                    },
                    14.0,
                    Color::WHITE
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 14])
        .style(move |_, st| button::Style {
            background: Some(
                match st {
                    _ if enviado => VAZIO,
                    button::Status::Active => verde(),
                    button::Status::Pressed => tema::mistura(verde(), Color::BLACK, 0.2),
                    _ => tema::mistura(verde(), Color::WHITE, 0.14),
                }
                .into(),
            ),
            border: iced::border::rounded(14),
            ..Default::default()
        })
        .on_press_maybe((!enviado).then_some(Msg::Wordle(WordleMsg::Compartilha)));
        // The button sits on the bottom edge of the card.
        col = col.push(
            iced::widget::stack![
                container(cartao).padding(iced::Padding::ZERO.bottom(14)),
                container(compartilha)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::End),
            ]
            .width(Length::Shrink),
        );
    }
    col = col.push(text(frase).size(18).font(negrito()).color(Color::WHITE));
    if let Some((g, vitorias, melhor)) = grupo.and_then(|g| Some((g, g.vitorias?, g.melhor?)))
        && !baixo
    {
        let dias = |n: u32| format!("{n} {}", if n == 1 { "dia" } else { "dias" });
        let coluna = |v: String, n: &'static str| container(numero(v, n)).center_x(150);
        let risco = || {
            container(space().width(3).height(64)).style(|_| container::Style {
                background: Some(CINZA.into()),
                ..Default::default()
            })
        };
        col = col
            .push(text("Estatísticas do grupo").size(15).color(Color::WHITE))
            .push(
                row![
                    coluna(format!("{vitorias}%"), "Vitórias"),
                    risco(),
                    coluna(dias(g.streak), "Sequência atual"),
                    risco(),
                    coluna(dias(melhor), "Melhor sequência"),
                ]
                .align_y(Alignment::Center),
            );
    }
    let p = anim::progresso("wordle-resultado").unwrap_or(1.0);
    let escala = 0.92 + 0.08 * (1.0 - (1.0 - p).powi(3));
    container(crate::ui::fluido::cresce(col, escala, (0.5, 0.5)))
        .center(Length::Fill)
        .into()
}

/// Space around the board and between board, keyboard and edges.
const FOLGA: f32 = 12.0;
const ENTRE_PECAS: f32 = 6.0;

/// Side of a square so that the six rows and the keyboard (three rows, 0.93 of
/// a square each) fit in `tam`.
pub fn lado_da_peca(tam: iced::Size) -> f32 {
    let fixo = 3.0 * FOLGA + 5.0 * ENTRE_PECAS + 2.0 * ENTRE_PECAS;
    let pela_altura = (tam.height - fixo) / (6.0 + 3.0 * 0.93);
    // Width: ten keys of 0.7 of a square and the space between them.
    let pela_largura = (tam.width - 80.0) / 7.0;
    pela_altura.min(pela_largura).clamp(18.0, 62.0).floor()
}

fn jogo_no_tamanho<'a>(w: &'a EstadoUiWordle, tam: iced::Size) -> Element<'a, Msg> {
    let max = w
        .estado
        .as_ref()
        .map(|e| e.max)
        .filter(|m| *m > 0)
        .unwrap_or(6) as usize;
    let tentativas = w
        .estado
        .as_ref()
        .map(|e| e.tentativas.as_slice())
        .unwrap_or(&[]);
    let fim = w.estado.as_ref().and_then(|e| e.fim.clone());
    let lado = lado_da_peca(tam);
    let alt_tecla = (lado * 0.93).round();
    let larg_tecla = (lado * 0.7).round();
    let mut grade = Column::new()
        .spacing(ENTRE_PECAS)
        .align_x(Alignment::Center);
    for i in 0..max {
        let mut linha = row![].spacing(ENTRE_PECAS);
        if let Some(t) = tentativas.get(i) {
            let revela = anim::progresso(&format!("wordle-revela-{i}"));
            for (k, (l, cor)) in t.palavra.chars().zip(t.cores.chars()).enumerate() {
                let peca = match revela.map(|p| virada(p, k)) {
                    // Primeira metade do giro: ainda sem cor.
                    Some(v) if v < 0.5 => tile_escalado(Some(l), None, lado, 1.0 - 2.0 * v, 1.0),
                    Some(v) => tile_escalado(Some(l), Some(cor), lado, 2.0 * v - 1.0, 1.0),
                    None => tile(Some(l), Some(cor), lado),
                };
                // The winning row jumps, one piece after the other.
                let festa = if i + 1 == tentativas.len() && w.ganhou() {
                    anim::progresso(FESTA)
                        .map(|p| ((p * 2600.0 - k as f32 * 100.0) / 420.0).clamp(0.0, 1.0))
                        .map_or(0.0, |p| (p * std::f32::consts::PI).sin() * lado * 0.35)
                } else {
                    0.0
                };
                linha = linha.push(crate::ui::fluido::desloca(
                    celula(peca, lado),
                    iced::Vector::new(0.0, -festa),
                ));
            }
        } else if i == tentativas.len() && fim.is_none() {
            let mut cs = w.atual.chars();
            for k in 0..5 {
                let pulo = anim::progresso(&format!("wordle-pula-{k}"))
                    .map(|p| 1.0 + 0.12 * (p * std::f32::consts::PI).sin())
                    .unwrap_or(1.0);
                linha = linha.push(celula(
                    tile_escalado(cs.next(), None, lado, 1.0, pulo),
                    lado,
                ));
            }
        } else {
            for _ in 0..5 {
                linha = linha.push(tile(None, None, lado));
            }
        }
        // Palavra recusada: a linha treme de um lado para o outro.
        let desvio = if i == tentativas.len() {
            anim::progresso("wordle-treme")
                .map(|p| (p * std::f32::consts::PI * 6.0).sin() * 8.0 * (1.0 - p))
                .unwrap_or(0.0)
        } else {
            0.0
        };
        grade = grade.push(container(linha).padding(Padding {
            left: 8.0 + desvio,
            right: 8.0 - desvio,
            ..Default::default()
        }));
    }

    let teclas = w.estado.as_ref().map(cores_do_teclado).unwrap_or_default();
    let mut teclado = Column::new().spacing(6).align_x(Alignment::Center);
    for (i, linha) in ["qwertyuiop", "asdfghjkl", "zxcvbnm"].iter().enumerate() {
        let mut r = row![].spacing(5);
        if i == 2 {
            r = r.push(tecla(
                text("ENTER")
                    .size((alt_tecla * 0.2).max(9.0))
                    .font(negrito()),
                Msg::Wordle(WordleMsg::Envia),
                None,
                larg_tecla * 1.7,
                alt_tecla,
            ));
        }
        for ch in linha.chars() {
            r = r.push(tecla(
                text(ch.to_ascii_uppercase())
                    .size((alt_tecla * 0.36).max(12.0))
                    .font(negrito()),
                Msg::Wordle(WordleMsg::Tecla(ch)),
                teclas.get(&ch).copied(),
                larg_tecla,
                alt_tecla,
            ));
        }
        if i == 2 {
            r = r.push(tecla(
                ico(
                    icones::apaga_letra(),
                    (alt_tecla * 0.4).max(14.0),
                    Color::WHITE,
                ),
                Msg::Wordle(WordleMsg::Apaga),
                None,
                larg_tecla * 1.7,
                alt_tecla,
            ));
        }
        teclado = teclado.push(r);
    }

    let aviso = match (&fim, &w.erro) {
        (Some(f), _) if f == "ganhou" => (!w.viu_resultado).then(|| {
            [
                "Genial!",
                "Magnífico!",
                "Impressionante!",
                "Esplêndido!",
                "Muito bom!",
                "Ufa!",
            ][tentativas.len().clamp(1, 6) - 1]
                .to_string()
        }),
        (Some(_), _) => (w.estado.as_ref())
            .and_then(|e| e.resposta.as_ref())
            .map(|r| r.to_uppercase()),
        (None, Some(e)) => Some(e.clone()),
        (None, None) => None,
    };
    // White note over the first row, as in the original: nothing moves for it.
    let aviso = aviso.map(|a| {
        container(
            container(text(a).size(14).font(negrito()).color(FUNDO))
                .padding([9, 14])
                .style(|_| container::Style {
                    background: Some(Color::WHITE.into()),
                    border: iced::border::rounded(4),
                    ..Default::default()
                }),
        )
        .center_x(Length::Fill)
        .padding(iced::Padding::ZERO.top(FOLGA + lado * 0.3))
        .into()
    });

    let jogo = column![
        container(grade).center(Length::Fill),
        container(teclado)
            .center_x(Length::Fill)
            .padding(iced::Padding::ZERO.bottom(FOLGA)),
    ];
    iced::widget::stack![jogo].extend(aviso).into()
}

/// O cartão "Wordle" da coluna da esquerda (jogo aberto ou minimizado).
pub fn cartao_da_coluna<'a>(titulo_da_conversa: &'a str, modo: ModoWordle) -> Element<'a, Msg> {
    let c = tema::cores();
    container(
        row![
            button(
                row![
                    ico(icones::grade(), 18.0, c.texto),
                    column![
                        text("Wordle").size(14).font(negrito()),
                        text(titulo_da_conversa).size(12).style(fraco),
                    ]
                    .spacing(1),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 8])
            .style(tema::item_de_lista)
            .on_press(Msg::Wordle(WordleMsg::Modo(
                if modo == ModoWordle::Minimizado {
                    ModoWordle::Normal
                } else {
                    ModoWordle::Minimizado
                }
            ))),
            button(ico(icones::sair(), 16.0, c.perigo_texto()))
                .padding(8)
                .style(tema::botao_icone(false, true))
                .on_press(Msg::Wordle(WordleMsg::Fecha)),
        ]
        .align_y(Alignment::Center),
    )
    .padding(4)
    .style(move |_| container::Style {
        background: Some(Background::Color(c.palco)),
        border: Border {
            radius: tema::RAIO.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .into()
}

fn mini_grade<'a>(j: &'a JogadorWordle, claro: bool, lado: f32) -> Element<'a, Msg> {
    let (vazio, risco) = if claro {
        (Color::WHITE, tema::rgb(0xd3d6da))
    } else {
        (FUNDO, tema::rgb(0x3a3a3c))
    };
    column((0..6).map(|i| {
        let cores = j.cores.get(i).map(String::as_str).unwrap_or("     ");
        row(cores.chars().map(|ch| {
            let (cor, borda) = match ch {
                'g' => (verde(), verde()),
                'y' => (amarelo(), amarelo()),
                ' ' => (vazio, risco),
                _ if claro => (tema::rgb(0x787c7e), tema::rgb(0x787c7e)),
                _ => (CINZA, CINZA),
            };
            container(space().width(lado).height(lado))
                .style(move |_| container::Style {
                    background: Some(Background::Color(cor)),
                    border: Border {
                        color: borda,
                        width: 1.0,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .into()
        }))
        .spacing(1)
        .into()
    }))
    .spacing(1)
    .into()
}

pub const LARGURA_TENTATIVAS: f32 = 250.0;

/// Popup com as tentativas de uma pessoa: avatar, situação e a grade grande.
/// Só as cores (o servidor não manda as letras de ninguém).
pub fn cartao_tentativas<'a>(j: &'a JogadorWordle, numero: i64) -> Element<'a, Msg> {
    let c = tema::cores();
    let situacao = match j.fim.as_deref() {
        Some("ganhou") => format!("Solved in {}/6", j.n),
        Some(_) => "Didn't solve it".to_string(),
        None => format!("Playing — {}/6", j.n),
    };
    let mut grade = Column::new().spacing(5).align_x(Alignment::Center);
    for i in 0..6 {
        let mut r = row![].spacing(5);
        match j.cores.get(i) {
            Some(cores) => {
                for ch in cores.chars() {
                    r = r.push(tile(None, Some(ch), 30.0));
                }
            }
            None => {
                for _ in 0..5 {
                    r = r.push(tile(None, None, 30.0));
                }
            }
        }
        grade = grade.push(r);
    }
    let topo = row![
        crate::ui::avatar::avatar(j.avatar.as_deref(), &j.uid, &j.name, 40.0, None, c.lateral),
        column![
            text(j.name.as_str()).size(15).font(negrito()),
            text(format!("Wordle No. {numero}")).size(12).style(fraco),
            text(situacao).size(12).style(fraco),
        ]
        .spacing(2),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    container(column![topo, grade].spacing(14).align_x(Alignment::Center))
        .width(LARGURA_TENTATIVAS)
        .padding(16)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.lateral)),
            text_color: Some(c.texto),
            border: Border {
                radius: tema::RAIO_GRANDE.into(),
                ..Default::default()
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 16.0,
            },
            ..Default::default()
        })
        .into()
}

/// "Ana was playing", "Ana and Bia are playing" (somebody has the board open).
pub fn frase_jogando(nomes: &[&str], agora: bool) -> String {
    match nomes {
        [] => String::new(),
        [um] => format!("{um} {} playing", if agora { "is" } else { "was" }),
        [resto @ .., ultimo] => format!(
            "{} and {ultimo} {} playing",
            resto.join(", "),
            if agora { "are" } else { "were" }
        ),
    }
}

/// Quem ganhou primeiro (menos tentativas); quem perdeu por último.
pub fn ordena_resultados(v: &[JogadorWordle]) -> Vec<&JogadorWordle> {
    let mut o: Vec<&JogadorWordle> = v.iter().collect();
    o.sort_by_key(|j| (j.fim.as_deref() != Some("ganhou"), j.n));
    o
}

/// "Wordle APP" no chat (prints 16 e 17).
fn abre_previa_app() -> Msg {
    Msg::AbrePrevia {
        uid: None,
        nome: "Wordle".into(),
        app: true,
    }
}

/// Round light logo with the 3×3 grid of the game.
fn logo<'a>(lado: f32) -> Element<'a, Msg> {
    let q = (lado * 0.17).round();
    let escuro = tema::rgb(0x121213);
    let quadro = move |cor: Color| {
        container(space().width(q).height(q))
            .style(move |_| container::Style {
                background: Some(cor.into()),
                border: Border {
                    color: escuro,
                    width: 1.0,
                    radius: 1.0.into(),
                },
                ..Default::default()
            })
            .into()
    };
    let (g, y, b) = (tema::rgb(0x6aaa64), tema::rgb(0xc9b458), Color::WHITE);
    let grade =
        column([[b, b, b], [y, g, b], [g, g, g]].map(|l| row(l.map(quadro)).spacing(1).into()))
            .spacing(1);
    container(grade)
        .center(lado)
        .style(move |_| container::Style {
            background: Some(tema::rgb(0xe3e3e1).into()),
            border: iced::border::rounded(lado / 2.0),
            ..Default::default()
        })
        .into()
}

/// The app message, on the same columns as everybody's: picture at the edge,
/// text at 56 px from it. `de` is who used the command.
pub fn mensagem_app<'a>(
    m: &'a Mensagem,
    grupo: Option<&'a GrupoWordle>,
    de: Option<&'a crate::avisos::Membro>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut corpo = Column::new().spacing(4);
    corpo = corpo.push(
        row![
            iced::widget::mouse_area(
                text("Wordle")
                    .size(16)
                    .font(tema::media())
                    .color(tema::texto_forte())
            )
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(abre_previa_app()),
            container(text("APP").size(11).font(tema::media()).color(Color::WHITE))
                .padding([1, 5])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.destaque)),
                    border: iced::border::rounded(4),
                    ..Default::default()
                }),
            texto_sel(
                crate::ui::conversa::quando(m.ts),
                12.0,
                tema::texto_apagado()
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    if let Some(g) = grupo {
        let ontem = ordena_resultados(&g.ontem);
        if g.streak > 0 && !ontem.is_empty() {
            corpo = corpo.push(texto_sel(
                format!("Your group is on a {} day streak!", g.streak),
                tema::TEXTO_CHAT,
                c.texto,
            ));
            corpo = corpo.push(texto_sel(
                "Here are yesterday's results:",
                tema::TEXTO_CHAT,
                c.texto,
            ));
            for (i, j) in ontem.iter().enumerate() {
                let placar = if j.fim.as_deref() == Some("ganhou") {
                    format!("{}/6", j.n)
                } else {
                    "X/6".to_string()
                };
                corpo = corpo.push(
                    row![
                        if i == 0 && j.fim.as_deref() == Some("ganhou") {
                            ico(icones::coroa(), 14.0, c.alerta)
                        } else {
                            space().width(14).into()
                        },
                        texto_sel(format!("{placar}: @{}", j.name), tema::TEXTO_CHAT, c.texto),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }
        }
        if !g.hoje.is_empty() {
            let nomes: Vec<&str> = g.hoje.iter().map(|j| j.name.as_str()).collect();
            corpo = corpo.push(texto_sel(
                frase_jogando(&nomes, g.hoje.iter().any(|j| j.jogando)),
                tema::TEXTO_CHAT,
                c.texto,
            ));
            // Como no Discord: uma pessoa, avatar grande ao lado da grade; mais
            // de uma, um cartão em pé por pessoa (avatar em cima).
            let sozinho = g.hoje.len() == 1;
            let claro = tema::luminancia(c.fundo) > 0.5;
            let fundo = if claro { Color::WHITE } else { FUNDO };
            let cartao = |j: &'a JogadorWordle| -> Element<'a, Msg> {
                let av = crate::ui::avatar::avatar(
                    j.avatar.as_deref(),
                    &j.uid,
                    &j.name,
                    if sozinho { 120.0 } else { 80.0 },
                    None,
                    fundo,
                );
                let dentro: Element<'a, Msg> = if sozinho {
                    row![av, mini_grade(j, claro, 23.0)]
                        .spacing(25)
                        .align_y(Alignment::Center)
                        .into()
                } else {
                    column![av, mini_grade(j, claro, 15.0)]
                        .spacing(10)
                        .align_x(Alignment::Center)
                        .into()
                };
                let cartao = container(dentro)
                    .padding(if sozinho { [20, 28] } else { [14, 13] })
                    .style(move |_| container::Style {
                        border: Border {
                            color: if claro {
                                tema::rgb(0xd3d6da)
                            } else {
                                tema::rgb(0x3a3a3c)
                            },
                            width: 1.0,
                            radius: 16.0.into(),
                        },
                        ..Default::default()
                    });
                // Clicar na pessoa mostra as tentativas dela (só as cores).
                iced::widget::mouse_area(cartao)
                    .interaction(iced::mouse::Interaction::Pointer)
                    .on_press(Msg::AbreTentativasWordle {
                        dia: g.dia.clone(),
                        uid: j.uid.clone(),
                    })
                    .into()
            };
            let mut cards = row![].spacing(12);
            for j in &g.hoje {
                cards = cards.push(cartao(j));
            }
            let cards = cards.wrap().vertical_spacing(12);
            corpo = corpo.push(
                container(
                    column![text(format!("Wordle No. {}", g.numero)).size(13), cards,]
                        .spacing(10)
                        .align_x(Alignment::Center),
                )
                .center_x(Length::Fill)
                .max_width(512)
                .padding(16)
                .style(move |_| container::Style {
                    background: Some(Background::Color(fundo)),
                    border: Border {
                        radius: tema::RAIO_GRANDE.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        }
    }
    corpo = corpo.push(
        button(text("Play now!").size(14).font(tema::media()))
            .padding([7, 16])
            .style(tema::botao_primario)
            .on_press(Msg::Wordle(WordleMsg::Abre(m.extra.wordle_dia.clone()))),
    );
    let linha = row![
        iced::widget::mouse_area(logo(40.0))
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(abre_previa_app()),
        corpo
    ]
    .spacing(16);
    let Some(quem) = m.extra.quem.as_deref() else {
        return linha.into();
    };
    column![
        crate::ui::chat::linha_com_gancho(quem, de, "usou".into(), Some("/wordle")),
        linha
    ]
    .into()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::api::TentativaWordle;

    #[test]
    fn mensagem_de_outro_dia_abre_a_de_hoje() {
        assert!(de_dia_anterior("20743", 20744));
        assert!(de_dia_anterior("20743_r2", 20744));
        assert!(!de_dia_anterior("20744_r3", 20744));
        assert!(!de_dia_anterior("lixo", 20744));
    }

    #[test]
    fn pecas_cabem_no_espaco() {
        // Janela de 720 px no modo normal: ~370 px para o jogo.
        let l = lado_da_peca(iced::Size::new(760.0, 370.0));
        assert!(8.8 * l + 78.0 <= 370.0 + 0.5);
        // Com espaço sobrando, para em 62.
        assert_eq!(lado_da_peca(iced::Size::new(2000.0, 2000.0)), 62.0);
    }

    #[test]
    fn frase_de_quem_jogou() {
        assert_eq!(frase_jogando(&["Ana"], false), "Ana was playing");
        assert_eq!(
            frase_jogando(&["Ana", "Bia"], true),
            "Ana and Bia are playing"
        );
        assert_eq!(
            frase_jogando(&["Ana", "Bia", "Caio"], false),
            "Ana, Bia and Caio were playing"
        );
    }

    #[test]
    fn entrada_so_aceita_letras_ate_cinco() {
        assert_eq!(filtra_entrada("Cr4ne!x"), "crnex");
        assert_eq!(filtra_entrada("abcdefgh"), "abcde");
    }

    #[test]
    fn teclado_guarda_a_melhor_cor() {
        let e = EstadoWordle {
            tentativas: vec![
                TentativaWordle {
                    palavra: "crate".into(),
                    cores: "gggxg".into(),
                },
                TentativaWordle {
                    palavra: "eager".into(),
                    cores: "yyxxy".into(),
                },
            ],
            ..Default::default()
        };
        let m = cores_do_teclado(&e);
        assert_eq!(m[&'e'], 'g'); // verde na 1ª, amarelo na 2ª: fica verde
        assert_eq!(m[&'t'], 'x');
    }

    #[test]
    fn hard_mode_asks_for_revealed_letters() {
        let t = [TentativaWordle {
            palavra: "crate".into(),
            cores: "gxyxx".into(),
        }];
        assert!(falta_no_dificil(&t, "spare").unwrap().contains("1ª letra"));
        assert!(falta_no_dificil(&t, "cloud").unwrap().contains("ter A"));
        assert_eq!(falta_no_dificil(&t, "canal"), None);
        assert_eq!(falta_no_dificil(&[], "canal"), None);
    }

    #[test]
    fn shared_result_has_only_squares() {
        let mut e = EstadoWordle {
            numero: 357,
            max: 6,
            tentativas: vec![TentativaWordle {
                palavra: "crane".into(),
                cores: "ggggg".into(),
            }],
            ..Default::default()
        };
        assert_eq!(texto_do_resultado(&e), None);
        e.fim = Some("ganhou".into());
        let t = texto_do_resultado(&e).unwrap();
        assert!(t.starts_with("Wordle 357 1/6"));
        assert!(!t.contains("crane"));
        assert_eq!(t.lines().count(), 2);
    }

    #[test]
    fn quem_ganhou_primeiro_aparece_antes() {
        let j = |n: u32, fim: &str| JogadorWordle {
            uid: n.to_string(),
            name: n.to_string(),
            avatar: None,
            n,
            fim: Some(fim.into()),
            jogando: false,
            cores: vec![],
        };
        let v = vec![j(6, "perdeu"), j(5, "ganhou"), j(3, "ganhou")];
        let o: Vec<u32> = ordena_resultados(&v).iter().map(|x| x.n).collect();
        assert_eq!(o, vec![3, 5, 6]);
    }
}
