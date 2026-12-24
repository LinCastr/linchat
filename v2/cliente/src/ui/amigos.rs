//! Módulo de interface da lista e gerenciamento de amigos (S8).

use crate::ui::fluido::{button, scrollable};
use crate::ui::uma_linha::uma_linha;
use iced::widget::{Column, column, container, row, space, svg, text, text_input};
use iced::{Alignment, Background, Color, Element, Length};

use crate::api::{Atividade, CartaoPerfil, RespostaAmigos};
use crate::ui::efeitos::vazio;
use crate::{Msg, fraco, icones, negrito, tema};

pub const CAMPO_ADICIONAR: &str = "adicionar-amigo";

/// Sub-aba ativa dentro do painel de amigos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubAbaAmigos {
    #[default]
    Disponiveis,
    Todos,
    Pendentes,
    Adicionar,
}

/// Estado da tela/painel de amigos.
#[derive(Debug, Clone, Default)]
pub struct EstadoAmigos {
    pub sub_aba: SubAbaAmigos,
    pub input_usuario: String,
    pub enviando_pedido: bool,
    pub erro: Option<String>,
    pub sucesso: Option<String>,
    pub busca: String,
}

/// Formata a descrição da atividade atual de um usuário (jogo ou música).
pub fn formata_atividade(atividade: Option<&Atividade>, em_chamada: bool) -> Option<String> {
    if let Some(atv) = atividade {
        if let Some(jogo) = &atv.jogo {
            let origem_str = match jogo.origem.as_deref() {
                Some("steam") => " (Steam)",
                Some("wine") => " (Wine)",
                _ => "",
            };
            return Some(format!("Jogando {}{origem_str}", jogo.nome));
        }
        if let Some(musica) = &atv.musica {
            let artista = musica.artista.as_deref().unwrap_or("");
            if !artista.is_empty() {
                return Some(format!("Ouvindo {} — {}", musica.titulo, artista));
            }
            return Some(format!("Ouvindo {}", musica.titulo));
        }
    }
    if em_chamada {
        return Some("Em chamada".to_string());
    }
    None
}

/// Filtra a lista de amigos com base na sub-aba.
pub fn filtra_amigos(lista: &[CartaoPerfil], sub_aba: SubAbaAmigos) -> Vec<&CartaoPerfil> {
    match sub_aba {
        SubAbaAmigos::Disponiveis => lista
            .iter()
            .filter(|a| a.status.as_deref().unwrap_or("offline") != "offline")
            .collect(),
        SubAbaAmigos::Todos => lista.iter().collect(),
        _ => Vec::new(),
    }
}

/// Photo, name and a line below it: who this row is about. An empty `sub`
/// means the person is in a call.
fn pessoa<'a>(p: &'a CartaoPerfil, status: Option<&'a str>, sub: String) -> Element<'a, Msg> {
    let c = tema::cores();
    let escolha = crate::cosmeticos::de(&p.uid);
    row![
        crate::ui::avatar::avatar(p.avatar.as_deref(), &p.uid, &p.name, 32.0, status, c.fundo),
        column![
            crate::ui::nome::nome(&p.name, escolha.nome.as_ref(), 16.0, c.texto, negrito()),
            if sub.is_empty() {
                crate::ui::status::em_uma_chamada("Em uma chamada", 14.0)
            } else {
                crate::ui::uma_linha::uma_linha(sub)
                    .size(14)
                    .style(fraco)
                    .into()
            },
        ]
        .spacing(0),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

/// A row of any of the lists: opens the profile, menu on the right button, and
/// glides when the list changes.
fn linha<'a>(
    p: &'a CartaoPerfil,
    quem: Element<'a, Msg>,
    acoes: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let botao = button(
        row![container(quem).width(Length::Fill).clip(true), acoes]
            .spacing(12)
            .height(Length::Fill)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(61)
    .padding([0, 8])
    .style(tema::item_de_lista)
    .on_press(Msg::AbrePerfilUsuario(p.usuario.clone()));
    let area = iced::widget::mouse_area(botao).on_right_press(menu(p));
    crate::ui::fluido::viaja(
        format!("amigo-{}", p.uid),
        column![container(crate::linha_horizontal()).padding([0, 8]), area],
    )
}

/// Round button at the end of a row. `cor` paints it when the mouse is over.
fn redondo<'a>(icone: svg::Handle, dica: &'static str, cor: Color, msg: Msg) -> Element<'a, Msg> {
    let c = tema::cores();
    crate::ui::efeitos::com_dica(
        button(
            container(
                svg(icone)
                    .width(18)
                    .height(18)
                    .style(move |_, _| svg::Style {
                        color: Some(c.texto_medio),
                    }),
            )
            .center(36),
        )
        .padding(0)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(match st {
                button::Status::Active | button::Status::Disabled => c.elevado,
                button::Status::Hovered => tema::veu_sobre(c.elevado, cor, 0.35),
                button::Status::Pressed => tema::veu_sobre(c.elevado, cor, 0.55),
            })),
            border: iced::border::rounded(18),
            ..Default::default()
        })
        .on_press(msg),
        dica,
        iced::widget::tooltip::Position::Top,
    )
}

fn titulo<'a>(rotulo: String) -> Element<'a, Msg> {
    container(text(rotulo).size(14).font(tema::media()))
        .padding(iced::Padding {
            left: 8.0,
            bottom: 16.0,
            ..Default::default()
        })
        .into()
}

/// Renderiza o painel completo de amigos na tela principal.
pub fn painel_amigos<'a>(
    dados: Option<&'a RespostaAmigos>,
    estado: &'a EstadoAmigos,
    carregando: bool,
    largura_janela: f32,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let amigos = dados.map(|d| d.amigos.as_slice()).unwrap_or(&[]);
    let recebidos = dados.map(|d| d.recebidos.as_slice()).unwrap_or(&[]);
    let enviados = dados.map(|d| d.enviados.as_slice()).unwrap_or(&[]);

    let aba = |sub: SubAbaAmigos, rotulo: &'static str| {
        let ativa = estado.sub_aba == sub;
        let adiciona = sub == SubAbaAmigos::Adicionar;
        let mut dentro = row![uma_linha(rotulo).size(15).font(negrito())]
            .spacing(6)
            .align_y(Alignment::Center);
        if sub == SubAbaAmigos::Pendentes && !recebidos.is_empty() {
            dentro = dentro.push(crate::ui::efeitos::selo(recebidos.len()));
        }
        let botao = button(dentro)
            .padding([5, 12])
            .style(move |t, s| match (adiciona, ativa) {
                (true, false) => tema::botao_primario(t, s),
                (true, true) => button::Style {
                    background: Some(Background::Color(tema::mistura(c.fundo, c.destaque, 0.2))),
                    text_color: tema::cor_link(),
                    border: iced::border::rounded(tema::RAIO),
                    ..Default::default()
                },
                _ => tema::aba_solta(ativa)(t, s),
            })
            .on_press(Msg::TrocaSubAbaAmigos(sub));
        crate::ui::efeitos::com_marca("aba-amigos", ativa && !adiciona, botao)
    };
    let barra = row![
        crate::ui::efeitos::ico(icones::amigos(), 22.0, c.texto_fraco),
        text("Amigos").size(16).font(negrito()),
        text("•").size(16).style(fraco),
        aba(SubAbaAmigos::Disponiveis, "Disponível"),
        aba(SubAbaAmigos::Todos, "Todos"),
    ]
    .extend(
        (!recebidos.is_empty()
            || !enviados.is_empty()
            || estado.sub_aba == SubAbaAmigos::Pendentes)
            .then(|| aba(SubAbaAmigos::Pendentes, "Pendentes")),
    )
    .push(aba(SubAbaAmigos::Adicionar, "Adicionar amigo"))
    .spacing(10)
    .align_y(Alignment::Center);

    let conteudo: Element<'a, Msg> = match estado.sub_aba {
        SubAbaAmigos::Adicionar => adicionar(estado),
        SubAbaAmigos::Pendentes if recebidos.is_empty() && enviados.is_empty() => {
            vazio(icones::amigos(), "Nenhum pedido de amizade pendente.", None)
        }
        SubAbaAmigos::Pendentes => {
            let mut col = column![];
            if !recebidos.is_empty() {
                col = col.push(titulo(format!("Recebidos — {}", recebidos.len())));
            }
            for p in recebidos {
                let responde = |aceita| Msg::RespondePedidoAmigo {
                    uid: p.uid.clone(),
                    aceita,
                };
                col = col.push(linha(
                    p,
                    pessoa(p, None, p.usuario.clone()),
                    row![
                        redondo(icones::check(), "Aceitar", c.sucesso, responde(true)),
                        redondo(icones::fechar(), "Recusar", c.perigo, responde(false)),
                    ]
                    .spacing(10)
                    .into(),
                ));
            }
            if !enviados.is_empty() {
                col = col.push(space().height(if recebidos.is_empty() { 0 } else { 24 }));
                col = col.push(titulo(format!("Enviados — {}", enviados.len())));
            }
            for p in enviados {
                col = col.push(linha(
                    p,
                    pessoa(p, None, p.usuario.clone()),
                    redondo(
                        icones::fechar(),
                        "Cancelar pedido",
                        c.perigo,
                        Msg::RemoveAmigo(p.uid.clone()),
                    ),
                ));
            }
            rola(col)
        }
        SubAbaAmigos::Disponiveis | SubAbaAmigos::Todos if carregando && dados.is_none() => {
            container(crate::ui::fluido::pontinhos(8.0, c.texto_fraco))
                .center_x(Length::Fill)
                .padding([72, 16])
                .into()
        }
        SubAbaAmigos::Disponiveis | SubAbaAmigos::Todos => {
            let busca = crate::ui::loja::normaliza(estado.busca.trim());
            let lista: Vec<&CartaoPerfil> = filtra_amigos(amigos, estado.sub_aba)
                .into_iter()
                .filter(|a| {
                    crate::ui::loja::normaliza(&a.name).contains(&busca)
                        || a.usuario.contains(&busca)
                })
                .collect();
            let online = estado.sub_aba == SubAbaAmigos::Disponiveis;
            if amigos.is_empty() {
                vazio(
                    icones::amigos(),
                    "Você ainda não adicionou ninguém.",
                    Some((
                        "Adicionar amigo",
                        Msg::TrocaSubAbaAmigos(SubAbaAmigos::Adicionar),
                    )),
                )
            } else {
                let campo = crate::ui::efeitos::campo_de_busca(
                    "busca-amigos",
                    "Buscar",
                    &estado.busca,
                    Msg::BuscaAmigos,
                    None,
                );
                let mut col = column![
                    campo,
                    space().height(24),
                    titulo(format!(
                        "{} — {}",
                        if online {
                            "Disponível"
                        } else {
                            "Todos os amigos"
                        },
                        lista.len()
                    )),
                ];
                if lista.is_empty() {
                    col = col.push(vazio(
                        icones::busca(),
                        if busca.is_empty() {
                            "Ninguém disponível agora."
                        } else {
                            "Ninguém com esse nome."
                        },
                        None,
                    ));
                }
                for a in lista {
                    col = col.push(amigo(a));
                }
                rola(col)
            }
        }
    };

    let mut corpo = row![
        container(crate::ui::efeitos::troca("amigos", conteudo))
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true),
    ]
    .height(Length::Fill);
    // Like Discord: a narrow window keeps the list and drops this column.
    if largura_janela - crate::ui::coluna::LARGURA - ATIVO_AGORA >= 380.0 {
        corpo = corpo
            .push(crate::linha_vertical())
            .push(coluna_ativo_agora(amigos));
    }
    // A barra de abas atravessa a tela toda (por cima de "Ativo agora"), com a
    // mesma altura e a mesma linha da barra de cima da conversa.
    column![
        container(barra)
            .padding([0, 24])
            .height(52)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        crate::linha_horizontal(),
        corpo,
    ]
    .into()
}

fn rola<'a>(col: Column<'a, Msg>) -> Element<'a, Msg> {
    scrollable(container(col).padding(iced::Padding::from([12, 16])))
        .height(Length::Fill)
        .style(tema::rolagem)
        .into()
}

fn adicionar<'a>(estado: &'a EstadoAmigos) -> Element<'a, Msg> {
    let c = tema::cores();
    let pode = (!estado.enviando_pedido && !estado.input_usuario.trim().is_empty())
        .then_some(Msg::EnviaPedidoAmigo);
    let resultado = match (&estado.erro, &estado.sucesso) {
        (Some(e), _) => Some(text(e).size(13).color(c.perigo_texto())),
        (_, Some(s)) => Some(text(s).size(13).color(c.sucesso_forte)),
        _ => None,
    };
    let caixa = container(
        row![
            text_input("Insira um nome de usuário", &estado.input_usuario)
                .id(CAMPO_ADICIONAR)
                .on_input(Msg::InputUsuarioAmigo)
                .on_submit_maybe(pode.clone())
                .padding(iced::Padding::ZERO.right(12))
                .size(16)
                .style(tema::campo_mensagem)
                .width(Length::Fill),
            button(
                text(if estado.enviando_pedido {
                    "Enviando…"
                } else {
                    "Enviar pedido de amizade"
                })
                .size(14)
                .font(tema::media())
            )
            .padding([7, 12])
            .style(tema::botao_primario)
            .on_press_maybe(pode),
        ]
        .align_y(Alignment::Center),
    )
    .padding(12)
    .style(move |_| container::Style {
        background: Some(Background::Color(tema::mistura(c.fundo, c.lateral, 0.4))),
        border: iced::border::rounded(tema::RAIO_GRANDE)
            .color(c.borda)
            .width(1),
        ..Default::default()
    });
    container(
        column![
            text("Adicionar amigo").size(20).font(negrito()),
            text("Você pode adicionar amigos com o nome de usuário deles no Linchat.").size(16),
            space().height(2),
            caixa,
        ]
        .extend(resultado.map(Into::into))
        .spacing(8),
    )
    .padding([20, 30])
    .into()
}

/// Friends doing something, those in the same game together.
fn grupos_ativos(amigos: &[CartaoPerfil]) -> Vec<Vec<&CartaoPerfil>> {
    let jogo = |a: &CartaoPerfil| Some(a.atividade.as_ref()?.jogo.as_ref()?.nome.clone());
    let mut grupos: Vec<Vec<&CartaoPerfil>> = Vec::new();
    for a in amigos {
        if a.atividade.is_none() && !a.em_chamada {
            continue;
        }
        let junto =
            jogo(a).and_then(|j| grupos.iter_mut().find(|g| jogo(g[0]).as_ref() == Some(&j)));
        match junto {
            Some(g) => g.push(a),
            None => grupos.push(vec![a]),
        }
    }
    grupos
}

/// "Raul", "Raul e Leo", "Raul, Leo e 1 outro".
fn nomes(g: &[&CartaoPerfil]) -> String {
    match g {
        [a] => a.name.clone(),
        [a, b] => format!("{} e {}", a.name, b.name),
        [a, b, resto @ ..] => {
            let s = if resto.len() > 1 { "s" } else { "" };
            format!("{}, {} e {} outro{s}", a.name, b.name, resto.len())
        }
        [] => String::new(),
    }
}

fn cartao_ativo<'a>(g: &[&'a CartaoPerfil]) -> Element<'a, Msg> {
    use crate::ui::efeitos::ico;
    let c = tema::cores();
    let a = g[0];
    let atividade = a.atividade.as_ref();
    let jogo = atividade.and_then(|x| x.jogo.as_ref());
    let musica = atividade.and_then(|x| x.musica.as_ref());
    let figura = |url: Option<String>, reserva: svg::Handle, tam: f32| -> Element<'a, Msg> {
        match url.and_then(|u| crate::avatar::handle_exibicao(&u)) {
            Some(h) => iced::widget::image(h)
                .width(tam)
                .height(tam)
                .content_fit(iced::ContentFit::Cover)
                .border_radius(tam / 8.0)
                .into(),
            None => container(ico(reserva, tam * 0.75, c.texto_medio))
                .center(tam)
                .into(),
        }
    };
    let duas = |cima: Element<'a, Msg>, baixo: Element<'a, Msg>| {
        container(column![cima, baixo])
            .width(Length::Fill)
            .clip(true)
    };
    let linha = |t: String, tam: f32| crate::ui::uma_linha::uma_linha(t).size(tam);
    let capa = |tam| {
        let url = jogo.and_then(|j| j.capa).map(crate::api::capa_url);
        figura(url, icones::jogos(), tam)
    };
    let (sub, canto): (Element<'a, Msg>, Option<Element<'a, Msg>>) = if let Some(j) = jogo {
        let tempo = j.desde.map(crate::ui::painel::tempo_de_jogo);
        let sub = tempo.map_or_else(|| j.nome.clone(), |t| format!("{} – {t}", j.nome));
        (linha(sub, 14.0).style(fraco).into(), Some(capa(24.0)))
    } else if musica.is_some() {
        (
            linha("Ouvindo música".into(), 14.0).style(fraco).into(),
            Some(ico(icones::musica(), 24.0, c.sucesso_forte)),
        )
    } else {
        (
            crate::ui::status::em_uma_chamada("Em uma chamada", 14.0),
            None,
        )
    };
    let corpo = if let Some(j) = jogo {
        let mut fotos = row![].spacing(2);
        for p in g.iter().take(4) {
            fotos = fotos.push(crate::ui::avatar::avatar(
                p.avatar.as_deref(),
                &p.uid,
                &p.name,
                24.0,
                None,
                c.fundo,
            ));
        }
        let quantos = match g.len() {
            1 => "1 pessoa".to_string(),
            n => format!("{n} pessoas"),
        };
        Some(row![
            capa(32.0),
            duas(
                linha(j.nome.clone(), 14.0).font(negrito()).into(),
                linha(quantos, 12.0).style(fraco).into()
            ),
            fotos
        ])
    } else {
        musica.map(|m| {
            row![
                figura(m.arte.clone(), icones::musica(), 32.0),
                duas(
                    linha(m.titulo.clone(), 14.0).font(negrito()).into(),
                    linha(m.artista.clone().unwrap_or_default(), 12.0)
                        .style(fraco)
                        .into()
                ),
            ]
        })
    };
    let faixa = |conteudo: iced::widget::Row<'a, Msg>, altura: f32| {
        container(conteudo.spacing(12).align_y(Alignment::Center))
            .padding([0, 16])
            .height(altura)
            .align_y(Alignment::Center)
    };
    let (raio, sozinho) = (tema::RAIO_GRANDE, corpo.is_none());
    let topo = faixa(
        row![
            crate::ui::avatar::avatar(
                a.avatar.as_deref(),
                &a.uid,
                &a.name,
                32.0,
                a.status.as_deref(),
                c.elevado,
            ),
            duas(linha(nomes(g), 16.0).font(negrito()).into(), sub),
        ]
        .extend(canto),
        67.0,
    )
    .style(move |_| container::Style {
        background: Some(Background::Color(tema::mistura(c.elevado, c.forte, 0.35))),
        border: iced::Border {
            radius: if sozinho {
                raio.into()
            } else {
                iced::border::top(raio)
            },
            ..Default::default()
        },
        ..Default::default()
    });
    let cartao = button(column![topo].extend(corpo.map(|x| faixa(x, 67.0).into())))
        .width(Length::Fill)
        .padding(1)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(match st {
                button::Status::Active | button::Status::Disabled => {
                    tema::mistura(c.fundo, c.elevado, 0.6)
                }
                _ => c.elevado,
            })),
            text_color: c.texto,
            border: iced::border::rounded(raio).color(c.borda).width(1),
            ..Default::default()
        })
        .on_press(Msg::AbrePerfilUsuario(a.usuario.clone()));
    crate::ui::fluido::viaja(
        format!("ativo-{}", a.uid),
        iced::widget::mouse_area(cartao).on_right_press(menu(a)),
    )
}

const ATIVO_AGORA: f32 = 420.0;

/// A coluna "Ativo agora": amigos em chamada ou fazendo alguma coisa.
fn coluna_ativo_agora<'a>(amigos: &'a [CartaoPerfil]) -> Element<'a, Msg> {
    let mut col = Column::new()
        .spacing(12)
        .padding(16)
        .push(text("Ativo agora").size(20).font(negrito()));
    let grupos = grupos_ativos(amigos);
    if grupos.is_empty() {
        col = col.push(
            container(
                column![
                    text("Está tudo quieto por aqui…").size(16).font(negrito()),
                    text("Quando um amigo entrar numa chamada ou abrir um jogo, aparece aqui.")
                        .size(14)
                        .align_x(Alignment::Center)
                        .style(fraco),
                ]
                .spacing(6)
                .align_x(Alignment::Center),
            )
            .padding([16, 8]),
        );
    }
    for g in &grupos {
        col = col.push(cartao_ativo(g));
    }
    container(scrollable(col).style(tema::rolagem))
        .width(ATIVO_AGORA)
        .height(Length::Fill)
        .into()
}

fn menu(a: &CartaoPerfil) -> Msg {
    Msg::AbreMenuPessoa {
        uid: a.uid.clone(),
        usuario: Some(a.usuario.clone()),
        nome: a.name.clone(),
    }
}

/// Renderiza a linha de um amigo na lista de amigos.
fn amigo<'a>(a: &'a CartaoPerfil) -> Element<'a, Msg> {
    let status = a.status.as_deref().unwrap_or("offline");
    let custom = a
        .status_custom
        .as_ref()
        .filter(|s| !s.vencido() && !s.texto.is_empty());
    let sub = formata_atividade(a.atividade.as_ref(), false)
        .or_else(|| a.em_chamada.then(String::new))
        .or_else(|| custom.map(|s| s.texto.clone()))
        .unwrap_or_else(|| crate::ui::status::rotulo_status(status).to_string());
    let botao = |icone, dica, msg| {
        crate::ui::efeitos::com_dica(
            button(crate::ui::efeitos::ico(
                icone,
                20.0,
                tema::cores().texto_medio,
            ))
            .padding(8)
            .style(tema::botao_icone(false, false))
            .on_press(msg),
            dica,
            iced::widget::tooltip::Position::Top,
        )
    };
    let conversa = Msg::AbreDm {
        uid: a.uid.clone(),
        nome: a.name.clone(),
        ligar: false,
    };
    let acoes = row![
        botao(icones::balao(), "Mensagem", conversa),
        botao(icones::tres_pontos(), "Mais", menu(a)),
    ]
    .spacing(10);
    linha(a, pessoa(a, Some(status), sub), acoes.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::JogoAtividade;

    #[test]
    fn testa_formata_atividade_jogo() {
        let atv = Atividade {
            jogo: Some(JogoAtividade {
                nome: "Half-Life 2".to_string(),
                origem: Some("steam".to_string()),
                desde: None,
                capa: None,
            }),
            musica: None,
        };
        let texto = formata_atividade(Some(&atv), false);
        assert_eq!(texto.as_deref(), Some("Jogando Half-Life 2 (Steam)"));
    }

    #[test]
    fn testa_filtra_amigos_disponiveis() {
        let a1 = CartaoPerfil {
            uid: "local:1".into(),
            usuario: "u1".into(),
            name: "U1".into(),
            avatar: None,
            bio: None,
            cor: None,
            banner: None,
            banner_url: None,
            status: Some("online".into()),
            em_chamada: false,
            atividade: None,
            status_custom: None,
        };
        let mut a2 = a1.clone();
        a2.uid = "local:2".into();
        a2.status = Some("offline".into());

        let jogando = |nome: &str| {
            let mut a = a1.clone();
            a.atividade = Some(Atividade {
                jogo: Some(JogoAtividade {
                    nome: nome.into(),
                    origem: None,
                    desde: None,
                    capa: None,
                }),
                musica: None,
            });
            a
        };
        let ativos = [jogando("A"), a1.clone(), jogando("B"), jogando("A")];
        let grupos = grupos_ativos(&ativos);
        assert_eq!(grupos.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(nomes(&grupos[0]), "U1 e U1");

        let lista = vec![a1, a2];
        let disponiveis = filtra_amigos(&lista, SubAbaAmigos::Disponiveis);
        assert_eq!(disponiveis.len(), 1);
        assert_eq!(disponiveis[0].uid, "local:1");

        let todos = filtra_amigos(&lista, SubAbaAmigos::Todos);
        assert_eq!(todos.len(), 2);
    }
}
