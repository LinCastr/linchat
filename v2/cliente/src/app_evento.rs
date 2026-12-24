//! `App::evento_da_sala`: reage aos eventos do ator de rede.

use super::*;

impl App {
    /// `em_fundo`: the event is for the call running behind another screen.
    fn evento_da_sala(&mut self, ev: Evento, em_fundo: bool) -> Task<Msg> {
        let s = match (&mut self.tela, &mut self.chamada_ativa) {
            (_, Some(c)) if em_fundo => c,
            (Tela::Sala(s), _) if !em_fundo => s,
            _ => return Task::none(),
        };
        match ev {
            Evento::Pronta(tx) => {
                let ptt_ativo = s.ptt.ativo;
                s.comandos = Some(tx);
                s.manda(Comando::PttConfigurado { ativo: ptt_ativo });
                if let Some(atv) = &self.atividade_atual {
                    s.manda(Comando::TrocarAtividade(Some(atv.clone())));
                }
            }
            Evento::PttTransmitindo(t) => s.ptt_transmitindo = t,
            Evento::Entrou { meu_id } => {
                s.meu_id = meu_id;
                if self.ligar_ao_abrir.as_deref() == Some(s.entrada.sala.as_str()) {
                    let id = s.entrada.sala.clone();
                    self.ligar_ao_abrir = None;
                    if let Some(tx) = &self.avisos_cmd {
                        let _ = tx.send(avisos::Comando::Ligar(id));
                    }
                    s.manda(sala::Comando::EntrarNaChamada);
                }
                if let Some((_, texto)) = self
                    .enviar_ao_abrir
                    .take_if(|(id, _)| *id == s.entrada.sala)
                {
                    s.manda_texto(texto);
                }
            }
            Evento::Pessoas(p) => {
                if let Some(eu) = p.iter().find(|x| x.eu)
                    && eu.uid.is_some()
                {
                    s.meu_uid = eu.uid.clone();
                }
                let ids: std::collections::HashSet<&str> =
                    p.iter().map(|x| x.id.as_str()).collect();
                s.digitando_remotos
                    .retain(|id, _| ids.contains(id.as_str()));
                if self.prefs_conversas.sons_de_retorno
                    && let Some(r) =
                        som::retorno_de_transmissao_alheia(&s.pessoas, &p).or_else(|| {
                            s.na_chamada
                                .then(|| som::retorno_de_chegada(&s.pessoas, &p))
                                .flatten()
                        })
                {
                    som::toca_retorno(r, self.prefs_conversas.volume_efeitos);
                }
                s.espectadores_da_tela
                    .retain(|n| p.iter().any(|x| &x.nome == n));
                s.pessoas = p;
            }
            Evento::AlguemAssiste { nome, ativo } => {
                if ativo {
                    s.espectadores_da_tela.insert(nome.clone());
                } else {
                    s.espectadores_da_tela.remove(&nome);
                }
                if ativo && s.apresentando {
                    s.aviso_cutucada = Some(ui::reacao::AvisoCutucada {
                        texto: format!("{nome} está assistindo sua transmissão."),
                        tempo_restante_ms: 2500,
                    });
                }
                if self.prefs_conversas.sons_de_retorno && s.apresentando {
                    let r = if ativo {
                        som::Retorno::AlguemAssiste
                    } else {
                        som::Retorno::AlguemParouDeAssistir
                    };
                    som::toca_retorno(r, self.prefs_conversas.volume_efeitos);
                }
            }
            Evento::Historico(h, mais) => {
                // After a reconnection, what was already loaded above stays.
                let emenda = h
                    .first()
                    .and_then(|p| s.mensagens.iter().position(|m| m.id == p.id));
                match emenda {
                    Some(i) => {
                        s.mensagens.truncate(i);
                        s.mensagens.extend(h);
                    }
                    None => {
                        s.mensagens = h;
                        s.historico.mais = mais;
                    }
                }
                if !std::mem::replace(&mut s.historico_chegou, true) && !em_fundo {
                    ui::efeitos::trocou("conversa");
                }
                // Divisor "novas" no ponto onde a pessoa parou.
                let n = std::mem::take(&mut s.novas_ao_abrir);
                if n > 0 {
                    s.primeira_nao_lida_id =
                        primeira_nao_lida(&s.mensagens, n, s.meu_uid.as_deref());
                }
                if !em_fundo {
                    return s.prepara_mensagens();
                }
            }
            Evento::Chat(m) => {
                let eh_minha =
                    ui::chat::eh_minha_mensagem(&m, &s.entrada.nome, s.meu_uid.as_deref());

                if !eh_minha {
                    if !s.janela_focada {
                        s.nao_lidas += 1;
                        if s.primeira_nao_lida_id.is_none() {
                            s.primeira_nao_lida_id = Some(m.id.clone());
                        }
                    }
                    // Menção e mensagem comum notificam pelo canal de avisos
                    // (respeita silêncio e preferências); sussurro não passa por lá.
                    if m.sussurro {
                        let (titulo, corpo) = ui::chat::prepara_notificacao_chat(
                            ui::chat::TipoNotificacaoChat::Sussurro,
                            &s.entrada.sala,
                            &m.autor,
                            &m.texto,
                            m.imagem.is_some(),
                            m.gif.is_some(),
                            m.enquete.is_some(),
                        );
                        notifica::mostra(notifica::Notificacao {
                            titulo,
                            corpo,
                            foto: None,
                            alvo: notifica::Alvo::Conversa(s.entrada.sala.clone()),
                            discreta: false,
                        });
                    }
                }
                let dia_wordle = (m.extra.app.as_deref() == Some("wordle"))
                    .then(|| m.extra.wordle_dia.clone())
                    .flatten();
                let rolagem = if em_fundo {
                    Task::none()
                } else {
                    s.acompanha(eh_minha)
                };
                s.mensagens.push(*m);
                // Too many only weigh on the screen; scrolling up brings them back.
                if s.mensagens.len() > 500 && (em_fundo || s.historico.no_fim()) {
                    s.mensagens.drain(..100);
                    s.historico.mais = true;
                }
                if em_fundo {
                    return Task::none(); // Loaded when the person comes back.
                }
                let imagens = s.indexa_imagens();
                return match dia_wordle {
                    Some(d) => Task::batch([
                        rolagem,
                        imagens,
                        Task::done(Msg::Wordle(ui::wordle::WordleMsg::CarregaGrupo(Some(d)))),
                    ]),
                    None => Task::batch([rolagem, imagens]),
                };
            }
            Evento::MensagemEditada {
                id,
                texto,
                editada_em,
                mencoes,
                mencoes_uids,
            } => {
                if let Some(m) = s.mensagens.iter_mut().find(|m| m.id == id) {
                    m.texto = texto;
                    m.editada_em = Some(editada_em);
                    m.mencoes = mencoes;
                    m.mencoes_uids = mencoes_uids;
                }
                if !em_fundo {
                    return s.indexa_imagens();
                }
            }
            Evento::MensagemApagada(id) => {
                s.mensagens.retain(|m| m.id != id);
                s.imagens.remove(&id);
                if s.editando.as_ref().map(|e| &e.id) == Some(&id) {
                    s.editando = None;
                    s.rascunho.clear();
                }
            }
            Evento::Fixadas(ids) => {
                s.fixadas = ids;
                if s.painel == Some(PainelFlutuante::Fixadas) {
                    return s.pede_fixadas();
                }
            }
            Evento::Digitando {
                de,
                nome,
                digitando,
            } => {
                if digitando {
                    s.digitando_remotos.insert(
                        de,
                        (
                            nome,
                            std::time::Instant::now() + std::time::Duration::from_secs(6),
                        ),
                    );
                } else {
                    s.digitando_remotos.remove(&de);
                }
            }
            Evento::ReacoesAtualizadas { id, reacoes } => {
                if let Some(m) = s.mensagens.iter_mut().find(|m| m.id == id) {
                    m.reacoes = reacoes;
                }
            }
            Evento::Voto { id, votos } => {
                if let Some(m) = s.mensagens.iter_mut().find(|m| m.id == id) {
                    if let Some(e) = &m.enquete {
                        // The bars slide from where they were.
                        let v = s.votando.entry(id.clone()).or_default();
                        v.antes = ui::enquete::fracoes(e, &m.votos);
                        ui::enquete::anima(&id);
                    }
                    m.votos = votos;
                }
            }
            // Quadro de tela que chega depois do fim (estava na fila) recriaria a
            // caixa com a imagem parada.
            Evento::Quadro(q) if q.de_tela && !apresentando(&s.pessoas, &q.dono) => {}
            // Same for the camera: a late frame after it was turned off kept the
            // last image on screen.
            Evento::Quadro(q) if !q.de_tela && !com_camera(&s.pessoas, &q.dono) => {}
            Evento::Quadro(q) => ui::video::recebe_quadro(&mut s.videos, q),
            Evento::VideoFechou { dono, de_tela } => {
                // Na próxima transmissão da pessoa é preciso clicar de novo (e
                // ela é avisada de novo).
                s.assistindo.remove(&(dono.clone(), de_tela));
                s.videos
                    .retain(|v| !(v.dono == dono && v.de_tela == de_tela));
                if s.video_fixado.as_ref() == Some(&(dono.clone(), de_tela)) {
                    s.video_fixado = None;
                }
                if s.video_em_tela_cheia.as_ref() == Some(&(dono, de_tela)) {
                    return s.sai_da_tela_cheia();
                }
            }
            Evento::QuadroPrevia(q) => {
                if let Some(prev) = &mut s.previa_camera
                    && (prev.imagem.is_none() || ui::video::aceita_quadro(&prev.desenhado))
                {
                    prev.imagem = Some(image::Handle::from_rgba(q.largura, q.altura, q.rgba));
                }
            }
            Evento::MeuEstado {
                na_chamada,
                mudo,
                surdo,
                apresentando,
                com_camera,
                mudo_forcado,
            } => {
                let antes = som::EstadoPropio {
                    na_chamada: s.na_chamada,
                    mudo: s.mudo,
                    surdo: s.surdo,
                    apresentando: s.apresentando,
                };
                let depois = som::EstadoPropio {
                    na_chamada,
                    mudo,
                    surdo,
                    apresentando,
                };
                if self.prefs_conversas.sons_de_retorno {
                    for r in som::retornos_da_mudanca(antes, depois) {
                        som::toca_retorno(r, self.prefs_conversas.volume_efeitos);
                    }
                }
                s.na_chamada = na_chamada;
                if na_chamada && s.chamada_desde.is_none() {
                    s.chamada_desde = Some(std::time::Instant::now());
                } else if !na_chamada {
                    s.chamada_desde = None;
                }
                s.mudo = mudo;
                s.surdo = surdo;
                s.apresentando = apresentando;
                if !apresentando {
                    s.espectadores_da_tela.clear();
                }
                s.com_camera = com_camera;
                s.mudo_forcado = mudo_forcado;
                self.atualiza_bandeja();
            }
            Evento::DispositivosAudio { entradas, saidas } => {
                let cfg = dispositivos::carrega_config();
                let entrada_sel = cfg
                    .entrada_guid
                    .filter(|g| !g.is_empty())
                    .or_else(|| entradas.first().map(|d| d.guid.clone()));
                let saida_sel = cfg
                    .saida_guid
                    .filter(|g| !g.is_empty())
                    .or_else(|| saidas.first().map(|d| d.guid.clone()));
                self.painel_audio.entradas = entradas;
                self.painel_audio.saidas = saidas;
                if self.painel_audio.entrada_selecionada.is_none() {
                    self.painel_audio.entrada_selecionada = entrada_sel;
                }
                if self.painel_audio.saida_selecionada.is_none() {
                    self.painel_audio.saida_selecionada = saida_sel;
                }
            }
            Evento::Falando { id, falando } => {
                if let Some(p) = s.pessoas.iter_mut().find(|p| p.id == id) {
                    p.falando = falando;
                }
            }
            Evento::FalandoNoMudo(ativo) => {
                s.falando_no_mudo = ativo;
            }
            Evento::AvisoDeEco => {
                s.aviso_eco = true;
            }
            Evento::QualidadeConexao { id, qualidade } => {
                if let Some(p) = s.pessoas.iter_mut().find(|p| p.id == id) {
                    p.qualidade = Some(qualidade);
                }
            }
            Evento::Aviso(a) => s.aviso = Some(a),
            Evento::Reconectado => s.aviso = None,
            Evento::Enviada(nonce) => s.enviando.retain(|e| e.nonce != nonce),
            Evento::Caiu(_) | Evento::Recusada(_) if em_fundo => {
                self.chamada_ativa = None;
                self.atualiza_bandeja();
            }
            Evento::Recusada(motivo) => {
                let tarefa = self.vai_pras_salas();
                if let Tela::Salas(salas) = &mut self.tela {
                    salas.recusa = Some(format!("Não deu pra entrar na conversa: {motivo}."));
                }
                return tarefa;
            }
            Evento::Caiu(motivo) => {
                s.aviso = Some(format!("Conexão com a sala perdida ({motivo})."));
                s.comandos = None;
                s.na_chamada = false;
                if s.painel == Some(PainelFlutuante::Sons) {
                    s.painel = None;
                }
                s.videos.clear();
            }
            Evento::InfoSala { sou_dono } => {
                s.sou_dono = sou_dono;
            }
            Evento::ReacaoFlutuante { de, emoji } => {
                s.id_reacao_seq = s.id_reacao_seq.wrapping_add(1);
                let x_frac = 0.20 + ((s.id_reacao_seq * 17) % 60) as f32 / 100.0;
                s.reacoes_flutuantes.push(ui::reacao::ReacaoAtiva {
                    id: s.id_reacao_seq,
                    emoji,
                    quem: de,
                    x_frac,
                    tempo_restante_ms: 2600,
                });
            }
            Evento::WordleGrupoMudou(dia) => {
                // Só se a rodada aparece nesta conversa.
                let tem = s.mensagens.iter().any(|m| {
                    m.extra.app.as_deref() == Some("wordle")
                        && m.extra.wordle_dia.as_deref() == Some(dia.as_str())
                });
                if tem && !em_fundo {
                    return Task::done(Msg::Wordle(ui::wordle::WordleMsg::CarregaGrupo(Some(dia))));
                }
            }
            Evento::CutucadaRecebida { de_nome } => {
                s.aviso_cutucada = Some(ui::reacao::AvisoCutucada {
                    texto: format!("{de_nome} te cutucou!"),
                    tempo_restante_ms: 2500,
                });
            }
            Evento::CutucadaEnviada { para_nome } => {
                s.aviso_cutucada = Some(ui::reacao::AvisoCutucada {
                    texto: format!("Você cutucou {para_nome}."),
                    tempo_restante_ms: 2000,
                });
            }
            Evento::SomRecebido { de_id, id, vol } => {
                let uid = s.pessoas.iter().find(|p| p.id == de_id);
                let uid = uid.and_then(|p| p.uid.as_deref());
                if let Some(v) = self.prefs_conversas.volume_do_som(uid, vol) {
                    som::toca_som(&id, v);
                }
            }
            Evento::QuadroEstado(tracos) => {
                s.quadro.carregar_estado(tracos);
            }
            Evento::QuadroTraco(traco) => {
                s.quadro.adicionar_traco(traco);
            }
            Evento::QuadroLimpo { quem } => {
                s.quadro.limpar();
                s.mensagens.push(sala::Mensagem {
                    id: format!("quadro-limpo-{}", fastrand::u64(..)),
                    autor: String::new(),
                    uid: None,
                    texto: format!("{quem} limpou o quadro branco."),
                    ts: chrono::Utc::now().timestamp_millis(),
                    editada_em: None,
                    imagem: None,
                    gif: None,
                    resposta_a: None,
                    reacoes: std::collections::HashMap::new(),
                    mencoes: Vec::new(),
                    mencoes_uids: Vec::new(),
                    sussurro: false,
                    sussurro_para: Vec::new(),
                    enquete: None,
                    votos: std::collections::HashMap::new(),
                    sistema: Some("grupo".to_string()),
                    extra: Default::default(),
                });
            }
            Evento::Roletas(lista) => {
                s.roletas.atualizar_roletas(lista);
            }
            Evento::RoletaResultado { id, indice, por } => {
                s.roletas.iniciar_giro(&id, indice, por);
            }
        }
        Task::none()
    }

    pub(crate) fn evento_da_sala_id(&mut self, id: &str, ev: Evento) -> Task<Msg> {
        if let Tela::Sala(s) = &self.tela
            && s.entrada.sala == id
        {
            let mexe_no_texto = matches!(
                ev,
                Evento::Historico(..)
                    | Evento::Chat(_)
                    | Evento::MensagemEditada { .. }
                    | Evento::MensagemApagada(_)
            );
            let t = self.evento_da_sala(ev, false);
            if mexe_no_texto && let Tela::Sala(s) = &mut self.tela {
                s.sincroniza_selecionaveis();
            }
            return t;
        }
        if self
            .chamada_ativa
            .as_ref()
            .is_some_and(|c| c.entrada.sala == id)
        {
            let t = self.evento_da_sala(ev, true);
            if self.chamada_ativa.as_ref().is_some_and(|c| !c.na_chamada) {
                self.chamada_ativa = None;
                self.atualiza_bandeja();
            }
            return t;
        }
        Task::none()
    }

    /// Leaves the conversation on screen running its call in the background.
    pub(crate) fn chamada_para_o_fundo(&mut self) {
        if let Tela::Sala(mut s) = std::mem::replace(&mut self.tela, Tela::Salas(Salas::default()))
        {
            // Out of sight counts as unfocused: what arrives is unread.
            s.janela_focada = false;
            self.chamada_ativa = Some(s);
            self.atualiza_bandeja();
        }
    }

    /// Brings the call in the background back to the screen.
    pub(crate) fn chamada_para_a_frente(&mut self) -> Task<Msg> {
        let Some(mut s) = self.chamada_ativa.take() else {
            return Task::none();
        };
        s.janela_focada = self.janela_focada;
        s.nao_lidas = 0;
        s.sincroniza_selecionaveis();
        let imagens = s.prepara_mensagens();
        self.tela = Tela::Sala(s);
        self.atualiza_bandeja();
        imagens
    }
}

/// A pessoa `id` está transmitindo a tela agora?
fn apresentando(pessoas: &[crate::sala::Pessoa], id: &str) -> bool {
    pessoas.iter().any(|p| p.id == id && p.apresentando)
}

fn com_camera(pessoas: &[crate::sala::Pessoa], id: &str) -> bool {
    pessoas.iter().any(|p| p.id == id && p.com_camera)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings changed while another conversation is open reach the call.
    /// Reads the settings folder: run with an empty `XDG_CONFIG_HOME`.
    #[tokio::test]
    #[ignore]
    async fn ajustes_chegam_na_chamada_do_fundo() {
        use sala::Comando;
        let (mut app, _) = App::novo();
        app.token = Some("teste".into());
        let _ = app.update(Msg::AbreSala("c1".into()));
        let (tx, mut chamada) = tokio::sync::mpsc::unbounded_channel();
        let Tela::Sala(s) = &mut app.tela else {
            panic!("a conversa não abriu");
        };
        s.na_chamada = true;
        s.comandos = Some(tx);
        let _ = app.update(Msg::AbreSala("c2".into()));
        let (tx, _outra) = tokio::sync::mpsc::unbounded_channel();
        let Tela::Sala(s) = &mut app.tela else {
            panic!("a outra conversa não abriu");
        };
        s.comandos = Some(tx);
        assert!(app.em_chamada());

        let _ = app.update(Msg::SelecionaEntradaAudio("nome:x".into()));
        assert!(matches!(
            chamada.try_recv(),
            Ok(Comando::SelecionaDispositivoGravacao(_))
        ));
        let _ = app.update(Msg::SelecionaSaidaAudio("nome:x".into()));
        assert!(matches!(
            chamada.try_recv(),
            Ok(Comando::SelecionaDispositivoReproducao(_))
        ));
        let _ = app.update(Msg::AlternaPttAtivo);
        assert!(matches!(
            chamada.try_recv(),
            Ok(Comando::PttConfigurado { ativo: true })
        ));
        assert!(app.chamada_ativa.as_ref().is_some_and(|c| c.ptt.ativo));
        // Muted by the owner of the group: the button must not look open.
        let ca = app.chamada_ativa.as_mut().unwrap();
        (ca.mudo, ca.mudo_forcado) = (true, true);
        let _ = app.update(Msg::AlternaMudo);
        assert!(app.chamada_ativa.as_ref().is_some_and(|c| c.mudo));
        // Closing the conversation of the call does not hang up.
        let _ = app.update(Msg::AbreSala("c1".into()));
        let _ = app.update(Msg::FechaConversa("c1".into()));
        assert!(app.em_chamada());
    }

    /// Reads the settings folder: run with an empty `XDG_CONFIG_HOME`.
    #[tokio::test]
    #[ignore]
    async fn chamada_no_fundo_acompanha_a_conversa() {
        let (mut app, _) = App::novo();
        app.token = Some("teste".into());
        let _ = app.update(Msg::AbreSala("c1".into()));
        let Tela::Sala(s) = &mut app.tela else {
            panic!("a conversa não abriu");
        };
        s.na_chamada = true;
        s.aviso = Some("Reconectando…".into());
        let limpo = || Evento::QuadroLimpo { quem: "Ana".into() };
        let _ = app.update(Msg::SalaDe("c1".into(), limpo()));
        let _ = app.update(Msg::AbreAmigos);
        assert!(
            app.chamada_ativa.is_some(),
            "a chamada não foi para o fundo"
        );

        let id = app.chamada_ativa.as_ref().unwrap().mensagens[0].id.clone();
        let _ = app.update(Msg::SalaDe("c1".into(), Evento::MensagemApagada(id)));
        let _ = app.update(Msg::SalaDe("c1".into(), limpo()));
        let _ = app.update(Msg::SalaDe("c1".into(), Evento::Reconectado));
        let _ = app.update(Msg::AbreSala("c1".into()));
        let Tela::Sala(s) = &app.tela else {
            panic!("a chamada não voltou para a tela");
        };
        assert!(s.na_chamada && app.chamada_ativa.is_none());
        assert_eq!((s.mensagens.len(), &s.aviso), (1, &None));
    }
}

/// The message where the last `n` unread ones begin. Mine and the system ones
/// were not counted (except a call I missed: same rule as the server). With
/// more unread than loaded, the oldest one here.
fn primeira_nao_lida(mensagens: &[sala::Mensagem], n: usize, eu: Option<&str>) -> Option<String> {
    mensagens
        .iter()
        .rev()
        .filter(|m| match &m.sistema {
            Some(_) => eu.is_some_and(|u| m.extra.perdeu.iter().any(|p| p == u)),
            None => m.uid.is_none() || m.uid.as_deref() != eu,
        })
        .take(n)
        .last()
        .map(|m| m.id.clone())
}

#[cfg(test)]
mod tests_divider {
    use super::*;

    #[test]
    fn divider_skips_what_was_not_counted() {
        let m = |id: &str, uid: &str, sys: bool| sala::Mensagem {
            id: id.into(),
            uid: Some(uid.into()),
            sistema: sys.then(|| "chamada".into()),
            ..Default::default()
        };
        let v = [
            m("old", "b", false),
            m("first", "b", false),
            m("call", "", true),
            m("mine", "a", false),
            m("last", "b", false),
        ];
        let de = |n| primeira_nao_lida(&v, n, Some("a")).unwrap();
        assert_eq!(de(2), "first");
        assert_eq!(de(1), "last");
        assert_eq!(de(50), "old");
        assert_eq!(primeira_nao_lida(&[], 3, Some("a")), None);
    }
}
