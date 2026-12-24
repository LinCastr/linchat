//! Diálogo modal de confirmação antes de sair de uma chamada ou fechar o app.
//!
//! Evita desconexões acidentais quando o usuário clica no botão de voltar ou tenta
//! fechar a janela durante uma chamada ativa de voz/vídeo.

use crate::ui::fluido::{button, scrollable};
use iced::widget::{column, container, row, text};
use iced::{Element, Length, Padding};

use crate::{Msg, fraco, icones, negrito, tema, ui};

/// Tipos de ação crítica que exigem confirmação do usuário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TipoConfirmacao {
    #[allow(dead_code)]
    SairChamada {
        sala: String,
    },
    FecharAplicativo {
        sala: Option<String>,
    },
    ApagarGrupo {
        id: String,
        nome: String,
    },
    SairGrupo {
        id: String,
        nome: String,
    },
    DesfazerAmizade {
        uid: String,
        nome: String,
    },
    FixarMensagem {
        id: String,
    },
}

impl TipoConfirmacao {
    pub fn titulo(&self) -> &'static str {
        match self {
            Self::SairChamada { .. } => "Sair da chamada?",
            Self::FecharAplicativo { sala: Some(_) } => "Sair da chamada e fechar o app?",
            Self::FecharAplicativo { sala: None } => "Fechar o aplicativo?",
            Self::ApagarGrupo { .. } => "Apagar o grupo?",
            Self::SairGrupo { .. } => "Sair do grupo?",
            Self::DesfazerAmizade { .. } => "Desfazer amizade?",
            Self::FixarMensagem { .. } => "Fixar esta mensagem?",
        }
    }

    pub fn mensagem(&self) -> String {
        match self {
            Self::SairChamada { sala } => {
                format!(
                    "Você está ativo na chamada em #{sala}. Ao sair, seu áudio, vídeo e compartilhamento de tela serão encerrados."
                )
            }
            Self::FecharAplicativo { sala: Some(sala) } => {
                format!(
                    "Você está conectado na chamada em #{sala}. Ao fechar, você será desconectado da chamada e o aplicativo será encerrado."
                )
            }
            Self::FecharAplicativo { sala: None } => "Deseja realmente encerrar o Linchat?".into(),
            Self::ApagarGrupo { nome, .. } => format!(
                "O grupo \"{nome}\" e todo o chat dele (mensagens, imagens e arquivos) somem para sempre, para todo mundo. Isso não tem volta."
            ),
            Self::SairGrupo { nome, .. } => {
                format!("Para voltar a \"{nome}\", alguém do grupo precisa adicionar você de novo.")
            }
            Self::DesfazerAmizade { nome, .. } => {
                format!("{nome} sai da sua lista de amigos. As mensagens de vocês continuam aqui.")
            }
            Self::FixarMensagem { .. } => {
                "Ela fica guardada nas mensagens fixadas, para todo mundo desta conversa.".into()
            }
        }
    }

    pub fn texto_confirmar(&self) -> &'static str {
        match self {
            Self::SairChamada { .. } => "Sair da chamada",
            Self::FecharAplicativo { .. } => "Fechar app",
            Self::ApagarGrupo { .. } => "Apagar grupo",
            Self::SairGrupo { .. } => "Sair do grupo",
            Self::DesfazerAmizade { .. } => "Desfazer amizade",
            Self::FixarMensagem { .. } => "Fixar",
        }
    }
}

/// The confirmation window; `previa` is what the action is about. Clicking
/// outside it cancels.
pub fn modal_confirmacao<'a>(
    tipo: &TipoConfirmacao,
    previa: Option<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let botao = |rotulo, estilo: fn(&_, _) -> _, msg| {
        button(container(text(rotulo).size(16).font(tema::media())).center(Length::Fill))
            .width(Length::Fill)
            .height(40)
            .padding(0)
            .style(estilo)
            .on_press(msg)
    };
    let c = tema::cores();
    let fecha = button(ui::efeitos::ico(icones::fechar(), 22.0, c.texto_medio))
        .padding(6)
        .style(tema::botao_icone(false, false))
        .on_press(Msg::CancelaAcaoCritica);
    let previa = previa.map(|p| {
        container(scrollable(container(p).padding(16)).style(tema::rolagem))
            .max_height(320)
            .width(Length::Fill)
            .style(|_| container::Style {
                background: Some(tema::cores().fundo.into()),
                border: iced::border::rounded(tema::RAIO),
                ..Default::default()
            })
            .into()
    });
    let cartao = container(
        column![row![
            column![
                text(tipo.titulo()).size(20).font(negrito()),
                text(tipo.mensagem()).size(16).style(fraco),
            ]
            .spacing(8)
            .padding(Padding::ZERO.top(8))
            .width(Length::Fill),
            fecha,
        ]]
        .extend(previa)
        .push(
            row![
                botao("Cancelar", tema::botao_secundario, Msg::CancelaAcaoCritica),
                botao(
                    tipo.texto_confirmar(),
                    if matches!(tipo, TipoConfirmacao::FixarMensagem { .. }) {
                        tema::botao_primario
                    } else {
                        tema::botao_perigo
                    },
                    Msg::ConfirmaAcaoCritica
                ),
            ]
            .spacing(8),
        )
        .spacing(24),
    )
    .padding(Padding::from(24).top(16))
    .width(480)
    .style(tema::flutuante);
    ui::efeitos::janela_fechavel("confirmacao", cartao.into(), 0.65, Msg::CancelaAcaoCritica)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testa_textos_confirmacao_sair_chamada() {
        let conf = TipoConfirmacao::SairChamada {
            sala: "amigos".into(),
        };
        assert_eq!(conf.titulo(), "Sair da chamada?");
        assert!(conf.mensagem().contains("amigos"));
        assert!(conf.mensagem().contains("áudio, vídeo e compartilhamento"));
        assert_eq!(conf.texto_confirmar(), "Sair da chamada");
    }

    #[test]
    fn testa_textos_confirmacao_fechar_app_em_chamada() {
        let conf = TipoConfirmacao::FecharAplicativo {
            sala: Some("devs".into()),
        };
        assert_eq!(conf.titulo(), "Sair da chamada e fechar o app?");
        assert!(conf.mensagem().contains("devs"));
        assert_eq!(conf.texto_confirmar(), "Fechar app");
    }

    #[test]
    fn testa_instanciacao_modal_confirmacao_sem_panico() {
        let _elem = modal_confirmacao(
            &TipoConfirmacao::SairChamada {
                sala: "sala-teste".into(),
            },
            None,
        );
    }
}
