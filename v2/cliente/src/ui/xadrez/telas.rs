//! The game on the stage and the cards of a game, in the chat and in the list.

use super::super::{avatar, conversa, efeitos, fluido, texto_sel, wordle};
use super::praca::{self, Lugar};
use super::*;
use iced::widget::column;

pub(super) fn caixa(cor: Color, raio: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(cor)),
        border: iced::border::rounded(raio),
        ..Default::default()
    }
}

/// Buttons over the dark stage. `base` is the color at rest.
pub(super) fn botao_do_jogo(
    base: Color,
    cor: Color,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, st| button::Style {
        background: Some(Background::Color(match st {
            button::Status::Active => base,
            button::Status::Hovered => tema::mistura(base, Color::WHITE, 0.12),
            button::Status::Pressed => tema::mistura(base, Color::BLACK, 0.2),
            button::Status::Disabled => tema::mistura(base, FUNDO, 0.5),
        })),
        text_color: if st == button::Status::Disabled {
            tema::mistura(cor, base, 0.6)
        } else {
            cor
        },
        border: iced::border::rounded(tema::RAIO),
        ..Default::default()
    }
}

pub(super) fn botao_de_texto<'a>(
    rotulo: &'a str,
    base: Color,
    cor: Color,
    msg: Option<XadrezMsg>,
) -> Element<'a, Msg> {
    button(container(text(rotulo).size(14).font(tema::media())).center_x(Length::Fill))
        .width(Length::Fill)
        .padding([9, 12])
        .style(botao_do_jogo(base, cor))
        .on_press_maybe(msg.map(manda))
        .into()
}

pub(super) fn botao_da_barra<'a>(
    icone: iced::widget::svg::Handle,
    dica: &'static str,
    msg: XadrezMsg,
) -> Element<'a, Msg> {
    let b = button(ico(icone, 22.0, Color::WHITE))
        .padding(7)
        .style(|_, st| button::Style {
            background: match st {
                button::Status::Active => None,
                _ => Some(PAINEL_FORTE.into()),
            },
            border: iced::border::rounded(tema::RAIO),
            ..Default::default()
        })
        .on_press(manda(msg));
    efeitos::com_dica(b, dica, iced::widget::tooltip::Position::Bottom)
}

/// Minimize, take the whole window and leave, at the end of the bar.
pub(super) fn botoes_de_janela<'a>(modo: Modo, jogo: bool) -> Element<'a, Msg> {
    let expandido = modo == Modo::Expandido;
    let muda = |m| {
        if jogo {
            XadrezMsg::Modo(m)
        } else {
            XadrezMsg::ModoDaPraca(m)
        }
    };
    let mut r = row![container(space().width(1).height(24)).style(caixa(PAINEL_FORTE, 0.0))]
        .spacing(6)
        .align_y(Alignment::Center);
    if jogo {
        r = r.push(botao_da_barra(
            icones::seta_baixo(),
            "Minimizar",
            XadrezMsg::Modo(Modo::Minimizado),
        ));
    }
    let (icone, dica, outro) = if expandido {
        (icones::minimizar(), "Mostrar o chat", Modo::Normal)
    } else {
        (icones::maximizar(), "Ocupar a tela", Modo::Expandido)
    };
    r.push(botao_da_barra(icone, dica, muda(outro)))
        .push(botao_da_barra(
            icones::sair(),
            if jogo { "Sair do jogo" } else { "Fechar" },
            if jogo {
                XadrezMsg::Fecha
            } else {
                XadrezMsg::FechaPraca
            },
        ))
        .into()
}

/// Round picture of a player; the computer has a chip.
pub(super) fn foto<'a>(
    j: Option<&Jogador>,
    membros: &'a [Membro],
    lado: f32,
    fundo: Color,
) -> Element<'a, Msg> {
    let redondo = |icone, cor| {
        container(ico(icone, lado * 0.55, Color::WHITE))
            .center(lado)
            .style(caixa(cor, lado / 2.0))
            .into()
    };
    let Some(j) = j else {
        return redondo(icones::pessoa(), PAINEL_FORTE);
    };
    if j.uid.is_empty() {
        return redondo(icones::computador(), tema::rgb(0x5865f2));
    }
    match membros.iter().find(|m| m.uid == j.uid) {
        Some(m) => avatar::avatar(m.avatar.as_deref(), &m.uid, &m.name, lado, None, fundo),
        None => avatar::avatar(None, "", "?", lado, None, fundo),
    }
}

/// Name, picture, what was captured and the clock, above or below the board.
fn barra_de_jogador<'a>(
    x: &EstadoXadrez,
    p: &Partida,
    lado: usize,
    membros: &'a [Membro],
) -> Element<'a, Msg> {
    let j = p.jogador(lado);
    let nome = j.map_or("Esperando alguém…".to_string(), |j| j.nome.clone());
    let ([brancas, pretas], vantagem) = x.jogo.capturas(x.vendo());
    let (tomadas, mais) = if lado == 0 {
        (brancas, vantagem)
    } else {
        (pretas, -vantagem)
    };
    let dele = if lado == 0 { Lado::Black } else { Lado::White };
    let nada = tomadas.is_empty() && mais <= 0;
    let mut tomou = row![tabuleiro::capturadas(dele, tomadas)]
        .spacing(6)
        .align_y(Alignment::Center);
    if mais > 0 {
        tomou = tomou.push(text(format!("+{mais}")).size(12).color(APAGADO));
    }
    let vez = p.jogando() && x.no_fim() % 2 == lado;
    let venceu = p.fim.as_ref().and_then(|f| f.vencedor) == Some(lado);
    let mut topo = row![
        crate::ui::uma_linha::uma_linha(nome)
            .size(15)
            .font(negrito())
            .color(Color::WHITE),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if venceu {
        topo = topo.push(ico(icones::coroa(), 15.0, tema::cores().alerta));
    }
    let mut barra = row![
        foto(j, membros, 34.0, FUNDO),
        container(column![topo].push((!nada).then_some(tomou)).spacing(1))
            .width(Length::Fill)
            .clip(true),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if let Some(t) = p.tempo {
        let pouco = p.corre && p.fim.is_none() && t[lado] < 20_000.0;
        let (fundo, cor) = match (vez, pouco && vez) {
            (_, true) => (tema::rgb(0xd13b3b), Color::WHITE),
            (true, _) => (Color::WHITE, tema::rgb(0x1b1c1e)),
            _ => (PAINEL_FORTE, APAGADO),
        };
        barra = barra.push(
            container(text(relogio(t[lado])).size(19).font(negrito()).color(cor))
                .center_y(34)
                .align_x(Alignment::End)
                .width(92)
                .padding([0, 10])
                .style(caixa(fundo, tema::RAIO)),
        );
    } else if vez {
        barra = barra.push(
            container(
                text("Vez")
                    .size(13)
                    .font(negrito())
                    .color(tema::rgb(0x1b1c1e)),
            )
            .padding([4, 12])
            .style(caixa(Color::WHITE, tema::RAIO)),
        );
    }
    container(barra).center_y(BARRA).width(Length::Fill).into()
}

/// The board as it is now, with what can be done on it.
fn cena(x: &EstadoXadrez, p: &Partida, eu: Option<usize>) -> Tabuleiro {
    let n = x.vendo();
    let pos = x.jogo.posicao(n);
    let ultimo = n.checked_sub(1).and_then(|i| x.jogo.passos.get(i));
    let mut t = Tabuleiro::parado(pos, x.virado, ultimo.map(|l| (l.de, l.para)));
    t.letras = true;
    if let Some(progresso) = anim::progresso("xadrez-lance") {
        t.p = 1.0 - (1.0 - progresso).powi(3);
        t.desliza.clone_from(&x.desliza);
        t.some = x.some;
    }
    let minha_vez = p.jogando() && x.olhando.is_none() && !x.enviando && eu == Some(x.no_fim() % 2);
    let espera = !minha_vez && x.pode_premover(p, eu);
    if (minha_vez && x.promove.is_none()) || espera {
        t.mexe = Some(if eu == Some(0) {
            Lado::White
        } else {
            Lado::Black
        });
        t.escolhida = x.escolhida;
        if let Some(c) = x.escolhida {
            t.destinos = if espera {
                regras::destinos_de_premove(pos, &x.casas_do_premove(), c)
            } else {
                regras::destinos(pos, c)
            };
        }
    }
    if espera {
        t.casas = x.casas_do_premove();
        t.premoves = x.premoves.iter().flat_map(|(a, b)| [*a, *b]).collect();
    }
    t
}

/// The four pieces a pawn can become, over the column where it arrived.
fn escolha_de_promocao<'a>(x: &EstadoXadrez, lado: f32) -> Option<Element<'a, Msg>> {
    let (_, para) = x.promove?;
    let casa = lado / 8.0;
    let (cx, cy) = Tabuleiro::na_tela(x.virado, para);
    let cor = x.jogo.atual().side_to_move();
    let mut opcoes = [Piece::Queen, Piece::Knight, Piece::Rook, Piece::Bishop];
    if cy != 0 {
        opcoes.reverse();
    }
    let botoes = opcoes.map(|p| {
        button(
            iced::widget::svg(tabuleiro::peca(cor, p))
                .width(casa)
                .height(casa),
        )
        .padding(0)
        .style(|_, st| button::Style {
            background: match st {
                button::Status::Active => None,
                _ => Some(tema::rgb(0xd5dbc8).into()),
            },
            border: iced::border::rounded(4),
            ..Default::default()
        })
        .on_press(manda(XadrezMsg::Promove(Some(p))))
        .into()
    });
    let cartao = container(column(botoes)).style(|_| container::Style {
        background: Some(Color::WHITE.into()),
        border: iced::border::rounded(4),
        shadow: tema::sombra(),
        ..Default::default()
    });
    let s = anim::progresso("xadrez-promove").unwrap_or(1.0);
    let cresce = fluido::cresce(
        cartao,
        0.85 + 0.15 * (1.0 - (1.0 - s).powi(3)),
        (0.5, if cy == 0 { 0.0 } else { 1.0 }),
    );
    let fora =
        mouse_area(
            container(space())
                .width(lado)
                .height(lado)
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.28).into()),
                    border: iced::border::rounded(5),
                    ..Default::default()
                }),
        )
        .on_press(manda(XadrezMsg::Promove(None)));
    let lugar = container(iced::widget::opaque(cresce)).padding(Padding {
        left: f32::from(cx) * casa,
        top: if cy == 0 { 0.0 } else { casa * 4.0 },
        ..Default::default()
    });
    Some(iced::widget::opaque(stack![fora, lugar]))
}

/// Who won and what to do next, over the board.
fn cartao_do_fim<'a>(
    x: &EstadoXadrez,
    p: &Partida,
    eu: Option<usize>,
    membros: &'a [Membro],
    lado: f32,
) -> Option<Element<'a, Msg>> {
    let f = p.fim.as_ref()?;
    // The last move finishes sliding before the card covers the board.
    if x.viu_fim || x.olhando.is_some() || anim::progresso("xadrez-espera-fim").is_some() {
        return None;
    }
    let ganhei = eu.is_some() && f.vencedor == eu;
    let cor_do_topo = if ganhei { VERDE } else { PAINEL_FORTE };
    let topo = container(
        column![
            text(titulo_do_fim(p, f, eu))
                .size(24)
                .font(negrito())
                .color(Color::WHITE),
            text(por_que(f))
                .size(14)
                .color(tema::mistura(cor_do_topo, Color::WHITE, 0.75)),
        ]
        .spacing(2)
        .align_x(Alignment::Center),
    )
    .center_x(Length::Fill)
    .padding([16, 12])
    .style(move |_| container::Style {
        background: Some(cor_do_topo.into()),
        border: iced::Border {
            radius: iced::border::Radius::default().top(tema::RAIO_GRANDE),
            ..Default::default()
        },
        ..Default::default()
    });
    let pessoa = |l: usize| {
        let venceu = f.vencedor == Some(l);
        column![
            container(foto(p.jogador(l), membros, 56.0, PAINEL))
                .padding(3)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: if venceu { VERDE } else { Color::TRANSPARENT },
                        width: 3.0,
                        radius: 31.0.into(),
                    },
                    ..Default::default()
                }),
            crate::ui::uma_linha::uma_linha(p.nome(l).to_string())
                .size(13)
                .font(tema::media())
                .color(Color::WHITE),
        ]
        .spacing(4)
        .width(110)
        .clip(true)
        .align_x(Alignment::Center)
    };
    let meio: Element<'a, Msg> = if p.cancelada() || x.local.is_some() {
        text("×").size(22).color(APAGADO).into()
    } else {
        column![
            text(format!("{} – {}", pontos(p.placar[0]), pontos(p.placar[1])))
                .size(22)
                .font(negrito())
                .color(Color::WHITE),
            text("no placar").size(12).color(APAGADO),
        ]
        .align_x(Alignment::Center)
        .into()
    };
    let mut corpo = column![
        row![pessoa(0), container(meio).center_x(Length::Fill), pessoa(1)]
            .align_y(Alignment::Center)
    ]
    .spacing(16)
    .padding(16);
    corpo = corpo.push(depois_do_fim(x, p, eu));
    let fechar = container(
        button(ico(icones::fechar(), 16.0, Color::WHITE))
            .padding(6)
            .style(|_, st| button::Style {
                background: (st != button::Status::Active)
                    .then_some(Color::from_rgba(0.0, 0.0, 0.0, 0.3).into()),
                border: iced::border::rounded(tema::RAIO),
                ..Default::default()
            })
            .on_press(manda(XadrezMsg::FechaFim)),
    )
    .align_x(Alignment::End)
    .width(Length::Fill)
    .padding(6);
    let cartao = container(stack![column![topo, corpo], fechar])
        .width(320.0_f32.min(lado))
        .style(|_| container::Style {
            background: Some(PAINEL.into()),
            border: iced::border::rounded(tema::RAIO_GRANDE),
            shadow: tema::sombra(),
            ..Default::default()
        });
    let s = anim::progresso("xadrez-fim").unwrap_or(1.0);
    Some(
        container(iced::widget::opaque(fluido::cresce(
            cartao,
            0.8 + 0.2 * (1.0 - (1.0 - s).powi(3)),
            (0.5, 0.5),
        )))
        .center(lado)
        .into(),
    )
}

/// The review for everybody, and playing again for who played.
fn depois_do_fim<'a>(x: &EstadoXadrez, p: &Partida, eu: Option<usize>) -> Element<'a, Msg> {
    column![]
        .push(super::analise::botao_revisar(p))
        .push(eu.map(|_| botoes_do_fim(x, p, eu)))
        .spacing(8)
        .into()
}

/// Rematch and a new game.
fn botoes_do_fim<'a>(x: &EstadoXadrez, p: &Partida, eu: Option<usize>) -> Element<'a, Msg> {
    let nova = botao_de_texto(
        "Nova partida",
        PAINEL_FORTE,
        Color::WHITE,
        Some(XadrezMsg::Cria {
            computador: x.local.is_some(),
        }),
    );
    if p.cancelada() {
        return nova;
    }
    if x.local.is_some() {
        return row![
            botao_de_texto(
                "Jogar de novo",
                PAINEL_FORTE,
                Color::WHITE,
                Some(XadrezMsg::DeNovo)
            ),
            nova
        ]
        .spacing(8)
        .into();
    }
    let meu = eu.and_then(|l| p.jogador(l)).map(|j| j.uid.clone());
    let (rotulo, cor, msg) = match &p.revanche {
        Some(r) if Some(r) == meu.as_ref() => ("Revanche pedida", PAINEL_FORTE, None),
        Some(_) => (
            "Aceitar revanche",
            VERDE,
            Some(XadrezMsg::Age(p.id.clone(), "revanche")),
        ),
        None => (
            "Revanche",
            PAINEL_FORTE,
            Some(XadrezMsg::Age(p.id.clone(), "revanche")),
        ),
    };
    row![botao_de_texto(rotulo, cor, Color::WHITE, msg), nova]
        .spacing(8)
        .into()
}

/// The moves, two by two, with the one on the board marked.
pub(super) fn lista_de_lances<'a>(x: &EstadoXadrez) -> Element<'a, Msg> {
    if x.jogo.passos.is_empty() {
        return container(text("Os lances aparecem aqui.").size(14).color(APAGADO))
            .center(Length::Fill)
            .into();
    }
    let vendo = x.vendo();
    let revisao = match &x.revisao {
        Some(Revisando::Pronta { r, .. }) => Some(r),
        _ => None,
    };
    let lance = |i: usize| -> Element<'a, Msg> {
        let Some(l) = x.jogo.passos.get(i) else {
            return space().width(Length::Fill).into();
        };
        let atual = i + 1 == vendo;
        let rotulo = revisao
            .and_then(|r| r.notas.get(i))
            .map(|n| n.rotulo)
            .filter(|r| r.chama_atencao());
        let cor = match rotulo {
            Some(r) => tema::mistura(r.cor(), Color::WHITE, 0.2),
            None if atual => Color::WHITE,
            None => tema::rgb(0xd5d6d9),
        };
        button(
            row![
                text(l.nome.clone())
                    .size(14)
                    .font(if atual { negrito() } else { tema::media() })
            ]
            .push(rotulo.map(|r| super::analise::selo_de(r, 15.0)))
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([4, 8])
        .style(move |_, st| button::Style {
            background: match st {
                _ if atual => Some(tema::rgb(0x4b4d54).into()),
                button::Status::Active => None,
                _ => Some(tema::rgb(0x36383d).into()),
            },
            text_color: cor,
            border: iced::border::rounded(4),
            ..Default::default()
        })
        .on_press(manda(XadrezMsg::Olha(i + 1)))
        .into()
    };
    let linhas = (0..x.no_fim().div_ceil(2)).map(|k| {
        container(
            row![
                container(text(format!("{}.", k + 1)).size(13).color(APAGADO)).width(34),
                lance(2 * k),
                lance(2 * k + 1),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([1, 8])
        .style(caixa(
            if k % 2 == 1 {
                tema::rgb(0x25262a)
            } else {
                PAINEL
            },
            0.0,
        ))
        .into()
    });
    fluido::scrollable(Column::with_children(linhas).padding([4, 0]))
        .id(LISTA)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// One line saying where the game is.
fn situacao(x: &EstadoXadrez, p: &Partida, eu: Option<usize>) -> (String, Color) {
    if let Some(e) = &x.erro {
        return (e.clone(), tema::rgb(0xf28b82));
    }
    if let Some(f) = &p.fim {
        return (frase_do_fim(p, f, eu), Color::WHITE);
    }
    if !p.jogando() {
        return ("Esperando alguém aceitar".into(), APAGADO);
    }
    if x.olhando.is_some() {
        return ("Vendo um lance anterior".into(), APAGADO);
    }
    let vez = x.no_fim() % 2;
    let xeque = x.jogo.passos.last().is_some_and(|l| l.xeque());
    let frase = if eu == Some(vez) {
        "Sua vez".to_string()
    } else {
        format!("Vez de {}", p.nome(vez))
    };
    if xeque {
        (format!("Xeque! {frase}"), tema::rgb(0xf28b82))
    } else {
        (frase, Color::WHITE)
    }
}

pub(super) fn botoes_de_navegar<'a>(x: &EstadoXadrez) -> Element<'a, Msg> {
    let (n, fim) = (x.vendo(), x.no_fim());
    let b = |icone, dica, para: Option<usize>| {
        efeitos::com_dica(
            button(
                container(ico(
                    icone,
                    18.0,
                    if para.is_some() {
                        Color::WHITE
                    } else {
                        tema::rgb(0x5c5e64)
                    },
                ))
                .center_x(Length::Fill),
            )
            .width(Length::Fill)
            .padding([7, 0])
            .style(botao_do_jogo(PAINEL_FORTE, Color::WHITE))
            .on_press_maybe(para.map(|k| manda(XadrezMsg::VaiAo(k)))),
            dica,
            iced::widget::tooltip::Position::Top,
        )
    };
    row![
        b(icones::primeiro(), "Início", (n > 0).then_some(0)),
        b(icones::esquerda(), "Lance anterior (←)", n.checked_sub(1)),
        b(
            icones::seta_direita(),
            "Próximo lance (→)",
            (n < fim).then_some(n + 1)
        ),
        b(icones::ultimo(), "Agora", (n < fim).then_some(fim)),
    ]
    .spacing(4)
    .into()
}

/// What can be done now: answer a draw, give up, play again.
fn acoes<'a>(x: &EstadoXadrez, p: &Partida, eu: Option<usize>) -> Option<Element<'a, Msg>> {
    if p.fim.is_some() {
        return Some(depois_do_fim(x, p, eu));
    }
    let lado = eu?;
    if !p.jogando() {
        return Some(botao_de_texto(
            "Cancelar convite",
            PAINEL_FORTE,
            Color::WHITE,
            Some(XadrezMsg::Age(p.id.clone(), "cancelar")),
        ));
    }
    if x.desistindo {
        return Some(
            column![
                text("Desistir da partida?").size(14).color(Color::WHITE),
                row![
                    botao_de_texto(
                        "Voltar",
                        PAINEL_FORTE,
                        Color::WHITE,
                        Some(XadrezMsg::PedeDesistir(false))
                    ),
                    botao_de_texto(
                        "Desistir",
                        tema::rgb(0xda373c),
                        Color::WHITE,
                        Some(XadrezMsg::Desiste)
                    ),
                ]
                .spacing(8),
            ]
            .spacing(8)
            .align_x(Alignment::Center)
            .into(),
        );
    }
    let meu = p.jogador(lado).map(|j| j.uid.as_str());
    if let Some(quem) = p.empate.as_deref()
        && Some(quem) != meu
    {
        return Some(
            column![
                text(format!("{} propôs empate", p.nome(1 - lado)))
                    .size(14)
                    .color(Color::WHITE),
                row![
                    botao_de_texto(
                        "Recusar",
                        PAINEL_FORTE,
                        Color::WHITE,
                        Some(XadrezMsg::Age(p.id.clone(), "recusar-empate"))
                    ),
                    botao_de_texto(
                        "Aceitar empate",
                        VERDE,
                        Color::WHITE,
                        Some(XadrezMsg::Age(p.id.clone(), "empate"))
                    ),
                ]
                .spacing(8),
            ]
            .spacing(8)
            .align_x(Alignment::Center)
            .into(),
        );
    }
    let com_icone = |icone, rotulo: &'static str, msg: Option<XadrezMsg>| {
        let cor = if msg.is_some() { Color::WHITE } else { APAGADO };
        button(
            container(
                row![
                    ico(icone, 16.0, cor),
                    crate::ui::uma_linha::uma_linha(rotulo)
                        .size(14)
                        .font(tema::media())
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .center_x(Length::Fill),
        )
        .width(Length::Fill)
        .padding([9, 6])
        .style(botao_do_jogo(PAINEL_FORTE, Color::WHITE))
        .on_press_maybe(msg.map(manda))
    };
    let mut linha = row![].spacing(8);
    if x.local.is_none() {
        linha = linha.push(if p.empate.is_some() {
            com_icone(icones::check(), "Proposto", None)
        } else {
            com_icone(
                icones::meio(),
                "Propor empate",
                Some(XadrezMsg::Age(p.id.clone(), "empate")),
            )
        });
    }
    linha = linha.push(com_icone(
        icones::bandeira(),
        "Desistir",
        Some(XadrezMsg::PedeDesistir(true)),
    ));
    Some(linha.into())
}

fn painel_lateral<'a>(
    x: &EstadoXadrez,
    p: &Partida,
    eu: Option<usize>,
    membros: &'a [Membro],
    altura: f32,
) -> Element<'a, Msg> {
    if x.revisao.is_some() {
        return super::analise::painel(x, p, membros, altura);
    }
    let (frase, cor) = situacao(x, p, eu);
    let detalhe = if let Some(l) = &x.local {
        format!("Nível {}", l.nivel.nome().to_lowercase())
    } else if eu.is_none() {
        format!("Assistindo · {}", p.ritmo())
    } else {
        p.ritmo()
    };
    let topo = column![
        text(frase).size(16).font(negrito()).color(cor),
        text(detalhe).size(13).color(APAGADO),
    ]
    .spacing(2)
    .padding([12, 14]);
    let mut baixo = column![botoes_de_navegar(x)].spacing(8).padding(10);
    if let Some(a) = acoes(x, p, eu) {
        baixo = baixo.push(a);
    }
    container(column![
        topo,
        container(lista_de_lances(x)).height(Length::Fill),
        container(baixo).style(caixa(tema::rgb(0x1b1c1f), 0.0)),
    ])
    .width(LATERAL)
    .height(altura)
    .clip(true)
    .style(caixa(PAINEL, tema::RAIO_GRANDE))
    .into()
}

/// The game over the stage.
pub fn tela_jogo<'a>(
    x: &'a EstadoXadrez,
    membros: &'a [Membro],
    meu_uid: Option<&'a str>,
) -> Element<'a, Msg> {
    let titulo = if x.local.is_some() {
        "Xadrez".to_string()
    } else {
        nome_da_partida(&x.id)
    };
    let topo = row![
        botao_da_barra(
            icones::voltar(),
            "Partidas",
            XadrezMsg::Vai(Lugar::Partidas)
        ),
        text(titulo).size(20).font(negrito()).color(Color::WHITE),
        space().width(Length::Fill),
        botao_da_barra(icones::vira(), "Virar o tabuleiro", XadrezMsg::Vira),
        botao_da_barra(
            icones::configuracoes(),
            "Tabuleiro e peças",
            XadrezMsg::Ajustes(true)
        ),
        botoes_de_janela(x.modo, true),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let miolo = responsive(move |tam| {
        let Some(p) = x.partida() else {
            return container(text("Abrindo a partida…").size(15).color(APAGADO))
                .center(Length::Fill)
                .into();
        };
        let eu = x.meu_lado(&p, meu_uid);
        let com_lateral = tam.width >= 720.0;
        // Without room on the side, the actions go in a line underneath.
        let (mut ao_lado, embaixo) = match (com_lateral, x.revisao.is_some(), p.fim.is_some()) {
            (true, ..) => (LATERAL + 20.0, 0.0),
            (_, true, _) => (0.0, super::analise::FAIXA + 6.0),
            (_, _, true) => (0.0, 98.0),
            _ => (0.0, 52.0),
        };
        let com_barra = matches!(x.revisao, Some(Revisando::Pronta { .. }));
        if com_barra {
            ao_lado += super::analise::LARGURA_DA_BARRA;
        }
        let livre = (tam.width - ao_lado - 32.0).min(tam.height - 2.0 * BARRA - embaixo - 16.0);
        // Whole squares: the lines between them stay sharp.
        let lado = ((livre / 8.0).floor() * 8.0).max(160.0);
        let treme = anim::progresso("xadrez-treme").map_or(0.0, |t| {
            (t * std::f32::consts::TAU * 3.0).sin() * 7.0 * (1.0 - t)
        });
        let mut tabuleiro = cena(x, &p, eu);
        let enfeites = super::analise::sobre_o_tabuleiro(x, &mut tabuleiro, lado);
        let mesa = fluido::desloca(
            stack![
                tabuleiro.desenha(lado).map(manda),
                enfeites.unwrap_or_else(|| space().into()),
                escolha_de_promocao(x, lado).unwrap_or_else(|| space().into()),
                cartao_do_fim(x, &p, eu, membros, lado).unwrap_or_else(|| space().into()),
            ],
            iced::Vector::new(treme, 0.0),
        );
        let (cima, baixo) = if x.virado { (0, 1) } else { (1, 0) };
        let mut col = column![
            barra_de_jogador(x, &p, cima, membros),
            mesa,
            barra_de_jogador(x, &p, baixo, membros),
        ]
        .width(lado);
        let embaixo = super::analise::faixa(x).or_else(|| acoes(x, &p, eu));
        if !com_lateral && let Some(a) = embaixo {
            col = col.push(container(a).padding(Padding::ZERO.top(6)));
        }
        let mut mesa = row![].align_y(Alignment::Center);
        if let Some(b) = super::analise::barra_de_avaliacao(x, lado) {
            // Aligned to the board, that is between the two players.
            mesa = mesa.push(
                container(b)
                    .width(super::analise::LARGURA_DA_BARRA)
                    .padding(Padding::ZERO.top(BARRA))
                    .height(lado + 2.0 * BARRA),
            );
        }
        let mut linha = row![mesa.push(col)].spacing(20).align_y(Alignment::Center);
        if com_lateral {
            linha = linha.push(painel_lateral(x, &p, eu, membros, lado + 2.0 * BARRA));
        }
        stack![
            container(linha).center(Length::Fill),
            wordle::confete(anim::progresso(FESTA)),
        ]
        .into()
    })
    .width(Length::Fill)
    .height(Length::Fill);
    let s = anim::progresso("xadrez-abre").unwrap_or(1.0);
    praca::cenario(
        column![
            container(topo).center_y(52).padding([0, 16]),
            fluido::cresce(miolo, 0.94 + 0.06 * (1.0 - (1.0 - s).powi(3)), (0.5, 0.5)),
        ],
        0.72,
    )
}

/// The card in the column on the left, with whose turn it is.
pub fn cartao_da_coluna<'a>(x: &EstadoXadrez, meu_uid: Option<&str>) -> Element<'a, Msg> {
    let c = tema::cores();
    let frase = x
        .partida()
        .map_or_else(String::new, |p| situacao(x, &p, x.meu_lado(&p, meu_uid)).0);
    let minimizado = x.modo == Modo::Minimizado;
    container(
        row![
            button(
                row![
                    ico(icones::cavalo(), 20.0, c.texto),
                    column![
                        text("Xadrez").size(14).font(negrito()),
                        text(frase).size(12).style(crate::fraco),
                    ]
                    .spacing(1),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 8])
            .style(tema::item_de_lista)
            .on_press(manda(XadrezMsg::Modo(if minimizado {
                Modo::Normal
            } else {
                Modo::Minimizado
            }))),
            button(ico(icones::sair(), 16.0, c.perigo_texto()))
                .padding(8)
                .style(tema::botao_icone(false, true))
                .on_press(manda(XadrezMsg::Fecha)),
        ]
        .align_y(Alignment::Center),
    )
    .padding(4)
    .style(caixa(c.palco, tema::RAIO))
    .into()
}

// --- The card in the chat ------------------------------------------------------------------

fn logo<'a>(lado: f32) -> Element<'a, Msg> {
    container(
        iced::widget::svg(tabuleiro::peca(Lado::White, Piece::Knight))
            .width(lado * 0.8)
            .height(lado * 0.8),
    )
    .center(lado)
    .style(caixa(tema::rgb(0x5865f2), lado / 2.0))
    .into()
}

/// The message of the app: the game as it is right now, for everybody.
pub fn mensagem_app<'a>(
    m: &'a Mensagem,
    membros: &'a [Membro],
    meu_uid: Option<&str>,
    aberta: Option<&str>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let topo = row![
        text("Xadrez")
            .size(16)
            .font(tema::media())
            .color(tema::texto_forte()),
        container(text("APP").size(11).font(tema::media()).color(Color::WHITE))
            .padding([1, 5])
            .style(caixa(c.destaque, 4.0)),
        texto_sel::texto_sel(conversa::quando(m.ts), 12.0, tema::texto_apagado()),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let cartao = m
        .extra
        .xadrez
        .as_deref()
        .and_then(busca)
        .map(|p| cartao_da_partida(&p, membros, meu_uid, aberta == Some(&p.id)))
        .unwrap_or_else(|| {
            text("Esta partida não está mais guardada.")
                .size(14)
                .style(crate::fraco)
                .into()
        });
    row![logo(40.0), column![topo, cartao].spacing(6)]
        .spacing(16)
        .into()
}

/// A game with its board as it is now: in the chat and among the games.
pub(super) fn cartao_da_partida<'a>(
    p: &Partida,
    membros: &'a [Membro],
    meu_uid: Option<&str>,
    aberta: bool,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let eu = p.lado_de(meu_uid);
    let mut tab = PARTIDAS
        .read()
        .ok()
        .and_then(|t| t.get(&p.id).map(|g| g.fim_do_jogo.clone()))
        .unwrap_or_else(|| Tabuleiro::parado(&cozy_chess::Board::default(), false, None));
    // Whoever accepts the invitation sees the side they will have.
    let falta = (0..2).find(|l| p.jogador(*l).is_none());
    tab.virado = eu.or(falta) == Some(1);
    let (cima, baixo) = if tab.virado { (0, 1) } else { (1, 0) };
    let fundo = c.elevado;
    let linha = |l: usize| {
        let j = p.jogador(l);
        let venceu = p.fim.as_ref().and_then(|f| f.vencedor) == Some(l);
        let vez = p.jogando() && p.vez() == l;
        let mut r = row![
            foto(j, membros, 24.0, fundo),
            container(
                crate::ui::uma_linha::uma_linha(
                    j.map_or("Vaga aberta".to_string(), |j| j.nome.clone())
                )
                .size(14)
                .font(tema::media())
                .color(if j.is_some() { c.texto } else { c.texto_fraco }),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if venceu {
            r = r.push(ico(icones::coroa(), 15.0, c.alerta));
        } else if let Some(t) = p.tempo.filter(|_| p.jogando()) {
            r = r.push(
                text(relogio(t[l]))
                    .size(13)
                    .font(tema::media())
                    .color(if vez { c.texto } else { c.texto_fraco }),
            );
        } else if vez {
            r = r.push(container(space().width(8).height(8)).style(caixa(VERDE, 4.0)));
        }
        r
    };
    let frase = if let Some(f) = &p.fim {
        frase_do_fim(p, f, eu)
    } else if let Some(l) = falta {
        let quem = p.nome(1 - l);
        if eu.is_some() {
            "Esperando alguém aceitar".to_string()
        } else {
            format!("{quem} quer jogar")
        }
    } else if eu == Some(p.vez()) {
        "Sua vez".to_string()
    } else {
        format!("Vez de {}", p.nome(p.vez()))
    };
    let acao: Option<(&str, bool, XadrezMsg)> = if p.cancelada() {
        None
    } else if falta.is_some() {
        Some(if eu.is_some() {
            (
                "Cancelar convite",
                false,
                XadrezMsg::Age(p.id.clone(), "cancelar"),
            )
        } else {
            (
                "Aceitar e jogar",
                true,
                XadrezMsg::Age(p.id.clone(), "entrar"),
            )
        })
    } else if aberta {
        None
    } else {
        Some((
            match (p.fim.is_some(), eu.is_some()) {
                (true, _) => "Ver partida",
                (_, true) => "Voltar ao jogo",
                _ => "Assistir",
            },
            p.fim.is_none() && eu.is_some(),
            XadrezMsg::Abre(p.id.clone()),
        ))
    };
    let mut lado = column![
        text(nome_da_partida(&p.id)).size(15).font(negrito()),
        text(frase).size(13),
        text(p.ritmo()).size(12).style(crate::fraco),
        space().height(3),
        linha(cima),
        linha(baixo),
        space().height(Length::Fill),
    ]
    .spacing(3)
    .width(Length::Fill)
    .height(176);
    if let Some((rotulo, forte, msg)) = acao {
        lado = lado.push(
            button(container(text(rotulo).size(14).font(tema::media())).center_x(Length::Fill))
                .width(Length::Fill)
                .padding([8, 12])
                .style(move |t: &iced::Theme, st| {
                    if forte {
                        tema::botao_sucesso(t, st)
                    } else {
                        tema::botao_secundario(t, st)
                    }
                })
                .on_press(manda(msg)),
        );
    }
    // Clicking the board opens the game too.
    let figura = tab.desenha(176.0).map(manda);
    let figura: Element<'a, Msg> = if falta.is_none() && !p.cancelada() {
        mouse_area(figura)
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(manda(XadrezMsg::Abre(p.id.clone())))
            .into()
    } else {
        figura
    };
    container(row![figura, lado].spacing(16))
        .width(Length::Fill)
        .max_width(432)
        .padding(12)
        .style(caixa(fundo, tema::RAIO_GRANDE))
        .into()
}
