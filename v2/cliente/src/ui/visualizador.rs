//! A picture over the whole window: who sent it on one corner, what can be done
//! with it on the other. A click on the picture zooms, one outside closes.

use iced::widget::scrollable::RelativeOffset;
use iced::widget::{column, container, image, mouse_area, row, space, stack, svg, text};
use iced::{Alignment, Border, ContentFit, Element, Length, Size};

use crate::avisos::Membro;
use crate::estado::ModalFoto;
use crate::sala::Mensagem;
use crate::ui::efeitos::{com_dica, ico};
use crate::ui::fluido::{button, scrollable};
use crate::{Msg, fraco, icones, negrito, tema, ui};

const ID: &str = "foto";
/// Around the picture, and above it for the buttons.
const MARGEM: f32 = 24.0;
const TOPO: f32 = 84.0;

/// Part of the picture the mouse points to, wherever it is on the window.
pub fn mira(p: iced::Point, janela: Size) -> RelativeOffset {
    let parte = |v: f32, de: f32, total: f32| ((v - de) / total.max(1.0)).clamp(0.0, 1.0);
    RelativeOffset {
        x: parte(p.x, MARGEM, janela.width - 2.0 * MARGEM),
        y: parte(p.y, TOPO, janela.height - TOPO - MARGEM),
    }
}

/// Brings that part into view.
pub fn mostra(onde: RelativeOffset) -> iced::Task<Msg> {
    iced::widget::operation::snap_to(ID, onde)
}

/// The message the picture came in.
pub struct DaMensagem<'a> {
    pub mensagem: &'a Mensagem,
    pub membros: &'a [Membro],
    /// The file, still on the way when there is none.
    pub arquivo: Option<&'a image::Handle>,
}

/// Pixels of a picture, read from its header.
fn medida(h: &image::Handle) -> (f32, f32) {
    let (l, a) = match h {
        image::Handle::Rgba { width, height, .. } => (*width, *height),
        image::Handle::Bytes(_, bytes) => ::image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok())
            .unwrap_or((460, 460)),
        image::Handle::Path(..) => (460, 460),
    };
    (l.max(1) as f32, a.max(1) as f32)
}

/// Size of the picture: whole, as large as the window allows and never
/// enlarged, except a profile picture (`perfil`), too small on its own.
fn cabe((l, a): (f32, f32), janela: Size, perfil: bool) -> (f32, f32) {
    let limite = ((janela.width - 96.0) / l).min((janela.height - 140.0) / a);
    let maior = if perfil {
        (460.0 / l.max(a)).max(1.0)
    } else {
        1.0
    };
    let escala = limite.min(maior).max(0.01);
    (l * escala, a * escala)
}

/// Size with the zoom on: every pixel of a picture that had to shrink, or twice
/// the size of one that fits.
fn ampliada(natural: (f32, f32), vista: (f32, f32)) -> (f32, f32) {
    if natural.0 > vista.0 * 1.3 {
        natural
    } else {
        (vista.0 * 2.0, vista.1 * 2.0)
    }
}

/// "1880 × 1042 · PNG · 320,5 KB".
fn detalhes(h: &image::Handle) -> Option<String> {
    let image::Handle::Bytes(_, bytes) = h else {
        return None;
    };
    let (l, a) = medida(h);
    Some(format!(
        "{l} × {a} · {} · {}",
        crate::app_update::tipo_da_imagem(bytes).0.to_uppercase(),
        ui::chat::tamanho_legivel(bytes.len() as u64)
    ))
}

fn cartao(_: &iced::Theme) -> container::Style {
    let c = tema::cores();
    container::Style {
        background: Some(c.elevado.into()),
        border: Border {
            color: tema::mistura(c.elevado, c.texto, 0.12),
            width: 1.0,
            radius: tema::RAIO_GRANDE.into(),
        },
        ..Default::default()
    }
}

fn menu<'a>(id: &str, gif: Option<&str>, detalhes: Option<String>) -> Element<'a, Msg> {
    let faz = |m| Msg::MenuFaz(Box::new(m));
    let mut col = column![ui::menu::item(
        icones::copiar(),
        "Copiar imagem",
        faz(Msg::CopiaImagem(id.to_string())),
        false,
    )];
    if let Some(url) = gif {
        col = col.push(ui::menu::item(
            icones::link(),
            "Copiar link",
            faz(Msg::CopiaTexto(url.to_string())),
            false,
        ));
    }
    if let Some(d) = detalhes {
        col = col
            .push(container(ui::menu::separador()).padding([6, 4]))
            .push(container(text(d).size(12).style(fraco)).padding([4, 10]));
    }
    container(col).padding(6).width(220).style(cartao).into()
}

pub fn visualizador<'a>(
    foto: &'a ModalFoto,
    da_mensagem: Option<DaMensagem<'a>>,
    janela: Size,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let id = foto.mensagem.as_deref();
    let chave = id.map(crate::gifanim::chave_mensagem);
    let arquivo = match &da_mensagem {
        Some(d) => d.arquivo.cloned(),
        None => crate::avatar::handle_exibicao(&foto.url),
    };
    let figura: Element<'a, Msg> = match &arquivo {
        Some(h) => {
            let natural = medida(h);
            let vista = cabe(natural, janela, id.is_none());
            let (l, a) = if foto.zoom {
                ampliada(natural, vista)
            } else {
                vista
            };
            // A GIF moves; the frames are smaller than the file.
            let quadro = chave
                .as_deref()
                .and_then(|k| {
                    crate::gifanim::quadro_atual(k).or_else(|| crate::gifanim::quadro_parado(k))
                })
                .unwrap_or_else(|| h.clone());
            let mut area = mouse_area(
                image(quadro)
                    .width(l)
                    .height(a)
                    .content_fit(ContentFit::Contain),
            )
            .on_press(Msg::ZoomFoto)
            .interaction(if foto.zoom {
                iced::mouse::Interaction::ZoomOut
            } else {
                iced::mouse::Interaction::ZoomIn
            });
            if let Some(k) = chave {
                area = area
                    .on_enter(Msg::HoverGif(Some(k)))
                    .on_exit(Msg::HoverGif(None));
            }
            if foto.zoom {
                use iced::widget::scrollable::{Direction, Scrollbar};
                let barra = || Scrollbar::new().width(6).scroller_width(6).margin(2);
                scrollable(area)
                    .id(ID)
                    .direction(Direction::Both {
                        vertical: barra(),
                        horizontal: barra(),
                    })
                    .into()
            } else {
                area.into()
            }
        }
        None => text("Carregando imagem…").size(14).style(fraco).into(),
    };

    let quem: Element<'a, Msg> = match &da_mensagem {
        Some(d) => {
            let m = d.mensagem;
            let uid = m.uid.as_deref().unwrap_or(&m.autor);
            let avatar = d
                .membros
                .iter()
                .find(|x| x.uid == uid)
                .and_then(|x| x.avatar.as_deref());
            row![
                ui::avatar::avatar(avatar, uid, &m.autor, 40.0, None, c.palco),
                column![
                    ui::nome::nome_de(uid, &m.autor, 16.0, tema::texto_forte(), tema::media()),
                    text(ui::conversa::quando(m.ts)).size(12).style(fraco),
                ],
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        }
        None => text(&foto.titulo).size(16).font(negrito()).into(),
    };

    let botao = |icone: svg::Handle, ligado: bool, msg| {
        button(ico(icone, 18.0, c.texto))
            .padding(7)
            .style(tema::botao_icone(ligado, false))
            .on_press(msg)
    };
    let dica = |b, t: &'static str| com_dica(b, t, iced::widget::tooltip::Position::Bottom);
    let mut acoes = row![dica(
        if foto.zoom {
            botao(icones::zoom_menos(), false, Msg::ZoomFoto)
        } else {
            botao(icones::zoom_mais(), false, Msg::ZoomFoto)
        },
        "Zoom"
    )]
    .spacing(4);
    let gif = da_mensagem.as_ref().and_then(|d| d.mensagem.gif.as_deref());
    if let Some(id) = id {
        acoes = acoes
            .push(dica(
                botao(
                    icones::encaminhar(),
                    false,
                    Msg::AbreEncaminhar(id.to_string()),
                ),
                "Encaminhar",
            ))
            .push(dica(
                botao(icones::baixar(), false, Msg::SalvaImagem(id.to_string())),
                "Baixar",
            ));
        if let Some(url) = gif {
            acoes = acoes.push(dica(
                botao(
                    icones::link_externo(),
                    false,
                    Msg::AbreLink(url.to_string()),
                ),
                "Abrir no navegador",
            ));
        }
        acoes = acoes.push(botao(icones::reticencias(), foto.menu, Msg::MenuFoto));
    }
    let topo = container(
        row![
            quem,
            space().width(Length::Fill),
            container(acoes).padding(3).style(cartao),
            container(botao(icones::fechar(), false, Msg::FechaFoto))
                .padding(3)
                .style(cartao),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([20, 24]);

    // With the menu open, a click outside only closes the menu.
    let fora = if foto.menu {
        Msg::MenuFoto
    } else {
        Msg::FechaFoto
    };
    let conteudo = mouse_area(stack![
        container(figura)
            .center(Length::Fill)
            .padding(iced::Padding::from(MARGEM).top(TOPO)),
        topo,
    ])
    .on_move(Msg::MiraFoto)
    .on_press(fora);
    let mut camadas = stack![conteudo];
    if let (true, Some(id)) = (foto.menu, id) {
        camadas = camadas.push(
            container(iced::widget::opaque(ui::efeitos::entrada_de(
                "menu-foto",
                menu(id, gif, arquivo.as_ref().and_then(detalhes)),
                (1.0, 0.0),
            )))
            .align_right(Length::Fill)
            .padding(iced::Padding::ZERO.top(76).right(24)),
        );
    }
    ui::efeitos::janela("foto", camadas.into(), 0.88)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_size() {
        let janela = Size::new(1096.0, 1140.0);
        // Large pictures shrink to fit; small ones keep their pixels.
        assert_eq!(cabe((2000.0, 1000.0), janela, false), (1000.0, 500.0));
        assert_eq!(cabe((100.0, 50.0), janela, false), (100.0, 50.0));
        assert_eq!(cabe((230.0, 230.0), janela, true), (460.0, 460.0));
        // The corners of the picture are at the corners of its area.
        let m = |x, y| mira(iced::Point::new(x, y), janela);
        assert_eq!((m(0.0, 0.0).x, m(0.0, 0.0).y), (0.0, 0.0));
        assert_eq!((m(548.0, 600.0).x, m(548.0, 600.0).y), (0.5, 0.5));
        assert_eq!((m(1096.0, 1140.0).x, m(1096.0, 1140.0).y), (1.0, 1.0));
        // The zoom shows every pixel, or doubles what already fits.
        assert_eq!(
            ampliada((2000.0, 1000.0), (1000.0, 500.0)),
            (2000.0, 1000.0)
        );
        assert_eq!(ampliada((100.0, 50.0), (100.0, 50.0)), (200.0, 100.0));
    }
}
