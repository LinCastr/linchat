//! Módulo de interface para o Soundboard da sala (A2).
//!
//! Exibe o painel de efeitos sonoros rápidos da sala com suporte a silenciamento
//! global e silenciamento individual por participante.

use crate::ui::fluido::button;
use iced::widget::{column, container, row, slider, svg, text};
use iced::{Alignment, Element, Length};

use crate::som::{SONS, VOLUME_PADRAO};
use crate::{Msg, fraco, icones, negrito, tema};

/// Estado do soundboard da sala no cliente.
#[derive(Debug, Clone)]
pub struct EstadoSoundboard {
    /// Copy of `PrefsConversas::soundboard_mudo`, for the panel.
    pub mudo_global: bool,
    /// Volume (0–100) dos sons que EU solto: vale igual para quem ouve.
    pub volume: u8,
}

impl Default for EstadoSoundboard {
    fn default() -> Self {
        Self {
            mudo_global: false,
            volume: carrega_volume(),
        }
    }
}

fn arquivo_volume() -> Option<std::path::PathBuf> {
    Some(
        directories::ProjectDirs::from("", "", "linchat")?
            .config_dir()
            .join("soundboard.json"),
    )
}

/// Volume guardado em disco (ou o padrão).
pub fn carrega_volume() -> u8 {
    arquivo_volume()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["volume"].as_u64())
        .map(|v| v.min(100) as u8)
        .unwrap_or(VOLUME_PADRAO)
}

pub fn salva_volume(volume: u8) {
    if let Some(p) = arquivo_volume() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, format!("{{\"volume\":{volume}}}"));
    }
}

fn icone_do_som(id: &str) -> svg::Handle {
    match id {
        "buzina" => icones::megafone(),
        "tambor" => icones::tambor(),
        "rimshot" => icones::smile(),
        "moeda" => icones::moedas(),
        "erro" => icones::erro_circulo(),
        "fanfarra" => icones::musica(),
        "laser" => icones::raio(),
        "pop" => icones::brilho(),
        "apito" => icones::sino_toque(),
        _ => icones::batimento(),
    }
}

/// Room the panel needs, to decide which side of the button it opens on.
pub const ALTURA: f32 = 280.0;

/// Renderiza o painel completo do soundboard da sala.
pub fn painel_soundboard<'a>(estado: &'a EstadoSoundboard) -> Element<'a, Msg> {
    let c = tema::cores();
    let botao_mudo = crate::ui::efeitos::com_dica(
        crate::botao_icone(
            if estado.mudo_global {
                icones::volume_mudo()
            } else {
                icones::volume()
            },
            false,
            estado.mudo_global,
            Some(Msg::AlternaMuteSoundboardGlobal),
        ),
        if estado.mudo_global {
            "Voltar a ouvir os sons"
        } else {
            "Não ouvir os sons"
        },
        iced::widget::tooltip::Position::Top,
    );
    let topo = row![
        text("Soundboard")
            .size(16)
            .font(negrito())
            .width(Length::Fill),
        botao_mudo,
    ]
    .align_y(Alignment::Center);

    // Equal tiles, five per row, icon above the name.
    let mut grade = column![].spacing(8);
    for linha in SONS.chunks(5) {
        let mut r = row![].spacing(8);
        for &(id, rotulo) in linha {
            r = r.push(
                button(
                    column![
                        crate::ui::efeitos::ico(icone_do_som(id), 22.0, c.texto),
                        text(rotulo).size(12).font(negrito()),
                    ]
                    .spacing(6)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
                )
                .padding([12, 4])
                .width(Length::Fill)
                .style(tema::botao_secundario)
                .on_press(Msg::TocarSom(id.to_string())),
            );
        }
        grade = grade.push(r);
    }

    // Volume de quem solta: vale para todos que ouvem.
    let volume = row![
        text("Volume para todos").size(13).style(fraco),
        slider(0..=100u8, estado.volume, Msg::VolumeSoundboard)
            .on_release(Msg::SalvaVolumeSoundboard)
            .style(tema::estilo_slider)
            .width(Length::Fill),
        text(format!("{}%", estado.volume)).size(13).width(38),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    // Largura fixa: o slider ocupa o que sobra (com `Fill` solto o popup
    // crescia até sair da tela).
    container(column![topo, grade, volume].spacing(12))
        .width(460)
        .padding(16)
        .style(tema::flutuante)
        .into()
}
