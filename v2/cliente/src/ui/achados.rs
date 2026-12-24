//! Messages shown outside the conversation: the pinned ones, what a search
//! found and the one about to be pinned. Also the popup under the search field.

use std::collections::HashMap;

use iced::widget::{Column, column, container, image, mouse_area, row, space, span, svg, text};
use iced::{Alignment, Border, Color, Element, Length, Padding};

use crate::avisos::Membro;
use crate::estado::PainelFlutuante;
use crate::sala::Mensagem;
use crate::ui::chat::SegmentoTexto;
use crate::ui::fluido::{button, scrollable};
use crate::ui::historico::{Achadas, HistoricoMsg};
use crate::{Msg, fraco, icones, negrito, tema, ui};

/// Width of the panel with the results of a search.
pub const LARGURA: f32 = 418.0;
/// What a message needs from the conversation to be drawn.
#[derive(Clone, Copy)]
pub struct Contexto<'a> {
    pub membros: &'a [Membro],
    pub imagens: &'a HashMap<String, image::Handle>,
}

/// Splits the text where it contains `termo`, ignoring case.
fn realca<'a>(texto: &'a str, termo: &str) -> Vec<(bool, &'a str)> {
    let alvo: Vec<char> = termo.to_lowercase().chars().collect();
    // How many bytes of `resto` match the term, if it starts with it.
    let casa = |resto: &str| {
        let mut falta = alvo.as_slice();
        for (i, c) in resto.char_indices() {
            for m in c.to_lowercase() {
                falta = falta.strip_prefix(&[m])?;
            }
            if falta.is_empty() {
                return Some(i + c.len_utf8());
            }
        }
        None
    };
    let (mut partes, mut inicio, mut i) = (Vec::new(), 0, 0);
    while !alvo.is_empty() && i < texto.len() {
        if let Some(n) = casa(&texto[i..]) {
            if i > inicio {
                partes.push((false, &texto[inicio..i]));
            }
            partes.push((true, &texto[i..i + n]));
            i += n;
            inicio = i;
        } else {
            i += texto[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    if inicio < texto.len() {
        partes.push((false, &texto[inicio..]));
    }
    partes
}

/// The part of a search that is text, without the filters (`de:`, `tem:`...).
fn sem_filtros(termo: &str) -> String {
    termo
        .split_whitespace()
        .filter(|p| !eh_filtro(p))
        .collect::<Vec<_>>()
        .join(" ")
}

fn eh_filtro(palavra: &str) -> bool {
    ["de:", "tem:", "menciona:"]
        .iter()
        .any(|f| palavra.starts_with(f))
}

fn corpo<'a>(texto: &str, termo: &str) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut spans: Vec<iced::widget::text::Span<'a, Msg>> = Vec::new();
    let texto = ui::marcacao::limpa(texto);
    for s in ui::chat::separa_links(&texto) {
        let (t, link) = match s {
            SegmentoTexto::Texto(t) => (t, false),
            SegmentoTexto::Link(l) => (l, true),
        };
        for (achado, pedaco) in realca(t, termo) {
            for (emoji, pedaco) in tema::trechos_de_emoji(pedaco) {
                let mut sp = span(pedaco.to_string());
                if emoji {
                    sp = sp.font(tema::FONTE_EMOJI);
                }
                if link {
                    sp = sp
                        .color(tema::cor_link())
                        .link(Msg::AbreLink(t.to_string()));
                }
                if achado {
                    sp = sp.background(tema::mistura(c.fundo, c.alerta, 0.32));
                }
                spans.push(sp);
            }
        }
    }
    iced::widget::rich_text(spans)
        .size(tema::TEXTO_CHAT)
        .width(Length::Fill)
        .wrapping(text::Wrapping::WordOrGlyph)
        .on_link_click(|m| m)
        .into()
}

/// A message as it looks in the chat, without anything to click but its links.
pub fn mensagem<'a>(m: &'a Mensagem, ctx: Contexto<'a>, termo: &str) -> Element<'a, Msg> {
    let foto = m
        .uid
        .as_ref()
        .and_then(|u| ctx.membros.iter().find(|x| &x.uid == u))
        .and_then(|x| x.avatar.as_deref());
    let app = match m.extra.app.as_deref() {
        Some("wordle") => Some("Jogo de Wordle".to_string()),
        Some("xadrez") => Some("Partida de xadrez".to_string()),
        _ => None,
    };
    let outra = app.or_else(|| {
        m.enquete
            .as_ref()
            .map(|e| format!("Enquete: {}", e.pergunta))
    });
    let mut col = column![
        row![
            ui::nome::nome_de(
                m.uid.as_deref().unwrap_or(""),
                &m.autor,
                16.0,
                tema::texto_forte(),
                tema::media(),
            ),
            text(ui::conversa::quando(m.ts))
                .size(12)
                .color(tema::texto_apagado()),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    ]
    .spacing(2)
    .width(Length::Fill);
    if let Some(t) = outra {
        col = col.push(text(t).size(tema::TEXTO_CHAT));
    } else if !m.texto.is_empty() {
        col = col.push(corpo(&m.texto, termo));
    }
    if let Some(a) = &m.extra.arquivo {
        col = col.push(crate::sala_view::card_de_arquivo(a));
    }
    if let Some(h) = ctx.imagens.get(&m.id) {
        col = col.push(
            container(
                image(h.clone())
                    .content_fit(iced::ContentFit::ScaleDown)
                    .border_radius(tema::RAIO),
            )
            .max_width(320)
            .max_height(220)
            .padding(Padding::ZERO.top(4)),
        );
    }
    row![
        ui::avatar::avatar(
            foto,
            m.uid.as_deref().unwrap_or(&m.autor),
            &m.autor,
            40.0,
            None,
            tema::cores().fundo,
        ),
        col,
    ]
    .spacing(16)
    .into()
}

/// A message in its own card. With the mouse over it, `acoes` show on the corner.
fn cartao<'a>(
    chave: String,
    conteudo: Element<'a, Msg>,
    fundo: Color,
    clique: Option<Msg>,
    acoes: Option<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let t = crate::anim::t(&chave);
    let caixa = container(conteudo)
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_| {
            let c = tema::cores();
            container::Style {
                background: Some(tema::mistura(fundo, c.texto, 0.04 * t).into()),
                border: Border {
                    color: tema::mistura(fundo, c.texto, 0.08),
                    width: 1.0,
                    radius: tema::RAIO.into(),
                },
                ..Default::default()
            }
        });
    // Always two layers: changing the tree on hover would drop its state.
    let acoes = acoes
        .filter(|_| crate::anim::dentro(&chave))
        .unwrap_or_else(|| space().into());
    let camadas = iced::widget::stack![
        caixa,
        container(acoes)
            .width(Length::Fill)
            .align_x(Alignment::End)
            .padding(8),
    ];
    let mut area = mouse_area(ui::efeitos::com_hover(&chave, camadas));
    if let Some(msg) = clique {
        area = area
            .on_press(msg)
            .interaction(iced::mouse::Interaction::Pointer);
    }
    area.into()
}

fn vai_ate(id: &str) -> Msg {
    Msg::Historico(HistoricoMsg::VaiAte(id.to_string()))
}

/// The popup of the pin: every pinned message, the last one first.
pub fn popup_fixadas<'a>(
    fixadas: Option<&'a [Mensagem]>,
    ctx: Contexto<'a>,
    altura: f32,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let topo = container(
        row![
            ui::efeitos::ico(icones::pin(), 22.0, c.texto_medio),
            text("Mensagens fixadas").size(18).font(negrito()),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .height(56)
    .padding([0, 18])
    .align_y(Alignment::Center);
    let recado = |t| {
        container(text(t).size(14).style(fraco).center())
            .center_x(Length::Fill)
            .padding([40, 32])
    };
    let lista: Element<'a, Msg> = match fixadas {
        None => recado("Carregando…").into(),
        Some([]) => {
            recado("Nada fixado por aqui ainda. Clique com o direito em uma mensagem para fixar.")
                .into()
        }
        Some(f) => {
            let cartoes = f.iter().map(|m| {
                let pequeno = |conteudo: Element<'a, Msg>, msg| {
                    button(container(conteudo).center_y(Length::Fill))
                        .height(24)
                        .padding([0, 8])
                        .style(tema::botao_secundario)
                        .on_press(msg)
                };
                let acoes = row![
                    pequeno(text("Ir para mensagem").size(12).into(), vai_ate(&m.id)),
                    pequeno(
                        ui::efeitos::ico(icones::fechar(), 12.0, c.texto),
                        Msg::DesafixaChat(m.id.clone())
                    ),
                ]
                .spacing(8);
                cartao(
                    format!("fixada-{}", m.id),
                    mensagem(m, ctx, ""),
                    c.elevado,
                    None,
                    Some(acoes.into()),
                )
            });
            scrollable(Column::with_children(cartoes).spacing(8).padding(8))
                .style(tema::rolagem)
                .into()
        }
    };
    container(column![
        topo,
        crate::linha_horizontal(),
        container(lista).max_height((altura - 57.0).max(160.0)),
    ])
    .width(420)
    .style(tema::flutuante)
    .into()
}

/// What the search found, in place of the members.
pub fn resultados<'a>(
    achadas: &'a Achadas,
    titulo: &'a str,
    ctx: Contexto<'a>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let n = achadas.mensagens.len();
    let quantos = match n {
        0 => "Nenhum resultado".to_string(),
        1 => "1 resultado".to_string(),
        _ if achadas.mais => format!("{n}+ resultados"),
        _ => format!("{n} resultados"),
    };
    let botao = |icone: svg::Handle, rotulo: &'static str, msg| {
        button(
            row![
                ui::efeitos::ico(icone, 16.0, c.texto),
                text(rotulo).size(14).font(tema::media())
            ]
            .spacing(6)
            .height(Length::Fill)
            .align_y(Alignment::Center),
        )
        .height(32)
        .padding([0, 12])
        .style(tema::botao_secundario)
        .on_press(msg)
    };
    let topo = container(
        row![
            text(quantos).size(16).width(Length::Fill),
            botao(
                icones::ajustes(),
                "Filtros",
                Msg::Historico(HistoricoMsg::AbreBusca)
            ),
            botao(
                icones::vira(),
                "Ordenar",
                Msg::AlternaPainel(PainelFlutuante::Ordenar)
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .height(48)
    .padding([0, 16])
    .align_y(Alignment::Center);
    let conteudo: Element<'a, Msg> = if n == 0 {
        container(ui::efeitos::vazio(
            icones::busca(),
            "Nenhuma mensagem com isso.",
            None,
        ))
        .center(Length::Fill)
        .into()
    } else {
        let termo = sem_filtros(&achadas.termo);
        let cartoes = achadas.mensagens.iter().map(|m| {
            cartao(
                format!("achada-{}", m.id),
                mensagem(m, ctx, &termo),
                c.fundo,
                Some(vai_ate(&m.id)),
                None,
            )
        });
        scrollable(
            column![
                text(titulo).size(16).font(tema::media()),
                Column::with_children(cartoes).spacing(8),
            ]
            .spacing(8)
            .padding(16),
        )
        .style(tema::rolagem)
        .height(Length::Fill)
        .into()
    };
    container(column![topo, crate::linha_horizontal(), conteudo])
        .width(LARGURA)
        .height(Length::Fill)
        .style(tema::painel_lateral_reto)
        .into()
}

/// The order of the results.
pub fn popup_ordenar<'a>(antigas_primeiro: bool) -> Element<'a, Msg> {
    let c = tema::cores();
    let item = |rotulo: &'static str, antigas: bool| {
        button(
            row![
                text(rotulo).size(14).width(Length::Fill),
                if antigas == antigas_primeiro {
                    ui::efeitos::ico(icones::check(), 16.0, c.texto)
                } else {
                    space().width(16).into()
                },
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(tema::item_de_lista)
        .on_press(Msg::Historico(HistoricoMsg::Ordena(antigas)))
    };
    container(column![
        item("Mais recentes primeiro", false),
        item("Mais antigas primeiro", true),
    ])
    .padding(6)
    .width(230)
    .style(tema::flutuante)
    .into()
}

/// A line of the popup of the search field.
#[derive(Debug, Clone, PartialEq)]
struct Sugestao {
    /// Index of the member, when the line is about somebody.
    membro: Option<usize>,
    rotulo: &'static str,
    filtro: &'static str,
    valor: String,
    /// The field after choosing it.
    fica: String,
}

const TIPOS: [(&str, &str); 5] = [
    ("link", "Mensagens com link"),
    ("imagem", "Mensagens com imagem"),
    ("gif", "Mensagens com GIF"),
    ("arquivo", "Mensagens com arquivo"),
    ("enquete", "Enquetes"),
];

/// What to offer for what is typed: titles and their lines.
fn sugestoes(termo: &str, membros: &[Membro]) -> Vec<(&'static str, Vec<Sugestao>)> {
    // The word being typed is the one to complete.
    let (antes, ultima) = match termo.rfind(char::is_whitespace) {
        Some(i) => termo.split_at(i + 1),
        None => ("", termo),
    };
    let ultima = ultima.to_lowercase();
    let pessoas = |filtro: &'static str, comeco: &str| -> Vec<Sugestao> {
        let comeco = comeco.trim_start_matches('@');
        membros
            .iter()
            .enumerate()
            .filter_map(|(i, m)| Some((i, m, m.usuario.as_deref()?)))
            .filter(|(_, m, u)| {
                m.name.to_lowercase().starts_with(comeco) || u.to_lowercase().starts_with(comeco)
            })
            .map(|(i, _, u)| Sugestao {
                membro: Some(i),
                rotulo: "",
                filtro,
                valor: u.to_string(),
                fica: format!("{antes}{filtro}{u} "),
            })
            .take(5)
            .collect()
    };
    if let Some(p) = ultima.strip_prefix("de:") {
        return vec![("Do usuário", pessoas("de:", p))];
    }
    if let Some(p) = ultima.strip_prefix("menciona:") {
        return vec![("Menciona o usuário", pessoas("menciona:", p))];
    }
    if let Some(p) = ultima.strip_prefix("tem:") {
        let tipos = TIPOS
            .iter()
            .filter(|(v, _)| v.starts_with(p))
            .map(|&(v, rotulo)| Sugestao {
                membro: None,
                rotulo,
                filtro: "tem:",
                valor: v.to_string(),
                fica: format!("{antes}tem:{v} "),
            })
            .collect();
        return vec![("Inclui", tipos)];
    }
    if !ultima.is_empty() {
        let (mut de, mut menciona) = (pessoas("de:", &ultima), pessoas("menciona:", &ultima));
        if !de.is_empty() {
            de.truncate(3);
            menciona.truncate(3);
            return vec![("Do usuário", de), ("Menciona o usuário", menciona)];
        }
    }
    let espaco = if ultima.is_empty() { "" } else { " " };
    let filtro = |rotulo, filtro: &'static str, valor: &str| Sugestao {
        membro: None,
        rotulo,
        filtro,
        valor: valor.to_string(),
        fica: format!("{termo}{espaco}{filtro}"),
    };
    vec![(
        "Filtros",
        vec![
            filtro("De um usuário específico", "de:", "usuário"),
            filtro(
                "Inclui um tipo específico de dados",
                "tem:",
                "link, imagem ou arquivo",
            ),
            filtro("Menciona um usuário específico", "menciona:", "usuário"),
        ],
    )]
}

/// The popup under the search field: what Enter does and the filters.
pub fn popup_da_busca<'a>(termo: &str, membros: &'a [Membro]) -> Element<'a, Msg> {
    let c = tema::cores();
    let linha = |icone: svg::Handle, conteudo: Element<'a, Msg>, msg| {
        button(
            row![ui::efeitos::ico(icone, 18.0, c.texto_medio), conteudo]
                .spacing(12)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([6, 8])
        .style(tema::item_de_lista)
        .on_press(msg)
    };
    let mut col = Column::new();
    if !termo.trim().is_empty() {
        let por = iced::widget::rich_text![
            span("Buscar por "),
            span(termo.trim().to_string()).font(negrito())
        ]
        .size(14)
        .on_link_click(iced::never);
        col = col
            .push(
                container(linha(
                    icones::busca(),
                    container(por).padding([4, 0]).into(),
                    Msg::Historico(HistoricoMsg::Busca),
                ))
                .padding(8),
            )
            .push(crate::linha_horizontal());
    }
    for (i, (titulo, itens)) in sugestoes(termo, membros).into_iter().enumerate() {
        if i > 0 {
            col = col.push(crate::linha_horizontal());
        }
        let vazia = itens.is_empty();
        let linhas = itens.into_iter().map(|s| {
            let membro = s.membro.and_then(|i| membros.get(i));
            let nome: Element<'a, Msg> = match membro {
                Some(m) => row![
                    ui::avatar::avatar(m.avatar.as_deref(), &m.uid, &m.name, 16.0, None, c.lateral),
                    text(&m.name).size(14).font(tema::media()),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                None => text(s.rotulo).size(14).into(),
            };
            let icone = match s.filtro {
                "de:" => icones::conta(),
                "tem:" => icones::anexo(),
                _ => icones::arroba(),
            };
            let filtro = row![
                text(s.filtro).size(14).font(tema::media()).style(fraco),
                text(s.valor).size(14).style(fraco),
            ]
            .spacing(4);
            linha(
                icone,
                column![nome, filtro].into(),
                Msg::Historico(HistoricoMsg::EscreveBusca(s.fica)),
            )
            .into()
        });
        col = col.push(
            column![
                container(text(titulo).size(12).font(tema::media()).style(fraco)).padding([8, 8]),
                Column::with_children(linhas),
            ]
            .extend(vazia.then(|| {
                container(text("Ninguém com esse nome.").size(14).style(fraco))
                    .padding(8)
                    .into()
            }))
            .padding(8),
        );
    }
    container(col)
        .width(356)
        .style(|_| {
            let c = tema::cores();
            container::Style {
                background: Some(c.lateral.into()),
                border: Border {
                    color: tema::mistura(c.lateral, c.texto, 0.12),
                    width: 1.0,
                    radius: tema::RAIO.into(),
                },
                shadow: tema::sombra(),
                ..Default::default()
            }
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn membro(nome: &str, usuario: &str) -> Membro {
        serde_json::from_value(
            serde_json::json!({ "uid": usuario, "name": nome, "usuario": usuario }),
        )
        .unwrap()
    }

    #[test]
    fn highlights_every_match_ignoring_case() {
        assert_eq!(
            realca("a VPN da vpn", "vpn"),
            [(false, "a "), (true, "VPN"), (false, " da "), (true, "vpn")]
        );
        assert_eq!(realca("AÇÃO já", "ação"), [(true, "AÇÃO"), (false, " já")]);
        assert_eq!(realca("texto", ""), [(false, "texto")]);
        assert_eq!(realca("vp", "vpn"), [(false, "vp")]);
        // "İ" is two characters in lower case.
        assert_eq!(realca("İx", "x"), [(false, "İ"), (true, "x")]);
    }

    #[test]
    fn filters_are_not_highlighted() {
        assert_eq!(sem_filtros("de:ana47 vpn tem:link nova"), "vpn nova");
    }

    #[test]
    fn suggests_people_and_filters() {
        let m = [membro("Ana47", "anabela.47"), membro("Caio", "caiox")];
        let fica = |t: &str| -> Vec<String> {
            sugestoes(t, &m)
                .into_iter()
                .flat_map(|(_, v)| v)
                .map(|s| s.fica)
                .collect()
        };
        assert_eq!(fica(""), ["de:", "tem:", "menciona:"]);
        assert_eq!(fica("vpn"), ["vpn de:", "vpn tem:", "vpn menciona:"]);
        assert_eq!(
            fica("oi ana"),
            ["oi de:anabela.47 ", "oi menciona:anabela.47 "]
        );
        assert_eq!(fica("vpn de:"), ["vpn de:anabela.47 ", "vpn de:caiox "]);
        assert_eq!(fica("tem:li"), ["tem:link "]);
        assert!(fica("de:ninguem").is_empty());
    }
}
