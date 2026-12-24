//! `SalaAberta`: desenho da sala (lateral, chat, mensagens).

use super::*;
use iced::widget::column;

/// Where the chat area starts: the column of conversations and its border.
const LARGURA_COLUNA: f32 = ui::coluna::LARGURA + 1.0;

/// The chat and the height it takes below the stage.
type Chat<'a> = (Element<'a, Msg>, Length);

impl SalaAberta {
    /// O conteúdo de um painel flutuante (e se ele fica no topo, legado).
    fn conteudo_do_painel<'a>(&'a self, p: PainelFlutuante) -> (Element<'a, Msg>, bool) {
        match p {
            PainelFlutuante::Mais => (
                ui::conversa::menu_mais(
                    self.editando.is_none() && self.sussurro_alvos.is_empty(),
                    self.na_chamada,
                    self.entrada.sala.starts_with("grp_"),
                ),
                false,
            ),
            PainelFlutuante::Emoji => (
                ui::seletor::seletor(
                    ui::seletor::AbaSeletor::Emoji,
                    &self.seletor,
                    self.gif_ativo,
                ),
                false,
            ),
            PainelFlutuante::Sons => (ui::soundboard::painel_soundboard(&self.soundboard), false),
            PainelFlutuante::ReacoesTela => (ui::reacao::seletor_reacoes(), false),
            PainelFlutuante::Sussurro => (
                ui::chat::menu_sussurro(&self.pessoas, &self.sussurro_alvos),
                false,
            ),
            PainelFlutuante::Gif => (
                ui::seletor::seletor(ui::seletor::AbaSeletor::Gif, &self.seletor, self.gif_ativo),
                false,
            ),
            PainelFlutuante::Atividades => (
                ui::palco::menu_atividades(self.entrada.sala.starts_with("grp_")),
                true,
            ),
            PainelFlutuante::MaisPalco => (ui::palco::menu_mais_palco(), true),
            PainelFlutuante::Tela => (ui::tela::menu_da_transmissao(), true),
            // On the bar: `popup_da_barra`.
            PainelFlutuante::Fixadas | PainelFlutuante::Busca | PainelFlutuante::Ordenar => {
                (space().into(), true)
            }
        }
    }

    fn contexto<'a>(
        &'a self,
        info: Option<&ui::conversa::InfoConversa<'a>>,
    ) -> ui::achados::Contexto<'a> {
        ui::achados::Contexto {
            membros: info.map_or(&[], |i| &i.conversa.membros),
            imagens: &self.imagens,
        }
    }

    /// Popups that open downwards from the bar on top.
    fn popup_da_barra<'a>(
        &'a self,
        p: PainelFlutuante,
        info: Option<&ui::conversa::InfoConversa<'a>>,
        estreita: bool,
    ) -> Element<'a, Msg> {
        use ui::conversa::{ALTURA_DA_BARRA, largura_da_busca};
        let ctx = self.contexto(info);
        // The bar stays free: the field is used with its popup open.
        let livre = if p == PainelFlutuante::Busca {
            ALTURA_DA_BARRA
        } else {
            0.0
        };
        let fora = container(
            iced::widget::mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
                .on_press(Msg::FechaPainel),
        )
        .padding(iced::Padding::ZERO.top(livre));
        let y = self.painel_ancora.y;
        let popup = iced::widget::responsive(move |tam| {
            let topo = ALTURA_DA_BARRA + 4.0;
            let (conteudo, topo, direita) = match p {
                PainelFlutuante::Fixadas => (
                    ui::achados::popup_fixadas(
                        self.historico.fixadas.as_deref(),
                        ctx,
                        tam.height - topo - 16.0,
                    ),
                    topo,
                    // Its right side ends at the pin.
                    16.0 + largura_da_busca(estreita) + 2.0 * 36.0 + 4.0,
                ),
                PainelFlutuante::Ordenar => (
                    ui::achados::popup_ordenar(
                        self.historico
                            .achadas
                            .as_ref()
                            .is_some_and(|a| a.antigas_primeiro),
                    ),
                    y + 22.0,
                    16.0,
                ),
                _ => (
                    ui::achados::popup_da_busca(&self.busca_chat, ctx.membros),
                    topo,
                    16.0,
                ),
            };
            container(iced::widget::opaque(ui::efeitos::entrada_de(
                "seletor",
                conteudo,
                (1.0, 0.0),
            )))
            .width(Length::Fill)
            .align_x(Alignment::End)
            .padding(iced::Padding::ZERO.top(topo).right(direita))
            .into()
        });
        iced::widget::stack![fora, popup].into()
    }

    /// Painel flutuante: desenhado por cima de tudo (nunca empurra o chat) com
    /// uma camada transparente atrás que fecha ao clicar fora.
    fn camada_painel<'a>(
        &'a self,
        p: PainelFlutuante,
        largura_coluna: f32,
        painel: f32,
    ) -> Element<'a, Msg> {
        let fora =
            iced::widget::mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
                .on_press(Msg::FechaPainel);
        let (conteudo, no_topo) = self.conteudo_do_painel(p);
        // Cresce a partir do botão que o abriu.
        let canto = match p {
            PainelFlutuante::Emoji | PainelFlutuante::Gif => (1.0, 1.0),
            _ => (0.0, 1.0),
        };
        let conteudo = iced::widget::opaque(ui::efeitos::entrada_de("seletor", conteudo, canto));
        let ancorado = matches!(
            p,
            PainelFlutuante::Atividades
                | PainelFlutuante::MaisPalco
                | PainelFlutuante::Tela
                | PainelFlutuante::Sons
                | PainelFlutuante::ReacoesTela
                | PainelFlutuante::Sussurro
        );
        let _ = no_topo;
        // A menu is centered on its button; the wide ones start left of it.
        let (recuo, largura) = match p {
            PainelFlutuante::Atividades | PainelFlutuante::MaisPalco | PainelFlutuante::Tela => (
                ui::palco::LARGURA_DO_MENU / 2.0,
                ui::palco::LARGURA_DO_MENU + 8.0,
            ),
            _ => (190.0, 470.0),
        };
        let (ax, ay) = (self.painel_ancora.x, self.painel_ancora.y);
        let posicionado: Element<'a, Msg> = if ancorado {
            // Popup acima do botão clicado (como no Discord), sem sair da janela.
            iced::widget::responsive(move |tam| {
                // The soundboard is tall: with a short stage it opens downwards.
                let abaixo = p == PainelFlutuante::Sons && ay < ui::soundboard::ALTURA + 34.0;
                container(iced::widget::opaque(ui::efeitos::entrada_de(
                    "seletor",
                    self.conteudo_do_painel(p).0,
                    (0.5, if abaixo { 0.0 } else { 1.0 }),
                )))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Start)
                .align_y(if abaixo {
                    Alignment::Start
                } else {
                    Alignment::End
                })
                .padding(iced::Padding {
                    top: if abaixo { ay + 34.0 } else { 0.0 },
                    bottom: if abaixo {
                        0.0
                    } else {
                        (tam.height - ay + 34.0).clamp(8.0, tam.height)
                    },
                    left: (ax - recuo).clamp(
                        largura_coluna + 12.0,
                        (tam.width - largura).max(largura_coluna + 12.0),
                    ),
                    ..Default::default()
                })
                .into()
            })
            .into()
        } else if matches!(p, PainelFlutuante::Emoji | PainelFlutuante::Gif) {
            // Perto dos botões de GIF/emoji, no canto direito do campo de mensagem
            // (fora da coluna de membros, quando ela está aberta).
            container(conteudo)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .padding(iced::Padding {
                    bottom: 68.0,
                    right: painel + 16.0,
                    ..Default::default()
                })
                .into()
        } else {
            container(conteudo)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Start)
                .align_y(Alignment::End)
                .padding(iced::Padding {
                    bottom: 68.0,
                    left: largura_coluna + 16.0,
                    ..Default::default()
                })
                .into()
        };
        iced::widget::stack![fora, posicionado].into()
    }

    pub(crate) fn view<'a>(
        &'a self,
        coluna: Element<'a, Msg>,
        info: Option<&ui::conversa::InfoConversa<'a>>,
        avisos: &'a avisos::EstadoAvisos,
        largura_janela: f32,
    ) -> Element<'a, Msg> {
        let estreita = info.is_some_and(|i| !ui::painel::cabe(i, largura_janela));
        let painel_aberto = if estreita {
            self.painel_direito_por_cima
        } else {
            self.painel_direito_aberto
        };
        let (midia, chat) = self.coluna_principal(info, avisos);
        // Tela cheia exclusiva: só o vídeo, sem coluna nem barras.
        if self.tela_cheia_exclusiva
            && self.video_em_tela_cheia.is_some()
            && let Some(m) = midia
        {
            return container(m)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(tema::painel_principal)
                .into();
        }
        let digitando: Vec<&str> = self
            .pessoas
            .iter()
            .filter(|p| self.digitando_remotos.contains_key(&p.id))
            .filter_map(|p| p.uid.as_deref())
            .collect();
        // The stage takes the whole width; the members (or what a search found)
        // only go beside the chat.
        let painel = match &self.historico.achadas {
            Some(_) => ui::achados::LARGURA,
            None => info.map_or(0.0, |i| ui::painel::largura(i, painel_aberto)),
        };
        let embaixo = chat.map(|(chat, altura)| {
            let chat = container(ui::efeitos::troca("conversa", chat))
                .clip(true)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(tema::painel_principal);
            match (&self.historico.achadas, info) {
                (Some(a), _) => row![
                    chat,
                    linha_vertical(),
                    ui::achados::resultados(a, &self.titulo, self.contexto(info)),
                ],
                (_, Some(i)) if painel > 1.0 => {
                    // Sideways scrollable without a bar: the panel keeps its
                    // width and is cut, instead of being squeezed as it closes.
                    let lado = scrollable(ui::painel::painel_direito(i, avisos, &digitando))
                        .direction(iced::widget::scrollable::Direction::Horizontal(
                            iced::widget::scrollable::Scrollbar::hidden(),
                        ))
                        .width(painel);
                    if estreita {
                        let lado =
                            container(iced::widget::opaque(lado)).style(|_| container::Style {
                                shadow: iced::Shadow {
                                    color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.5),
                                    offset: iced::Vector::new(-4.0, 0.0),
                                    blur_radius: 16.0,
                                },
                                ..Default::default()
                            });
                        row![iced::widget::stack![
                            chat,
                            container(lado).align_right(Length::Fill),
                        ]]
                    } else {
                        row![chat, linha_vertical(), lado]
                    }
                }
                _ => row![chat],
            }
            .height(altura)
            .into()
        });
        let tem_palco = midia.is_some() && (self.na_chamada || self.jogo_no_palco().is_some());
        let corpo = Column::new()
            .extend(midia)
            .extend(embaixo)
            .width(Length::Fill)
            .height(Length::Fill);
        // In a call the bar on top is part of the (black) stage.
        let no_palco = tem_palco && tema::luminancia(tema::cores().fundo) < 0.5;
        let barra =
            container(self.barra_superior(info, painel_aberto, estreita)).style(move |_| {
                container::Style {
                    background: no_palco.then(|| ui::palco::fundo().into()),
                    ..Default::default()
                }
            });
        let mut direita = column![barra];
        if !no_palco {
            direita = direita.push(linha_horizontal());
        }
        let direita = direita.push(corpo);
        let base: Element<'_, Msg> = row![coluna, linha_vertical(), direita].into();

        let largura_coluna = LARGURA_COLUNA;
        let mut camadas = vec![base];

        if !self.reacoes_flutuantes.is_empty() {
            camadas.push(ui::reacao::camada_reacoes(&self.reacoes_flutuantes));
        }

        if let Some(aviso) = &self.aviso_cutucada {
            camadas.push(ui::reacao::banner_cutucada(aviso));
        }

        if let Some(prev) = &self.previa_camera {
            camadas.push(ui::efeitos::janela(
                "camera",
                ui::camera::painel_previa_camera(prev),
                0.65,
            ));
        }

        if let Some(cfg) = &self.config_tela {
            camadas.push(ui::efeitos::janela(
                "tela",
                ui::tela::modal_compartilhar_tela(
                    cfg,
                    &self.titulo,
                    std::env::var_os("WAYLAND_DISPLAY").is_some(),
                ),
                0.65,
            ));
        }

        if let Some(p) = self.painel {
            camadas.push(match p {
                PainelFlutuante::Fixadas | PainelFlutuante::Busca | PainelFlutuante::Ordenar => {
                    self.popup_da_barra(p, info, estreita)
                }
                _ => self.camada_painel(p, largura_coluna, painel),
            });
        }

        if self.quadro.aberto {
            let modal_content = ui::quadro::modal_quadro(&self.quadro).map(Msg::Quadro);
            let backdrop = ui::efeitos::janela("quadro", modal_content, 0.65);
            camadas.push(backdrop);
        }

        if self.roletas.aberto {
            let modal_content = ui::roleta::modal_roletas(&self.roletas).map(Msg::Roleta);
            let backdrop = ui::efeitos::janela("roleta", modal_content, 0.65);
            camadas.push(backdrop);
        }

        if self.xadrez_ajustes {
            camadas.push(ui::efeitos::janela_fechavel(
                "xadrez-ajustes",
                ui::xadrez::janela_ajustes(),
                0.65,
                Msg::Xadrez(ui::xadrez::XadrezMsg::Ajustes(false)),
            ));
        }

        if self.criador_enquete.aberto {
            let modal_content =
                ui::enquete::modal_criador_enquete(&self.criador_enquete).map(Msg::Enquete);
            let backdrop = ui::efeitos::janela("enquete", modal_content, 0.65);
            camadas.push(backdrop);
        }

        iced::widget::stack(camadas).into()
    }

    fn popup_de_sugestoes<'a>(
        &'a self,
        info: Option<&ui::conversa::InfoConversa<'a>>,
        avisos: &'a avisos::EstadoAvisos,
    ) -> Option<Element<'a, Msg>> {
        let i = info.filter(|_| !self.sugestoes_fechadas)?;
        let itens = ui::sugestoes::para(&self.rascunho, Some(i.conversa), i.meu_usuario);
        let ultima = itens.len().checked_sub(1)?;
        Some(ui::sugestoes::popup(
            &itens,
            self.sugestao.min(ultima),
            avisos,
        ))
    }

    /// The first person of the call with the Wordle open, by uid; the flag says
    /// whether I am playing (mine only shows while minimized).
    pub(crate) fn quem_joga(&self) -> Option<(Option<&str>, bool)> {
        if !self.na_chamada {
            return None;
        }
        let eu = self.wordle.is_some();
        let outro = self
            .pessoas
            .iter()
            .find(|p| p.no_wordle && !p.eu && !p.espectador);
        let quem = match outro {
            Some(p) => p,
            None if eu => self.pessoas.iter().find(|p| p.eu)?,
            None => return None,
        };
        Some((quem.uid.as_deref(), eu))
    }

    /// The game takes the stage; in a call the people go in a row underneath.
    fn area_do_jogo<'a>(
        &'a self,
        modo: ui::wordle::ModoWordle,
        membros: &'a [avisos::Membro],
        pessoas: Vec<ui::palco::PessoaNoPalco<'a>>,
    ) -> Element<'a, Msg> {
        let eu = self.meu_uid.as_deref();
        let xadrez = self
            .xadrez
            .as_ref()
            .filter(|x| x.modo != ui::wordle::ModoWordle::Minimizado);
        let mut col = Column::new();
        if let Some(p) = &self.praca {
            let plateia = self
                .pessoas
                .iter()
                .filter(|p| p.no_xadrez || p.eu)
                .filter_map(|p| membros.iter().find(|m| Some(&m.uid) == p.uid.as_ref()))
                .collect();
            col = col.push(ui::xadrez::tela_da_praca(
                p,
                ui::xadrez::Contexto {
                    conversa: &self.entrada.sala,
                    membros,
                    meu_uid: eu,
                    plateia,
                },
            ));
        } else if let Some(x) = xadrez {
            col = col.push(ui::xadrez::tela_jogo(x, membros, eu));
        } else if let Some(w) = &self.wordle {
            let grupo = w
                .estado
                .as_ref()
                .and_then(|e| self.wordle_grupo.get(&e.dia));
            col = col.push(ui::wordle::tela_jogo(w, grupo, eu));
        }
        if !pessoas.is_empty() {
            let altura = if modo == ui::wordle::ModoWordle::Expandido {
                112.0
            } else {
                72.0
            };
            col = col.push(container(ui::palco::fila(&pessoas, false, altura)).padding(8));
        }
        container(col)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(ui::palco::fundo())),
                ..Default::default()
            })
            .into()
    }

    /// O palco da chamada, quando há (ou vai haver) gente nela.
    fn palco<'a>(
        &'a self,
        info: Option<&ui::conversa::InfoConversa<'a>>,
        avisos: &'a avisos::EstadoAvisos,
    ) -> Option<Element<'a, Msg>> {
        let i = info?;
        let conv = i.conversa;
        // Jogo aberto (e não minimizado): ocupa o lugar do palco.
        if let Some(modo) = self.jogo_no_palco()
            && !self.na_chamada
        {
            return Some(self.area_do_jogo(modo, &conv.membros, Vec::new()));
        }
        let dentro = avisos.chamadas.get(&conv.id).cloned().unwrap_or_default();
        // Quem está fora vê só quem está dentro; os que estão tocando só
        // aparecem (apagados) para quem já está na chamada.
        let chamando: Vec<String> = if self.na_chamada {
            avisos
                .chamando
                .get(&conv.id)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|u| !dentro.contains(u))
                .collect()
        } else {
            Vec::new()
        };
        if dentro.is_empty() && !self.na_chamada {
            return None;
        }
        let mut pessoas: Vec<ui::palco::PessoaNoPalco<'a>> = Vec::new();
        for (uid, chamando) in dentro
            .iter()
            .map(|u| (u, false))
            .chain(chamando.iter().map(|u| (u, true)))
        {
            let Some(m) = conv.membros.iter().find(|m| &m.uid == uid) else {
                continue;
            };
            let sou_eu = m.usuario.is_some() && m.usuario.as_deref() == i.meu_usuario;
            let conexao = self
                .pessoas
                .iter()
                .find(|p| !p.espectador && p.uid.as_deref() == Some(m.uid.as_str()));
            pessoas.push(ui::palco::PessoaNoPalco {
                conversa: &conv.id,
                uid: &m.uid,
                nome: &m.name,
                usuario: m.usuario.as_deref(),
                avatar: m.avatar.as_deref(),
                falando: !chamando && conexao.is_some_and(|p| p.falando),
                mudo: if sou_eu {
                    self.mudo
                } else {
                    conexao.is_some_and(|p| p.mudo)
                },
                surdo: if sou_eu {
                    self.surdo
                } else {
                    conexao.is_some_and(|p| p.surdo)
                },
                calado: !sou_eu && conexao.is_some_and(|p| p.volume <= 0.0),
                chamando,
                com_camera: !chamando
                    && self.videos.iter().any(|v| {
                        !v.de_tela
                            && self
                                .pessoas
                                .iter()
                                .any(|p| p.id == v.dono && p.uid.as_deref() == Some(m.uid.as_str()))
                    }),
            });
        }
        // Jogo durante a chamada: modo apresentação, com as pessoas embaixo.
        if let Some(modo) = self.jogo_no_palco() {
            return Some(self.area_do_jogo(modo, &conv.membros, pessoas));
        }
        let atividade = self.quem_joga().map(|(uid, eu_estou)| {
            let m = conv.membros.iter().find(|m| Some(m.uid.as_str()) == uid);
            ui::palco::Atividade {
                uid: m.map_or("", |m| &m.uid),
                nome: m.map_or("Alguém", |m| &m.name),
                avatar: m.and_then(|m| m.avatar.as_deref()),
                eu_estou,
            }
        });
        let foco = self
            .video_fixado
            .as_ref()
            .and_then(|(d, t)| self.videos.iter().find(|v| v.dono == *d && v.de_tela == *t));
        Some(self.desenha_palco(pessoas, foco, atividade, false, None))
    }

    /// The video that is in a window of its own, while there is one to show.
    pub(crate) fn video_na_outra_janela(&self) -> Option<&Video> {
        let (dono, de_tela) = self.video_solto.as_ref()?;
        self.videos
            .iter()
            .find(|v| v.dono == *dono && v.de_tela == *de_tela)
            .filter(|_| {
                self.na_chamada
                    && (!*de_tela || self.assistindo.contains(&(dono.clone(), *de_tela)))
            })
    }

    pub(crate) fn palco_da_janela<'a>(&'a self, v: &'a Video, inteira: bool) -> Element<'a, Msg> {
        self.desenha_palco(Vec::new(), Some(v), None, true, Some(inteira))
    }

    fn desenha_palco<'a>(
        &'a self,
        pessoas: Vec<ui::palco::PessoaNoPalco<'a>>,
        foco: Option<&'a Video>,
        atividade: Option<ui::palco::Atividade<'a>>,
        tela_cheia: bool,
        na_janela: Option<bool>,
    ) -> Element<'a, Msg> {
        let pulso = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() % 2 == 0)
            .unwrap_or(false);
        ui::palco::Palco {
            pessoas,
            videos: &self.videos,
            na_chamada: self.na_chamada,
            barra: ui::palco::BarraDoPalco {
                mudo: self.mudo,
                mudo_forcado: self.mudo_forcado,
                camera: self.com_camera,
                apresentando: self.apresentando,
                menu_dispositivos_aberto: self.popup_voz_aberto,
                menu_atividades_aberto: self.painel == Some(PainelFlutuante::Atividades),
                menu_mais_aberto: self.painel == Some(PainelFlutuante::MaisPalco),
                menu_tela_aberto: self.painel == Some(PainelFlutuante::Tela),
                sons_abertos: self.painel == Some(PainelFlutuante::Sons),
            },
            pulso,
            est: ui::video::EstadoTransmissao {
                pessoas: &self.pessoas,
                meu_id: &self.meu_id,
                tela_cheia,
                assistindo: &self.assistindo,
                ocultar_propria: self.previa_propria_oculta,
                espectadores: self.espectadores_da_tela.len(),
                solto: self.video_solto.as_ref(),
                na_janela,
            },
            foco,
            atividade,
            altura_fixa: self.altura_palco.is_some(),
        }
        .desenha()
    }

    /// Barra de cima: nome da conversa, ligar, fixadas, adicionar pessoas,
    /// membros e busca. Fica acima de chat e membros (como no Discord).
    fn barra_superior<'a>(
        &'a self,
        info: Option<&ui::conversa::InfoConversa<'a>>,
        painel_aberto: bool,
        estreita: bool,
    ) -> Element<'a, Msg> {
        let topo = ui::conversa::cabecalho(
            &self.titulo,
            info,
            &ui::conversa::EstadoCabecalho {
                // The results take the place of the members.
                painel_aberto: painel_aberto && self.historico.achadas.is_none(),
                estreita,
                busca: &self.busca_chat,
                fixadas_abertas: self.painel == Some(PainelFlutuante::Fixadas),
                na_chamada: self.na_chamada,
            },
        );
        container(topo)
            .padding(if self.densidade == ui::layout::Densidade::Compacta {
                [0, 10]
            } else {
                [0, 16]
            })
            .width(Length::Fill)
            .into()
    }

    pub(crate) fn coluna_principal<'a>(
        &'a self,
        info: Option<&ui::conversa::InfoConversa<'a>>,
        avisos: &'a avisos::EstadoAvisos,
    ) -> (Option<Element<'a, Msg>>, Option<Chat<'a>>) {
        if let Some((dono, tela)) = &self.video_em_tela_cheia
            && let Some(v) = self
                .videos
                .iter()
                .find(|v| v.dono == *dono && v.de_tela == *tela)
        {
            return (
                Some(self.desenha_palco(Vec::new(), Some(v), None, true, None)),
                None,
            );
        }

        let jogo_aberto = self.jogo_no_palco().is_some();
        // How the stage and the chat share the height (nothing: stage as tall
        // as it needs).
        let partes = if jogo_aberto {
            Some((72, 28))
        } else if self.na_chamada && !self.videos.is_empty() {
            Some((3, 2))
        } else if self.quem_joga().is_some() {
            Some((2, 3))
        } else {
            None
        };
        let mut col_midia = Column::new();
        // Divider dragged: the stage has that height and the chat takes the rest.
        let altura_palco = self
            .altura_palco
            .filter(|_| self.na_chamada && !jogo_aberto);
        if let (Some((midia, _)), None) = (partes, altura_palco) {
            col_midia = col_midia.height(Length::FillPortion(midia));
        }
        let mut tem_midia = false;

        if let Some(p) = self.palco(info, avisos) {
            let p: Element<'a, Msg> = match altura_palco {
                Some(h) => container(p)
                    .center_y(Length::Fixed(h))
                    .width(Length::Fill)
                    .style(|_| container::Style {
                        background: Some(iced::Background::Color(ui::palco::fundo())),
                        ..Default::default()
                    })
                    .into(),
                None => p,
            };
            col_midia = col_midia.push(
                iced::widget::sensor(p)
                    .on_show(|t| Msg::PalcoMedido(t.height))
                    .on_resize(|t| Msg::PalcoMedido(t.height)),
            );
            if self.na_chamada && !jogo_aberto {
                col_midia = col_midia.push(divisoria_do_palco(self.arrasto_palco.is_some()));
            }
            tem_midia = true;
        }

        // Over the chat: a notice coming or going does not move what is read.
        let recados = [
            self.aviso
                .as_ref()
                .map(|a| ("aviso", aviso(a.clone(), Some(Msg::FechaAviso)))),
            self.falando_no_mudo.then(|| {
                let a = ui::voz::aviso_falando_no_mudo(self.mudo_forcado);
                ("aviso-mudo", a)
            }),
            self.aviso_eco.then(|| ("aviso-eco", ui::voz::aviso_eco())),
        ];
        let recados = Column::with_children(recados.into_iter().flatten().map(|(id, a)| {
            let a = iced::widget::opaque(ui::efeitos::entrada_de(id, a, (0.5, 0.0)));
            container(a).max_width(620).into()
        }))
        .spacing(6);

        let altura_chat = match (partes, altura_palco) {
            (Some((_, chat)), None) => Length::FillPortion(chat),
            _ => Length::Fill,
        };
        let mut col_chat = Column::new().height(Length::Fill);

        let mut mensagens = Column::new()
            .spacing(self.densidade.espacamento_mensagens())
            .padding(if self.densidade == ui::layout::Densidade::Compacta {
                [4, 0]
            } else {
                [16, 0]
            });
        if self.historico.mais {
            mensagens = mensagens.push(ui::historico::carregando());
        } else if self.historico_chegou {
            mensagens = mensagens.push(ui::conversa::comeco(info, &self.titulo));
        }
        let nomes = ui::mencao::nomes_de(info.map(|i| i.conversa));
        let mut anterior: Option<(&str, i64)> = None;
        for m in &self.mensagens {
            if anterior.is_none_or(|(_, ts)| !ui::conversa::mesmo_dia(ts, m.ts)) {
                mensagens = mensagens.push(ui::conversa::separador_de_dia(m.ts));
                anterior = None;
            }
            if Some(&m.id) == self.primeira_nao_lida_id.as_ref() {
                mensagens = mensagens.push(ui::chat::divisor_nao_lidas());
            }
            if let Some(tipo) = &m.sistema {
                // "X não atendeu" não aparece mais (só o "Você perdeu…" de quem perdeu).
                if tipo == "perdida" {
                    continue;
                }
                mensagens = mensagens.push(ui::efeitos::linha_com_hover(
                    &format!("msg-{}", m.id),
                    ui::conversa::linha_de_sistema(
                        tipo,
                        &m.texto,
                        m.ts,
                        &m.extra,
                        self.meu_uid.as_deref(),
                    ),
                ));
                // Mensagem de sistema quebra a sequência de uma mesma pessoa.
                anterior = Some(("", m.ts));
                continue;
            }
            // Mensagens seguidas da mesma pessoa em até 5 minutos se juntam
            // sob um cabeçalho só, como no Discord.
            let junta = m.resposta_a.is_none()
                && anterior.is_some_and(|(a, ts)| a == m.autor && m.ts - ts < 5 * 60 * 1000);
            let foto = m
                .uid
                .as_deref()
                .and_then(|u| {
                    info.and_then(|i| i.conversa.membros.iter().find(|x| x.uid == u))
                        .and_then(|x| x.avatar.as_deref())
                })
                .or_else(|| {
                    self.pessoas
                        .iter()
                        .find(|p| p.uid.is_some() && p.uid == m.uid)
                        .and_then(|p| p.avatar.as_deref())
                });
            mensagens = mensagens.push(self.linha_de_mensagem(m, !junta, foto, &nomes, info));
            anterior = Some((&m.autor, m.ts));
        }
        for e in self.enviando.iter().filter(|e| e.demora()) {
            mensagens = mensagens.push(ui::chat::mensagem_enviando(&e.texto));
        }
        mensagens = mensagens.extend(ui::envio::cartoes(&self.entrada.sala));

        // What is above the text inside the message box: whisper, edit, reply, file.
        let mut barras = Column::new();
        if !self.sussurro_alvos.is_empty() {
            let presentes = self
                .pessoas
                .iter()
                .filter(|p| !p.eu && self.sussurro_alvos.iter().any(|a| a.mesma_pessoa(p)))
                .count();
            barras = barras.push(ui::chat::barra_sussurro(
                &self.sussurro_alvos,
                presentes,
                self.erro_sussurro.as_deref(),
            ));
        }
        if self.editando.is_some() {
            barras = barras.push(ui::chat::barra_edicao());
        }
        if let Some(resp) = &self.resposta_pendente {
            barras = barras.push(ui::chat::barra_resposta(resp));
        }
        if !self.imagens_pendentes.is_empty() {
            barras = barras.push(ui::anexos::cartoes(&self.imagens_pendentes));
        }
        let mut nomes_digitando: Vec<&str> = self
            .digitando_remotos
            .values()
            .map(|(n, _)| n.as_str())
            .collect();
        nomes_digitando.sort_unstable();
        nomes_digitando.dedup();

        let digitando = ui::chat::texto_digitando(&nomes_digitando).map(ui::chat::barra_digitando);

        let placeholder = if self.editando.is_some() {
            "Editar mensagem...".to_string()
        } else if let Some(r) = &self.resposta_pendente {
            format!("Respondendo a {}...", r.autor)
        } else if !self.sussurro_alvos.is_empty() {
            format!(
                "Sussurrando para {}...",
                self.sussurro_alvos
                    .iter()
                    .map(|a| a.nome.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else {
            let arroba = if self.entrada.sala.starts_with("dm_") {
                "@"
            } else {
                ""
            };
            format!("Conversar em {arroba}{}", self.titulo)
        };

        let vazio = self.rascunho.is_empty();
        let sugerindo = !self.sugestoes_fechadas
            && !ui::sugestoes::para(
                &self.rascunho,
                info.map(|i| i.conversa),
                info.and_then(|i| i.meu_usuario),
            )
            .is_empty();
        let campo = ui::selecionavel::campo(
            "chat-rascunho-input",
            &placeholder,
            &self.campo,
            &self.rascunho,
            &nomes,
            move |k| tecla_do_campo(k, vazio, sugerindo),
        );

        let dx = anim::balanco("botao-gif") * 16.0;
        let gif_aberto = self.painel == Some(PainelFlutuante::Gif);
        // Drawn like the other icons: a filled shape with the letters cut out.
        let botao_gif = button(
            container(
                container(
                    text("GIF")
                        .size(10)
                        .font(negrito())
                        .color(tema::cores().elevado),
                )
                .center_x(24)
                .center_y(20)
                .style(move |_| container::Style {
                    background: Some(iced::Background::Color(if gif_aberto {
                        tema::cores().texto
                    } else {
                        tema::cores().texto_medio
                    })),
                    border: iced::border::rounded(5),
                    ..Default::default()
                }),
            )
            .center(Length::Fill),
        )
        .width(36)
        .height(36)
        .padding(iced::Padding::ZERO.left(dx.max(0.0)).right((-dx).max(0.0)))
        .style(tema::botao_icone(gif_aberto, false))
        .on_press(Msg::AlternaPainelGif);
        let botao_gif = ui::efeitos::com_hover("botao-gif", botao_gif);

        // Com o popup aberto, a dica sairia em cima dele (como na barra da chamada).
        let mais_aberto = self.painel == Some(PainelFlutuante::Mais);
        let botao_mais = botao_icone(
            icones::mais(),
            mais_aberto,
            false,
            Some(Msg::AlternaMenuMais),
        );
        let botao_mais = if mais_aberto {
            botao_mais
        } else {
            crate::ui::efeitos::com_dica(
                botao_mais,
                "Anexar e mais",
                iced::widget::tooltip::Position::Top,
            )
        };
        let emoji_aberto = self.painel == Some(PainelFlutuante::Emoji);
        let botao_emoji = ui::efeitos::botao_icone_anim(
            "botao-emoji",
            icones::smile(),
            emoji_aberto,
            false,
            Some(Msg::AlternaMenuEmoji),
            ui::efeitos::Efeito::EmojiAleatorio,
        );
        let botao_emoji = if emoji_aberto {
            botao_emoji
        } else {
            crate::ui::efeitos::com_dica(botao_emoji, "Emoji", iced::widget::tooltip::Position::Top)
        };
        let atividades_abertas = self.painel == Some(PainelFlutuante::Atividades);
        let botao_atividades = botao_icone(
            icones::atividades(),
            atividades_abertas,
            false,
            Some(Msg::AlternaMenuAtividades),
        );
        let botao_atividades = if atividades_abertas {
            botao_atividades
        } else {
            crate::ui::efeitos::com_dica(
                botao_atividades,
                "Atividades",
                iced::widget::tooltip::Position::Top,
            )
        };
        let mut botoes = row![].spacing(4).align_y(Alignment::Center);
        let restam = ui::chat::letras_que_restam(&self.rascunho);
        if restam <= 200 {
            let c = tema::cores();
            let cor = if restam < 0 { c.perigo } else { c.texto_medio };
            botoes = botoes.push(container(text(restam).size(12).color(cor)).padding([0, 6]));
        }
        if self.gif_ativo && self.sussurro_alvos.is_empty() {
            botoes = botoes.push(botao_gif);
        }
        // Measures taken from Discord: 58 px tall with one line, the text on the
        // same column as the messages, the icons 40 px apart.
        let envio = row![
            container(botao_mais).center_x(40).padding([10, 0]),
            container(campo)
                .width(Length::Fill)
                .padding(iced::Padding::from([17, 0]).left(16)),
            container(botoes.push(botao_emoji).push(botao_atividades)).padding([10, 0]),
        ]
        .padding(iced::Padding::ZERO.left(8).right(10));
        let envio = container(column![barras, envio]).clip(true).style(|_| {
            let c = tema::cores();
            container::Style {
                background: Some(iced::Background::Color(c.elevado)),
                border: iced::Border {
                    color: tema::mistura(c.elevado, c.texto, 0.06),
                    width: 1.0,
                    radius: tema::RAIO.into(),
                },
                ..Default::default()
            }
        });
        let area_envio = container(envio).padding(iced::Padding::from(8).top(0));

        col_chat = col_chat
            .push(iced::widget::stack![
                // A short conversation sits on the field, not under the header.
                container(
                    scrollable(ui::fluido::empurra(
                        ui::historico::id_do_chat(&self.entrada.sala),
                        mensagens
                    ))
                    .id(ui::historico::ID_ROLAGEM)
                    .anchor_bottom()
                    .on_scroll(|v| { Msg::Historico(ui::historico::HistoricoMsg::Rolou(v)) })
                    .style(tema::rolagem)
                )
                .height(Length::Fill)
                .align_y(Alignment::End),
                container(recados).center_x(Length::Fill).padding([10, 16]),
                // Over the messages: opening it does not move the chat.
                container(
                    Column::new()
                        .spacing(4)
                        .extend(
                            (self.nao_lidas > 0)
                                .then(|| ui::chat::pilula_nao_lidas(self.nao_lidas))
                        )
                        .extend(if self.nao_lidas == 0 {
                            self.barra_do_presente()
                        } else {
                            None
                        })
                        .extend(self.popup_de_sugestoes(info, avisos)),
                )
                .height(Length::Fill)
                .align_y(Alignment::End)
                .padding(iced::Padding::from([0, 16]).bottom(4)),
            ])
            // Always there, so the field does not jump when somebody types.
            .push(
                container(Column::new().extend(digitando))
                    .height(24)
                    .align_y(Alignment::Center)
                    .padding([0, 24]),
            )
            .push(area_envio);

        if self.jogo_no_palco() == Some(ui::wordle::ModoWordle::Expandido) {
            return (Some(col_midia.into()), None);
        }
        (
            tem_midia.then(|| col_midia.into()),
            Some((col_chat.into(), altura_chat)),
        )
    }

    /// The text of a message, each block drawn in its own way.
    fn blocos_da_mensagem<'a>(
        &'a self,
        m: &'a Mensagem,
        tipos: &'a [ui::marcacao::Tipo],
        nomes: &ui::mencao::Nomes,
    ) -> Vec<Element<'a, Msg>> {
        use ui::marcacao::Tipo;
        let c = tema::cores();
        let ultimo = tipos.len().saturating_sub(1);
        let mut v: Vec<Element<'a, Msg>> = Vec::with_capacity(tipos.len());
        for (idx, tipo) in tipos.iter().enumerate() {
            let chave = format!("{}#{idx}", m.id);
            let Some(sel) = self.selecionaveis.get(&chave) else {
                continue;
            };
            let (tamanho, cor) = match tipo {
                Tipo::Titulo(1) => (24.0, c.texto),
                Tipo::Titulo(2) => (20.0, c.texto),
                Tipo::Miudo => (12.0, c.texto_fraco),
                Tipo::Codigo { .. } => (13.0, c.texto),
                Tipo::Texto if tipos.len() == 1 && ui::chat::so_emoji(&sel.texto) => {
                    (44.0, c.texto)
                }
                _ => (tema::TEXTO_CHAT, c.texto),
            };
            let texto = ui::selecionavel::vista(&chave, sel, tamanho, cor, nomes);
            let texto = match tipo {
                Tipo::Codigo { linguagem } => {
                    ui::chat::renderiza_bloco_codigo(linguagem, &sel.texto, texto)
                }
                Tipo::Citacao => iced::widget::stack![
                    container(texto).padding(iced::Padding::ZERO.left(16)),
                    container(space().width(4).height(Length::Fill)).style(move |_| {
                        container::Style {
                            background: Some(tema::mistura(c.forte, c.texto, 0.16).into()),
                            border: iced::Border::default().rounded(2),
                            ..Default::default()
                        }
                    }),
                ]
                .into(),
                Tipo::Titulo(_) => container(texto)
                    .padding(iced::Padding::ZERO.top(if idx == 0 { 0 } else { 8 }))
                    .into(),
                _ => texto,
            };
            let editada = m.editada_em.is_some() && idx == ultimo;
            v.push(match tipo {
                Tipo::Codigo { .. } if editada => {
                    column![texto, ui::chat::tag_editada()].spacing(2).into()
                }
                _ if editada => row![texto, ui::chat::tag_editada()]
                    .align_y(Alignment::End)
                    .into(),
                _ => texto,
            });
        }
        v
    }

    pub(crate) fn linha_de_mensagem<'a>(
        &'a self,
        m: &'a Mensagem,
        cabecalho: bool,
        foto: Option<&'a str>,
        nomes: &ui::mencao::Nomes,
        info: Option<&ui::conversa::InfoConversa<'a>>,
    ) -> Element<'a, Msg> {
        if m.extra.app.as_deref() == Some("wordle") {
            return ui::efeitos::linha_com_hover(
                &format!("msg-{}", m.id),
                container(ui::wordle::mensagem_app(
                    m,
                    m.extra
                        .wordle_dia
                        .as_deref()
                        .and_then(|d| self.wordle_grupo.get(d)),
                    info.zip(m.extra.quem.as_deref())
                        .and_then(|(i, q)| i.conversa.membros.iter().find(|x| x.name == q)),
                ))
                .padding(iced::Padding::from([0, 16]).top(16))
                .width(Length::Fill)
                .into(),
            );
        }
        if m.extra.app.as_deref() == Some("xadrez") {
            return ui::efeitos::linha_com_hover(
                &format!("msg-{}", m.id),
                container(ui::xadrez::mensagem_app(
                    m,
                    info.map_or(&[], |i| i.conversa.membros.as_slice()),
                    self.meu_uid.as_deref(),
                    self.xadrez.as_ref().map(|x| x.id.as_str()),
                ))
                .padding(iced::Padding::from([0, 16]).top(16))
                .width(Length::Fill)
                .into(),
            );
        }
        let eh_minha = ui::chat::eh_minha_mensagem(m, &self.entrada.nome, self.meu_uid.as_deref());
        let mut corpo = Column::new().spacing(4);
        // A reply already brings its own space above.
        let topo = if !cabecalho {
            0.0
        } else if m.resposta_a.is_some() {
            4.0
        } else {
            16.0
        };
        if cabecalho {
            let mut linha_topo = row![];
            if m.sussurro {
                linha_topo = linha_topo.push(ui::chat::marca_sussurro(&m.sussurro_para, eh_minha));
            }
            linha_topo = linha_topo
                .push({
                    let id_nome = format!("nome-{}", m.id);
                    let t = anim::t(&id_nome);
                    let cor = tema::mistura(tema::texto_forte(), iced::Color::WHITE, t);
                    ui::efeitos::com_hover(
                        &id_nome,
                        button(ui::nome::nome_de(
                            m.uid.as_deref().unwrap_or(""),
                            &m.autor,
                            16.0,
                            cor,
                            tema::media(),
                        ))
                        .padding(0)
                        .style(tema::botao_transparente)
                        .on_press(Msg::AbrePrevia {
                            uid: m.uid.clone(),
                            nome: m.autor.clone(),
                            app: false,
                        }),
                    )
                })
                .push(ui::texto_sel::texto_sel(
                    ui::conversa::quando(m.ts),
                    12.0,
                    tema::texto_apagado(),
                ))
                .spacing(8)
                // With the space of the column: 22 px from name to text.
                .height(18)
                .align_y(Alignment::Center);

            corpo = corpo.push(linha_topo);
        }
        if m.extra.encaminhada_de.is_some() {
            let c = tema::cores();
            corpo = corpo.push(
                row![
                    ui::efeitos::ico(icones::encaminhar(), 13.0, c.texto_fraco),
                    text("Encaminhada").size(12).style(fraco),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        // Older apps send the command along with the poll.
        if !m.texto.is_empty() && m.enquete.is_none() {
            match self.blocos.get(&m.id) {
                Some((_, tipos)) => {
                    corpo = corpo.extend(self.blocos_da_mensagem(m, tipos, nomes));
                }
                None => {
                    corpo = corpo.push(ui::chat::renderiza_texto_com_links(
                        &m.texto,
                        m.editada_em.is_some(),
                    ));
                }
            }
        } else if m.editada_em.is_some() {
            corpo = corpo.push(ui::chat::tag_editada());
        }
        if m.gif.is_none() {
            corpo = corpo.extend(ui::previa_link::cartoes(&m.texto));
        }
        if let Some(a) = &m.extra.arquivo {
            corpo = corpo.push(card_de_arquivo(a));
        }
        if let Some(h) = self.imagens.get(&m.id) {
            // GIF: o quadro do momento (ou o primeiro, parado, no modo "só com
            // o mouse em cima"); imagem comum: ela mesma.
            let chave_gif = crate::gifanim::chave_mensagem(&m.id);
            let quadro = crate::gifanim::quadro_atual(&chave_gif)
                .or_else(|| crate::gifanim::quadro_parado(&chave_gif))
                .unwrap_or_else(|| h.clone());
            let img_elem = image(quadro)
                .width(Length::Shrink)
                .height(Length::Shrink)
                .content_fit(iced::ContentFit::ScaleDown)
                .border_radius(tema::RAIO);
            // Hover: outline; pressed: the selection color, like selected text.
            let (hover, pressionada) = (
                crate::gifanim::em_hover(&chave_gif),
                crate::gifanim::pressionada(&chave_gif),
            );
            let c = tema::cores();
            let realce =
                container(space().width(Length::Fill).height(Length::Fill)).style(move |_| {
                    container::Style {
                        background: pressionada.then_some(iced::Background::Color(iced::Color {
                            a: 0.35,
                            ..c.destaque
                        })),
                        border: iced::Border {
                            color: if hover || pressionada {
                                c.destaque
                            } else {
                                iced::Color::TRANSPARENT
                            },
                            width: 2.0,
                            radius: tema::RAIO.into(),
                        },
                        ..Default::default()
                    }
                });
            // The largest a picture gets in the chat; a click shows all of it.
            let img_elem = container(iced::widget::stack![img_elem, realce])
                .max_width(550)
                .max_height(350);
            let img_elem = iced::widget::mouse_area(img_elem)
                .on_enter(Msg::HoverGif(Some(chave_gif.clone())))
                .on_exit(Msg::HoverGif(None));
            // Clique abre a prévia grande no próprio app (GIF e imagem).
            let titulo = if m.gif.is_some() { "GIF" } else { "Imagem" };
            corpo = corpo.push(
                container(
                    img_elem
                        .interaction(iced::mouse::Interaction::Pointer)
                        .on_press(Msg::PressionaImagem(chave_gif))
                        .on_release(Msg::AbreImagemMensagem {
                            id: m.id.clone(),
                            titulo: format!("{titulo} de {}", m.autor),
                        })
                        .on_right_press(Msg::AbreMenuImagem(m.id.clone())),
                )
                // Pictures sent together do not touch.
                .padding([2, 0]),
            );
        } else if let Some(g) = &m.gif {
            corpo = corpo.push(ui::chat::gif_carregando(g));
        }
        if let Some(enq) = &m.enquete {
            let minha_chave =
                ui::chat::minha_chave_voto(&self.entrada.nome, self.meu_uid.as_deref());
            corpo = corpo.push(ui::enquete::cartao(
                &m.id,
                enq,
                &m.votos,
                &minha_chave,
                self.votando.get(&m.id),
            ));
        }
        if let Some(reacoes) =
            ui::chat::barra_reacoes_mensagem(&m.id, &m.reacoes, &self.entrada.nome)
        {
            corpo = corpo.push(reacoes);
        }
        if self.seletor_reacao.as_deref() == Some(&m.id) {
            corpo = corpo.push(ui::chat::seletor_rapido_emoji(&m.id));
        }
        let me_mencionou = ui::chat::citou_voce(
            m,
            &self.entrada.nome,
            self.entrada.usuario.as_deref(),
            self.meu_uid.as_deref(),
        );
        let mut cont = container(corpo)
            .padding(iced::Padding {
                top: topo,
                bottom: if m.sussurro { 4.0 } else { 0.0 },
                left: if m.sussurro { 8.0 } else { 0.0 },
                right: if m.sussurro { 8.0 } else { 0.0 },
            })
            .width(Length::Fill);

        if m.sussurro {
            cont = cont.style(tema::destaque_sussurro);
        }
        // Coluna do avatar (40px): a foto no primeiro da sequência, vazio nos
        // seguintes, para o texto alinhar.
        let lateral: Element<'a, Msg> = if cabecalho {
            container(
                button(ui::avatar::avatar(
                    foto,
                    m.uid.as_deref().unwrap_or(&m.autor),
                    &m.autor,
                    40.0,
                    None,
                    tema::cores().fundo,
                ))
                .padding(0)
                .style(tema::botao_transparente)
                .on_press(Msg::AbrePrevia {
                    uid: m.uid.clone(),
                    nome: m.autor.clone(),
                    app: false,
                }),
            )
            .padding(iced::Padding {
                top: topo + 2.0,
                ..Default::default()
            })
            .into()
        } else {
            // The time, while the mouse is on the message.
            let hora = ui::conversa::hora(m.ts);
            container(
                text(hora)
                    .size(11)
                    .color(if anim::dentro(&format!("msg-{}", m.id)) {
                        tema::texto_apagado()
                    } else {
                        iced::Color::TRANSPARENT
                    }),
            )
            .width(40)
            .align_x(Alignment::End)
            .padding(iced::Padding::ZERO.top(topo + 4.0))
            .into()
        };
        let id_hover = format!("msg-{}", m.id);
        let c = tema::cores();
        let t = anim::t(&id_hover);
        let destaque = self.historico.destaque(&m.id);
        let linha =
            // Altura mínima de 24: cabe a barra de hover (que fica por cima da
            // linha) sem afastar as mensagens seguidas.
            container(
                Column::new()
                    .extend(m.resposta_a.as_ref().map(|r| {
                        let de = info.and_then(|i| {
                            i.conversa.membros.iter().find(|x| x.name == r.autor)
                        });
                        container(ui::chat::citacao_resposta(r, de))
                            .padding(iced::Padding::ZERO.top(if cabecalho { 12 } else { 4 }))
                            .into()
                    }))
                    .push(row![lateral, cont, space().height(24)].spacing(16)),
            )
            .id(ui::historico::id_da_linha(&m.id))
            .style(move |_| {
                // Menção a mim: a linha inteira (avatar incluso) com fundo
                // âmbar suave e uma faixa à esquerda, como no Discord.
                let fundo = if destaque > 0.0 {
                    Some(tema::mistura(c.fundo, c.destaque, 0.28 * destaque))
                } else if me_mencionou {
                    Some(tema::mistura(
                        tema::mistura(c.fundo, c.alerta, 0.09),
                        c.texto,
                        0.05 * t,
                    ))
                } else {
                    (t > 0.01).then(|| tema::veu(c.texto, 0.03 * t))
                };
                container::Style {
                    background: fundo.map(iced::Background::Color),
                    border: iced::Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .padding(iced::Padding {
                left: 16.0,
                right: 16.0,
                bottom: if me_mencionou { 4.0 } else { 0.0 },
                ..Default::default()
            });
        let linha: Element<'a, Msg> = if me_mencionou {
            let faixa =
                container(space().width(2).height(Length::Fill)).style(move |_| container::Style {
                    background: Some(iced::Background::Color(c.alerta)),
                    ..Default::default()
                });
            iced::widget::stack![linha, faixa].into()
        } else {
            linha.into()
        };
        // Always a two-layer stack: switching between a stack and a plain row on
        // hover rebuilt the widget tree of the whole message, which dropped text
        // selections and the link hover.
        let barra: Element<'a, Msg> = if anim::dentro(&id_hover) {
            container(ui::mensagem::barra_hover(&m.id, &m.autor, &m.texto))
                .width(Length::Fill)
                .align_x(Alignment::End)
                .padding(iced::Padding {
                    right: 8.0,
                    ..Default::default()
                })
                .into()
        } else {
            space().into()
        };
        let conteudo: Element<'a, Msg> = iced::widget::stack![linha, barra].into();
        crate::ui::paira::paira(
            id_hover,
            iced::widget::mouse_area(conteudo).on_right_press(Msg::AbreMenuMensagem(m.id.clone())),
        )
    }
}

/// Cartão de um arquivo anexado: ícone, nome, tamanho e botão de baixar.
pub(crate) fn card_de_arquivo<'a>(a: &'a sala::ArquivoMsg) -> Element<'a, Msg> {
    let c = tema::cores();
    let baixar = button(ui::efeitos::ico(icones::baixar(), 18.0, c.texto_medio))
        .padding(8)
        .style(tema::botao_icone(false, false))
        .on_press(Msg::BaixaArquivo {
            id: a.id.clone(),
            nome: a.nome.clone(),
        });
    container(
        row![
            ui::efeitos::ico(icones::arquivo(), 30.0, c.destaque),
            column![
                text(&a.nome).size(14).font(negrito()),
                text(ui::chat::tamanho_legivel(a.tam)).size(12).style(fraco),
            ]
            .spacing(2)
            .width(Length::Fill),
            ui::efeitos::com_dica(baixar, "Baixar", iced::widget::tooltip::Position::Top),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding(12)
    .max_width(420)
    .style(ui::envio::cartao_estilo)
    .into()
}

/// The bar between the call stage and the chat: drag to resize the stage,
/// double click to go back to its natural size (like Discord).
fn divisoria_do_palco<'a>(arrastando: bool) -> Element<'a, Msg> {
    let id = "divisoria-palco";
    let t = if arrastando { 1.0 } else { crate::anim::t(id) };
    let c = tema::cores();
    let barra = container(space().width(Length::Fill).height(2)).style(move |_| container::Style {
        background: Some(iced::Background::Color(tema::mistura(
            c.borda, c.destaque, t,
        ))),
        ..Default::default()
    });
    ui::efeitos::com_hover(
        id,
        iced::widget::mouse_area(container(barra).padding([3, 0]).width(Length::Fill))
            .interaction(iced::mouse::Interaction::ResizingVertically)
            .on_press(Msg::ArrastaPalco)
            .on_double_click(Msg::RestauraPalco),
    )
}

/// What the message field does with a key before the editor's own bindings.
/// `None` leaves the key to the rest of the app.
fn tecla_do_campo(
    k: iced::widget::text_editor::KeyPress,
    vazio: bool,
    sugerindo: bool,
) -> Option<iced::widget::text_editor::Binding<Msg>> {
    use iced::keyboard::{Key, key::Named};
    use iced::widget::text_editor::{Binding, Status};
    if !matches!(k.status, Status::Focused { .. }) {
        return None;
    }
    match k.key.as_ref() {
        Key::Named(Named::Enter) if k.modifiers.shift() => Some(Binding::Enter),
        Key::Named(Named::Enter) => Some(Binding::Custom(Msg::EnviaChat)),
        Key::Named(Named::Escape | Named::Tab) => None,
        Key::Named(Named::ArrowUp | Named::ArrowDown) if sugerindo => None,
        Key::Named(Named::ArrowUp) if vazio => Some(Binding::Custom(Msg::EditaUltima)),
        Key::Character("v" | "V") if k.modifiers.command() && !k.modifiers.alt() => {
            Some(Binding::Custom(Msg::PedeColar))
        }
        _ => Binding::from_key_press(k),
    }
}
