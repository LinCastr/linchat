//! `SalaAberta`: comandos e atualização de estado da sala.

use super::*;

impl SalaAberta {
    /// Abre o painel pedido (fechando qualquer outro) ou fecha se já estava aberto.
    pub(crate) fn alterna_painel(&mut self, p: PainelFlutuante) {
        // Os popups dos botões da chamada abrem no lugar do clique.
        self.painel_ancora = self.cursor_pos;
        self.painel = if self.painel == Some(p) {
            None
        } else {
            Some(p)
        };
    }

    pub(crate) fn manda(&self, c: Comando) {
        if let Some(tx) = &self.comandos {
            let _ = tx.send(c);
        }
    }

    /// A plain message, with nothing attached.
    pub(crate) fn manda_texto(&mut self, texto: String) {
        self.manda_mensagem(texto, None, None, None, None);
    }

    /// Sends to the conversation and keeps it as "sending" until the server
    /// answers.
    fn manda_mensagem(
        &mut self,
        texto: String,
        imagem: Option<sala::ImagemAnexo>,
        gif: Option<String>,
        resposta_a: Option<sala::RespostaA>,
        enquete: Option<sala::Enquete>,
    ) {
        let nonce = sala::novo_nonce();
        self.enviando.push(Enviando {
            nonce: nonce.clone(),
            texto: match texto.trim() {
                "" if gif.is_some() => "GIF".into(),
                "" if imagem.is_some() => "Imagem".into(),
                "" => "Enquete".into(),
                t => t.into(),
            },
            desde: std::time::Instant::now(),
        });
        self.manda(Comando::Chat {
            nonce,
            texto,
            imagem,
            gif,
            resposta_a,
            para: None,
            enquete,
        });
    }

    /// Pictures and Wordle cards of messages that have just been loaded.
    pub(crate) fn prepara_mensagens(&mut self) -> Task<Msg> {
        // Um resumo por rodada que aparece no histórico.
        let mut dias: Vec<String> = self
            .mensagens
            .iter()
            .filter(|m| m.extra.app.as_deref() == Some("wordle"))
            .filter_map(|m| m.extra.wordle_dia.clone())
            .filter(|d| !self.wordle_grupo.contains_key(d))
            .collect();
        dias.sort();
        dias.dedup();
        let imagens = self.indexa_imagens();
        Task::batch(
            std::iter::once(imagens)
                .chain(dias.into_iter().map(|d| {
                    Task::done(Msg::Wordle(ui::wordle::WordleMsg::CarregaGrupo(Some(d))))
                })),
        )
    }

    pub(crate) fn indexa_imagens(&mut self) -> Task<Msg> {
        let mut tarefas = Vec::new();
        for m in self.mensagens.iter().chain(self.historico.fora_do_chat()) {
            if let Some(b) = &m.imagem
                && !self.imagens.contains_key(&m.id)
            {
                // GIF enviado como imagem também anda (o iced só mostra o 1º quadro).
                crate::gifanim::prepara(&crate::gifanim::chave_mensagem(&m.id), b.clone());
                self.imagens
                    .insert(m.id.clone(), image::Handle::from_bytes(b.clone()));
            } else if let Some(url) = &m.gif
                && !self.imagens.contains_key(&m.id)
                && ui::chat::eh_url_de_gif(url)
            {
                tarefas.push(baixa_gif(m.id.clone(), url.clone()));
            }
        }
        tarefas.extend(ui::previa_link::pede(
            self.mensagens.iter().chain(self.historico.fora_do_chat()),
            &self.entrada.servidor,
            &self.entrada.token,
        ));
        Task::batch(tarefas)
    }

    pub(crate) fn update(&mut self, msg: Msg) -> Task<Msg> {
        // Escolher um item do menu "+" fecha o menu.
        if matches!(
            msg,
            Msg::EscolheArquivoImagem
                | Msg::AlternarCriadorEnquete
                | Msg::AlternarRoletas
                | Msg::AlternarQuadro
                | Msg::Wordle(ui::wordle::WordleMsg::Inicia)
                | Msg::Xadrez(ui::xadrez::XadrezMsg::Nova)
        ) {
            self.painel = None;
        }
        match msg {
            Msg::CampoAcao(acao) => {
                let edita = acao.is_edit();
                self.campo.perform(acao);
                if edita {
                    return self.update(Msg::Rascunho(self.campo.text()));
                }
                self.limpa_selecoes(None);
            }
            Msg::PedeColar => return iced::clipboard::read().map(Msg::Colado),
            Msg::Colado(Some(t)) if !t.is_empty() && !ui::anexos::parece_arquivo(&t) => {
                return self.escreve(&t.replace("\r\n", "\n"));
            }
            Msg::Colado(texto) => {
                return em_segundo_plano(move || ui::anexos::cola(texto), |m| m);
            }
            Msg::TextoColado(t) => return self.escreve(&t),
            Msg::EditaUltima => {
                let minha = self.mensagens.iter().rev().find(|m| {
                    m.sistema.is_none()
                        && !m.texto.is_empty()
                        && ui::chat::eh_minha_mensagem(
                            m,
                            &self.entrada.nome,
                            self.meu_uid.as_deref(),
                        )
                });
                if let Some(id) = minha.map(|m| m.id.clone()) {
                    return self.update(Msg::IniciaEdicaoChat(id));
                }
            }
            Msg::SelecionaSugestao(i) => self.sugestao = i,
            Msg::Rascunho(v) => {
                self.sugestao = 0;
                self.sugestoes_fechadas = false;
                // Mexeu no campo de mensagem: o Ctrl+C volta a ser dele.
                self.limpa_selecoes(None);
                if !self.capturando_ptt {
                    self.rascunho = ui::seletor::troca_nome(&v).unwrap_or(v);
                    let agora = std::time::Instant::now();
                    self.ultimo_input_chat = Some(agora);
                    if !self.rascunho.trim().is_empty() {
                        if !self.digitando_anunciado {
                            self.digitando_anunciado = true;
                            self.manda(Comando::Digitando(true));
                        }
                    } else if self.digitando_anunciado {
                        self.digitando_anunciado = false;
                        self.manda(Comando::Digitando(false));
                    }
                }
            }
            Msg::AplicaComandoChat(cmd) => {
                self.rascunho = cmd;
                return iced::widget::operation::focus("chat-rascunho-input");
            }
            Msg::EnviaChat => {
                if ui::chat::letras_que_restam(&self.rascunho) < 0 {
                    self.aviso = Some(format!(
                        "A mensagem passa de {} letras. Encurte ou mande em partes.",
                        ui::chat::MAX_LETRAS
                    ));
                    return Task::none();
                }
                self.nao_lidas = 0;
                self.primeira_nao_lida_id = None;
                if self.digitando_anunciado {
                    self.digitando_anunciado = false;
                    self.manda(Comando::Digitando(false));
                }
                if !self.sussurro_alvos.is_empty() {
                    let destinos: Vec<String> = self
                        .pessoas
                        .iter()
                        .filter(|p| !p.eu && self.sussurro_alvos.iter().any(|a| a.mesma_pessoa(p)))
                        .map(|p| p.id.clone())
                        .collect();
                    if destinos.is_empty() {
                        self.erro_sussurro = Some(
                            "Ninguém do sussurro está na sala agora — nada foi enviado."
                                .to_string(),
                        );
                        return Task::none();
                    }
                    let t = std::mem::take(&mut self.rascunho);
                    let texto = t.trim().to_string();
                    if !texto.is_empty() {
                        self.manda(Comando::Chat {
                            nonce: String::new(),
                            texto,
                            imagem: None,
                            gif: None,
                            resposta_a: None,
                            para: Some(destinos),
                            enquete: None,
                        });
                    }
                    self.erro_sussurro = None;
                    return Task::none();
                }
                let mut t = std::mem::take(&mut self.rascunho);
                if let Some(ed) = self.editando.take() {
                    let texto = t.trim().to_string();
                    if !texto.is_empty() {
                        self.manda(Comando::EditaChat { id: ed.id, texto });
                    }
                } else {
                    let anexos = std::mem::take(&mut self.imagens_pendentes);
                    let resposta_a = self.resposta_pendente.take();
                    let mut enquete = None;
                    if anexos.is_empty() && t.trim().starts_with('/') {
                        match ui::chat::processa_comando_chat(&t) {
                            Some(ui::chat::ComandoChatResultado::Erro(err)) => {
                                self.aviso = Some(err);
                                // What was typed stays there to be fixed.
                                self.rascunho = t;
                                self.resposta_pendente = resposta_a;
                                return Task::none();
                            }
                            Some(ui::chat::ComandoChatResultado::AbreXadrez) => {
                                return self.xadrez_update(ui::xadrez::XadrezMsg::Nova);
                            }
                            Some(ui::chat::ComandoChatResultado::AbreWordle) => {
                                if !self.entrada.sala.starts_with("grp_") {
                                    self.aviso =
                                        Some("O Wordle só está disponível em grupos.".to_string());
                                    return Task::none();
                                }
                                return Task::done(Msg::Wordle(ui::wordle::WordleMsg::Inicia));
                            }
                            Some(ui::chat::ComandoChatResultado::WordleTrocaPalavra) => {
                                if !self.entrada.sala.starts_with("grp_") {
                                    self.aviso =
                                        Some("O Wordle só está disponível em grupos.".to_string());
                                    return Task::none();
                                }
                                let srv = self.entrada.servidor.clone();
                                let token = self.entrada.token.clone();
                                let conversa = self.entrada.sala.clone();
                                return em_segundo_plano(
                                    move || -> anyhow::Result<()> {
                                        api::wordle_dev_trocar(&srv, &token, Some(&conversa))?;
                                        Ok(())
                                    },
                                    |res| Msg::WordleDevTrocou(res.map_err(|e| format!("{e:#}"))),
                                );
                            }
                            Some(ui::chat::ComandoChatResultado::CriarEnquete(enq)) => {
                                enquete = Some(enq);
                                t.clear();
                            }
                            Some(ui::chat::ComandoChatResultado::MensagemTexto(txt)) => {
                                t = txt;
                            }
                            None => {}
                        }
                    }
                    let mut imagens = anexos.into_iter().map(|img| sala::ImagemAnexo {
                        mime: img.mime,
                        data: img.base64,
                    });
                    let primeira = imagens.next();
                    if !t.trim().is_empty() || primeira.is_some() || enquete.is_some() {
                        self.manda_mensagem(t, primeira, None, resposta_a, enquete);
                    }
                    // A message takes one picture: the others follow it.
                    for img in imagens {
                        self.manda_mensagem(String::new(), Some(img), None, None, None);
                    }
                }
            }
            Msg::IniciaEdicaoChat(id) => {
                if let Some(m) = self.mensagens.iter().find(|m| m.id == id) {
                    self.resposta_pendente = None;
                    self.editando = Some(ui::chat::MensagemEmEdicao {
                        id: id.clone(),
                        texto_original: m.texto.clone(),
                    });
                    self.rascunho = m.texto.clone();
                    return iced::widget::operation::focus("chat-rascunho-input");
                }
            }
            Msg::CancelaEdicaoChat => {
                self.editando = None;
                self.rascunho.clear();
            }
            Msg::IniciaRespostaChat { id, autor, texto } => {
                self.editando = None;
                self.resposta_pendente = Some(sala::RespostaA { id, autor, texto });
                return iced::widget::operation::focus("chat-rascunho-input");
            }
            Msg::CancelaRespostaChat => {
                self.resposta_pendente = None;
            }
            Msg::AlternaSeletorReacao(id) => {
                if self.seletor_reacao.as_deref() == Some(&id) {
                    self.seletor_reacao = None;
                } else {
                    self.seletor_reacao = Some(id);
                }
            }
            Msg::ReagirChat { id, emoji } => {
                self.seletor_reacao = None;
                self.manda(Comando::ReagirChat { id, emoji });
            }
            Msg::FixaChat(id) => {
                self.manda(Comando::FixarChat(id, true));
            }
            Msg::DesafixaChat(id) => {
                self.manda(Comando::FixarChat(id, false));
            }
            Msg::TickDigitando => {
                let agora = std::time::Instant::now();
                self.digitando_remotos
                    .retain(|_, (_, expira)| *expira > agora);
                if self.digitando_anunciado
                    && let Some(ult) = self.ultimo_input_chat
                    && agora.duration_since(ult) >= std::time::Duration::from_secs(3)
                {
                    self.digitando_anunciado = false;
                    self.manda(Comando::Digitando(false));
                }
                ui::reacao::atualiza_reacoes(&mut self.reacoes_flutuantes, 500);
                ui::reacao::atualiza_cutucada(&mut self.aviso_cutucada, 500);
            }
            Msg::AlternaMenuReacoesFlutuantes => self.alterna_painel(PainelFlutuante::ReacoesTela),
            Msg::FechaPainel => self.painel = None,
            Msg::EnviarReacao(emoji) => {
                self.painel = None;
                self.manda(Comando::EnviarReacao(emoji));
            }
            Msg::Cutucar(id) => {
                self.manda(Comando::Cutucar(id));
            }
            Msg::AlternaPainelSoundboard => {
                // Os sons só existem dentro de uma chamada.
                if self.na_chamada {
                    self.alterna_painel(PainelFlutuante::Sons);
                } else if self.painel == Some(PainelFlutuante::Sons) {
                    self.painel = None;
                }
            }
            Msg::VolumeSoundboard(v) => {
                self.soundboard.volume = v.min(100);
            }
            Msg::SalvaVolumeSoundboard => {
                ui::soundboard::salva_volume(self.soundboard.volume);
            }
            Msg::TocarSom(id) => {
                let agora = std::time::Instant::now();
                if let Some(ult) = self.ultimo_som_tocado
                    && agora.duration_since(ult) < std::time::Duration::from_millis(2000)
                {
                    return Task::none();
                }
                self.ultimo_som_tocado = Some(agora);
                let vol = self.soundboard.volume;
                self.manda(Comando::EnviarSom(id.clone(), vol));
                som::toca_som(&id, vol);
            }
            Msg::CompletaEmoji(emoji) => {
                if let Some(idx) = self.rascunho.rfind(':') {
                    self.rascunho.truncate(idx);
                    self.rascunho.push_str(emoji);
                    self.rascunho.push(' ');
                }
                return iced::widget::operation::focus("chat-rascunho-input");
            }
            Msg::CompletaMencao(nome) => {
                if let Some(idx) = self.rascunho.rfind('@') {
                    self.rascunho.truncate(idx);
                    self.rascunho.push('@');
                    self.rascunho.push_str(&nome);
                    self.rascunho.push(' ');
                }
                return iced::widget::operation::focus("chat-rascunho-input");
            }
            Msg::AbreLink(url) => {
                let alvo = if url.starts_with("http://") || url.starts_with("https://") {
                    url
                } else {
                    format!("https://{url}")
                };
                std::thread::spawn(move || {
                    let _ = std::process::Command::new("xdg-open").arg(&alvo).output();
                });
            }
            Msg::ApagaChat(id) => {
                if self.editando.as_ref().map(|e| &e.id) == Some(&id) {
                    self.editando = None;
                    self.rascunho.clear();
                }
                if self.resposta_pendente.as_ref().map(|r| &r.id) == Some(&id) {
                    self.resposta_pendente = None;
                }
                if self.seletor_reacao.as_ref() == Some(&id) {
                    self.seletor_reacao = None;
                }
                self.manda(Comando::ApagaChat { id });
            }
            Msg::EscolheArquivoImagem => {
                return Task::perform(
                    async {
                        let escolhidos = rfd::AsyncFileDialog::new().pick_files().await;
                        let escolhidos = escolhidos.unwrap_or_default();
                        escolhidos.iter().map(|h| h.path().to_path_buf()).collect()
                    },
                    Msg::ArquivosEscolhidos,
                );
            }
            Msg::ArquivosEscolhidos(caminhos) => {
                let mut imagens = Vec::new();
                let mut envios = Vec::new();
                for caminho in caminhos {
                    let nome = ui::anexos::nome_de(&caminho);
                    let Ok(m) = std::fs::metadata(&caminho) else {
                        self.aviso = Some(format!("Não consegui ler {nome}."));
                        continue;
                    };
                    if m.is_dir() {
                        self.aviso = Some("Pasta não dá para enviar: compacte antes.".into());
                    } else if m.len() == 0 {
                        self.aviso = Some(format!("{nome} está vazio."));
                    } else if ui::anexos::vai_como_imagem(&caminho, m.len()) {
                        imagens.push(caminho);
                    } else if m.len() > 200 * 1024 * 1024 {
                        self.aviso = Some(format!("{nome} passa de 200 MB."));
                    } else {
                        // While an old message is being edited the field is not a caption.
                        let texto = match self.editando {
                            None => std::mem::take(&mut self.rascunho),
                            Some(_) => String::new(),
                        };
                        envios.push(ui::envio::comeca(
                            self.entrada.servidor.clone(),
                            self.entrada.token.clone(),
                            self.entrada.sala.clone(),
                            nome,
                            caminho,
                            texto,
                        ));
                    }
                }
                if !imagens.is_empty() {
                    envios.push(em_segundo_plano(
                        move || ui::anexos::le_imagens(imagens),
                        Msg::ImagensProntas,
                    ));
                }
                return Task::batch(envios);
            }
            Msg::BaixaArquivo { id, nome } => {
                let pasta = directories::UserDirs::new()
                    .and_then(|d| d.download_dir().map(|p| p.to_path_buf()))
                    .unwrap_or_else(std::env::temp_dir);
                let destino = ui::chat::caminho_livre(&pasta, &nome);
                let (srv, token, conversa) = (
                    self.entrada.servidor.clone(),
                    self.entrada.token.clone(),
                    self.entrada.sala.clone(),
                );
                let avisa = Task::done(Msg::Toast(format!("Baixando {nome}…")));
                let baixa = em_segundo_plano(
                    move || {
                        api::baixa_arquivo(&srv, &token, &conversa, &id, &destino)
                            .map(|_| destino)
                            .map_err(|e| format!("{e:#}"))
                    },
                    Msg::ArquivoBaixado,
                );
                return Task::batch([avisa, baixa]);
            }
            Msg::ArquivoBaixado(Ok(p)) => {
                return Task::done(Msg::Toast(format!("Salvo em {}", p.display())));
            }
            Msg::ArquivoBaixado(Err(e)) => {
                return Task::done(Msg::Toast(format!("Falha no download: {e}")));
            }
            Msg::ImagensProntas(imagens) => {
                let antes = self.imagens_pendentes.len();
                for img in imagens {
                    match img {
                        Ok(_) if self.imagens_pendentes.len() >= ui::anexos::MAX_IMAGENS => {
                            self.aviso = Some(format!(
                                "Dá para mandar até {} imagens de uma vez.",
                                ui::anexos::MAX_IMAGENS
                            ));
                        }
                        Ok(img) => self.imagens_pendentes.push(img),
                        Err(e) => self.aviso = Some(e),
                    }
                }
                if self.imagens_pendentes.len() > antes {
                    ui::anexos::anuncia(&self.imagens_pendentes[antes..]);
                    return iced::widget::operation::focus("chat-rascunho-input");
                }
            }
            Msg::CancelaImagemPendente(i) => {
                if i < self.imagens_pendentes.len() {
                    self.imagens_pendentes.remove(i);
                }
            }
            Msg::AlternaPainelDireito(por_cima) => {
                let aberto = if por_cima {
                    &mut self.painel_direito_por_cima
                } else {
                    &mut self.painel_direito_aberto
                };
                *aberto = !*aberto;
                crate::anim::dispara("painel-direito", ui::painel::DURACAO);
            }
            Msg::AlternaPainel(p) => {
                self.alterna_painel(p);
                if self.painel == Some(PainelFlutuante::Fixadas) {
                    return self.pede_fixadas();
                }
            }
            Msg::AlternaMenuAtividades => {
                self.painel_ancora = self.cursor_pos;
                self.alterna_painel(PainelFlutuante::Atividades)
            }
            Msg::AlternaMenuMaisPalco => {
                self.painel_ancora = self.cursor_pos;
                self.alterna_painel(PainelFlutuante::MaisPalco)
            }
            Msg::AlternaMenuTela => self.alterna_painel(PainelFlutuante::Tela),
            Msg::AlternaMenuMais => self.alterna_painel(PainelFlutuante::Mais),
            Msg::AlternaMenuEmoji => self.alterna_painel(PainelFlutuante::Emoji),
            Msg::InsereEmoji(e) => {
                self.painel = None;
                return self.escreve(&e);
            }
            Msg::SaiDaChamada => self.manda(Comando::SairDaChamada),
            Msg::AlternaMudo => {
                if !self.mudo_forcado {
                    self.manda(Comando::Mudo(!self.mudo));
                }
            }
            Msg::AlternaSurdo => self.manda(Comando::Surdo(!self.surdo)),
            Msg::PedeTela => {
                self.config_tela = Some(ui::tela::ConfigCompartilharTela::guardada());
                return em_segundo_plano(lista_apps_tocando, Msg::AppsTocando);
            }
            Msg::ConfiguraTransmissao => {
                self.painel = None;
                // The saved choice is the one the running stream was started with.
                self.config_tela = Some(ui::tela::ConfigCompartilharTela {
                    ajustando: true,
                    ..ui::tela::ConfigCompartilharTela::guardada()
                });
                return em_segundo_plano(lista_apps_tocando, Msg::AppsTocando);
            }
            Msg::AppsTocando(Ok(apps)) => {
                if let Some(cfg) = &mut self.config_tela {
                    cfg.apps = apps.into_iter().map(|a| (a, false)).collect();
                    cfg.remarca_apps();
                }
            }
            Msg::AppsTocando(Err(e)) => {
                self.aviso = Some(format!(
                    "Não deu pra ver quais aplicativos tocam som ({e}). A tela pode ir sem som."
                ));
            }
            Msg::MudaPerfilTela(perfil) => {
                if let Some(cfg) = &mut self.config_tela {
                    cfg.perfil = perfil;
                    cfg.salva();
                }
            }
            Msg::AlternaAutoBitrate(v) => {
                if let Some(cfg) = &mut self.config_tela {
                    cfg.auto_bitrate = v;
                    cfg.salva();
                }
            }
            Msg::MarcaApp(i, v) => {
                if let Some(cfg) = &mut self.config_tela
                    && let Some(item) = cfg.apps.get_mut(i)
                {
                    item.1 = v;
                    // Choosing one with the whole PC on: only that one.
                    cfg.todo_pc = false;
                }
            }
            Msg::ConfirmaTela => {
                if let Some(cfg) = self.config_tela.take() {
                    cfg.salva();
                    if cfg.outra_fonte {
                        crate::portal_tela::mostra_seletor();
                    }
                    let apps = cfg.sons_escolhidos();
                    self.manda(if cfg.ajustando {
                        Comando::AjustaTela {
                            apps,
                            perfil: cfg.perfil,
                            auto_bitrate: cfg.auto_bitrate,
                        }
                    } else {
                        Comando::CompartilharTela {
                            apps,
                            perfil: cfg.perfil,
                            auto_bitrate: cfg.auto_bitrate,
                        }
                    });
                }
            }
            Msg::EscolheOutraFonte(outra) => {
                if let Some(cfg) = &mut self.config_tela {
                    cfg.outra_fonte = outra;
                }
            }
            Msg::MudaTransmissao(perfil) => {
                let mut cfg = ui::tela::ConfigCompartilharTela::guardada();
                cfg.perfil = perfil;
                cfg.salva();
                self.manda(Comando::AjustaTela {
                    apps: cfg.sons_guardados(),
                    perfil,
                    auto_bitrate: cfg.auto_bitrate,
                });
            }
            Msg::AlternaSomTela => {
                if let Some(cfg) = &mut self.config_tela {
                    cfg.som_aberto = !cfg.som_aberto;
                }
            }
            Msg::AlternaTodoPc => {
                if let Some(cfg) = &mut self.config_tela {
                    cfg.todo_pc = !cfg.todo_pc;
                    cfg.salva();
                }
            }
            Msg::AlternaSemDiscord(v) => {
                if let Some(cfg) = &mut self.config_tela {
                    cfg.sem_discord = v;
                    cfg.salva();
                }
            }
            Msg::CancelaTela => self.config_tela = None,
            Msg::ParaTela => {
                self.painel = None;
                self.manda(Comando::PararTela);
            }
            Msg::LimpaSelecoes => self.limpa_selecoes(None),
            Msg::PalcoMedido(h) => self.altura_palco_medida = h,
            Msg::AbreSpoiler(chave, ini) => {
                if let Some(sel) = self.selecionaveis.get_mut(&chave) {
                    sel.revelados.insert(ini);
                }
            }
            Msg::SelecaoTexto(chave, acao) => {
                use iced::widget::text_editor::{Action, Edit};
                match acao {
                    // Digitar com o texto da mensagem em foco vai para o campo
                    // de mensagem, como no Discord.
                    Action::Edit(Edit::Insert(ch)) => {
                        return self.escreve(&ch.to_string());
                    }
                    Action::Edit(_) | Action::Scroll { .. } => {}
                    outra => {
                        let clique = matches!(outra, Action::Click(_));
                        if matches!(
                            outra,
                            Action::Click(_) | Action::SelectWord | Action::SelectLine
                        ) {
                            // Uma seleção por vez, como em qualquer texto.
                            self.limpa_selecoes(Some(&chave));
                        }
                        if let Some(sel) = self.selecionaveis.get_mut(&chave) {
                            sel.conteudo.perform(outra);
                            if clique && let Some(url) = sel.link_no_cursor() {
                                return Task::done(Msg::AbreLink(url));
                            }
                        }
                    }
                }
            }
            Msg::AlternaPreviaPropria => {
                self.previa_propria_oculta = !self.previa_propria_oculta;
                if self.previa_propria_oculta
                    && self
                        .video_fixado
                        .as_ref()
                        .is_some_and(|(d, t)| *t && *d == self.meu_id)
                {
                    self.video_fixado = None;
                }
            }
            Msg::AlternaFixacaoVideo(dono, de_tela) => {
                if de_tela && dono == self.meu_id {
                    self.previa_propria_oculta = false;
                }
                if self.video_fixado.as_ref() == Some(&(dono.clone(), de_tela)) {
                    self.video_fixado = None;
                } else {
                    // Focar uma transmissão também começa a assisti-la.
                    if de_tela
                        && dono != self.meu_id
                        && self.assistindo.insert((dono.clone(), de_tela))
                    {
                        self.manda(Comando::Assistindo(dono.clone(), true));
                    }
                    self.video_fixado = Some((dono, de_tela));
                }
            }
            Msg::AssisteTransmissao(dono, de_tela) => {
                if self.assistindo.insert((dono.clone(), de_tela)) && de_tela && dono != self.meu_id
                {
                    self.manda(Comando::Assistindo(dono.clone(), true));
                }
                self.video_fixado = Some((dono, de_tela));
            }
            Msg::PausaTransmissao(dono, de_tela) => {
                if self.assistindo.remove(&(dono.clone(), de_tela))
                    && de_tela
                    && dono != self.meu_id
                {
                    self.manda(Comando::Assistindo(dono.clone(), false));
                    self.video_fixado.take_if(|f| *f == (dono.clone(), de_tela));
                }
                if self.video_em_tela_cheia.as_ref() == Some(&(dono, de_tela)) {
                    return self.sai_da_tela_cheia();
                }
            }
            Msg::AlternaTelaCheiaVideo(tc) => {
                self.ultimo_movimento = std::time::Instant::now();
                // Quem apresenta não põe a própria tela em tela cheia.
                let tc = tc.filter(|(d, t)| !(*t && *d == self.meu_id));
                if tc.is_none() {
                    return self.sai_da_tela_cheia();
                }
                self.video_solto = None;
                self.video_em_tela_cheia = tc;
            }
            Msg::SoltaVideo(v) => {
                self.video_solto = v;
                if self.video_solto.is_some() {
                    return self.sai_da_tela_cheia();
                }
            }
            Msg::TelaCheiaExclusiva(dono, de_tela) => {
                if de_tela && dono == self.meu_id {
                    return Task::none();
                }
                self.ultimo_movimento = std::time::Instant::now();
                self.video_em_tela_cheia = Some((dono, de_tela));
                self.tela_cheia_exclusiva = true;
                self.video_solto = None;
                return Task::done(Msg::ModoDaJanela(iced::window::Mode::Fullscreen));
            }
            Msg::PedeCamera => {
                let cameras = captura_camera::lista_cameras();
                let escolhida = dispositivos::carrega_config().camera;
                if let Some(indice) = dispositivos::camera_preferida(&cameras, escolhida.as_ref()) {
                    self.manda(Comando::PreviaCamera(Some(indice)));
                    self.previa_camera = Some(PreviaCamera {
                        cameras,
                        indice_selecionado: indice,
                        imagem: None,
                        desenhado: Default::default(),
                    });
                } else {
                    self.aviso = Some("Nenhuma câmera encontrada no sistema.".into());
                }
            }
            Msg::TrocaCameraPrevia(indice) => {
                if let Some(prev) = &mut self.previa_camera {
                    prev.indice_selecionado = indice;
                    prev.imagem = None;
                    self.manda(Comando::PreviaCamera(Some(indice)));
                }
            }
            Msg::ConfirmaCamera => {
                if let Some(prev) = self.previa_camera.take() {
                    dispositivos::lembra_camera(&prev.cameras, prev.indice_selecionado);
                    self.manda(Comando::IniciarCamera {
                        indice: prev.indice_selecionado,
                    });
                }
            }
            Msg::CancelaPreviaCamera => {
                self.previa_camera = None;
                self.manda(Comando::CancelaPreviaCamera);
            }
            Msg::ParaCamera => {
                self.manda(Comando::PararCamera);
            }
            Msg::AjustaVolume(id, vol) => {
                self.manda(Comando::AjustaVolume {
                    id,
                    volume: vol,
                    de_tela: false,
                });
            }
            Msg::AlternaMute(id) => {
                self.manda(Comando::AlternaMute { id, de_tela: false });
            }
            Msg::AjustaVolumeTela(id, vol) => {
                self.manda(Comando::AjustaVolume {
                    id,
                    volume: vol,
                    de_tela: true,
                });
            }
            Msg::AlternaMuteTela(id) => {
                self.manda(Comando::AlternaMute { id, de_tela: true });
            }
            Msg::IniciaCapturaPtt => {
                self.capturando_ptt = !self.capturando_ptt;
            }
            Msg::CancelaCapturaPtt => {
                self.capturando_ptt = false;
            }
            Msg::PttTransmitindo(transmitindo) => {
                if self.ptt.ativo && self.na_chamada && self.ptt_transmitindo != transmitindo {
                    self.ptt_transmitindo = transmitindo;
                    self.manda(Comando::PttTransmitindo(transmitindo));
                }
            }
            Msg::PortalGlobalResultado(res) => match res {
                Ok(()) => self.portal_global_ativo = true,
                Err(_) => self.portal_global_ativo = false,
            },
            Msg::EventoIced(ev) => match ev {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    self.cursor_pos = position;
                    self.ultimo_movimento = std::time::Instant::now();
                }
                iced::Event::Window(iced::window::Event::Focused) => {
                    self.janela_focada = true;
                    self.nao_lidas = 0;
                    self.primeira_nao_lida_id = None;
                }
                iced::Event::Window(iced::window::Event::Unfocused) => {
                    self.janela_focada = false;
                    if self.capturando_ptt {
                        self.capturando_ptt = false;
                    }
                    if self.ptt_transmitindo {
                        self.ptt_transmitindo = false;
                        self.manda(Comando::PttTransmitindo(false));
                    }
                }
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    repeat,
                    physical_key,
                    text: texto,
                    ..
                }) => {
                    if (modifiers.command() || modifiers.control())
                        && modifiers.shift()
                        && matches!(&key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("d"))
                    {
                        return Task::done(Msg::TogglePainelDiagnostico);
                    } else if (modifiers.command() || modifiers.control())
                        && modifiers.shift()
                        && matches!(&key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("f"))
                    {
                        // Foca o campo de busca do cabeçalho.
                        return iced::widget::operation::focus("busca-chat");
                    } else if modifiers.command()
                        && matches!(&key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("v"))
                    {
                        if self.campo_a_vista() {
                            return self.update(Msg::PedeColar);
                        }
                    } else if let Some(w) = &self.wordle
                        && w.modo != ui::wordle::ModoWordle::Minimizado
                        && w.estado.as_ref().and_then(|e| e.fim.as_ref()).is_none()
                        // Esc segue para o ramo de baixo, que minimiza o jogo.
                        && !matches!(
                            key,
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
                        )
                        && self.painel != Some(PainelFlutuante::Busca)
                        && !self.capturando_ptt
                        && !self.quadro.aberto
                        && !self.roletas.aberto
                        && !self.criador_enquete.aberto
                        && self.editando.is_none()
                        && !modifiers.control()
                        && !modifiers.command()
                        && !modifiers.alt()
                    {
                        match &key {
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => {
                                return Task::done(Msg::Wordle(ui::wordle::WordleMsg::Envia));
                            }
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Backspace) => {
                                return Task::done(Msg::Wordle(ui::wordle::WordleMsg::Apaga));
                            }
                            iced::keyboard::Key::Character(s) => {
                                if let Some(c) = s.chars().next()
                                    && s.len() == 1
                                    && c.is_ascii_alphabetic()
                                {
                                    return Task::done(Msg::Wordle(ui::wordle::WordleMsg::Tecla(
                                        c,
                                    )));
                                }
                            }
                            _ => {
                                if let iced::keyboard::key::Physical::Code(code) = physical_key {
                                    use iced::keyboard::key::Code;
                                    let ch = match code {
                                        Code::KeyA => Some('a'),
                                        Code::KeyB => Some('b'),
                                        Code::KeyC => Some('c'),
                                        Code::KeyD => Some('d'),
                                        Code::KeyE => Some('e'),
                                        Code::KeyF => Some('f'),
                                        Code::KeyG => Some('g'),
                                        Code::KeyH => Some('h'),
                                        Code::KeyI => Some('i'),
                                        Code::KeyJ => Some('j'),
                                        Code::KeyK => Some('k'),
                                        Code::KeyL => Some('l'),
                                        Code::KeyM => Some('m'),
                                        Code::KeyN => Some('n'),
                                        Code::KeyO => Some('o'),
                                        Code::KeyP => Some('p'),
                                        Code::KeyQ => Some('q'),
                                        Code::KeyR => Some('r'),
                                        Code::KeyS => Some('s'),
                                        Code::KeyT => Some('t'),
                                        Code::KeyU => Some('u'),
                                        Code::KeyV => Some('v'),
                                        Code::KeyW => Some('w'),
                                        Code::KeyX => Some('x'),
                                        Code::KeyY => Some('y'),
                                        Code::KeyZ => Some('z'),
                                        Code::Enter | Code::NumpadEnter => {
                                            return Task::done(Msg::Wordle(
                                                ui::wordle::WordleMsg::Envia,
                                            ));
                                        }
                                        Code::Backspace => {
                                            return Task::done(Msg::Wordle(
                                                ui::wordle::WordleMsg::Apaga,
                                            ));
                                        }
                                        _ => None,
                                    };
                                    if let Some(c) = ch {
                                        return Task::done(Msg::Wordle(
                                            ui::wordle::WordleMsg::Tecla(c),
                                        ));
                                    }
                                }
                            }
                        }
                    } else if self.capturando_ptt {
                        if matches!(
                            key,
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
                        ) {
                            self.capturando_ptt = false;
                        } else if let Some((id, rotulo)) =
                            ptt::descreve_tecla_completa(&key, Some(&physical_key))
                        {
                            self.ptt.tecla = id;
                            self.ptt.rotulo = rotulo;
                            ptt::salva_config(&self.ptt);
                            self.capturando_ptt = false;
                        }
                    } else if matches!(
                        key,
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
                    ) {
                        if self.painel.is_some() {
                            self.painel = None;
                        } else if self.historico.achadas.take().is_some() {
                            self.busca_chat.clear();
                        } else if !self.sussurro_alvos.is_empty() {
                            self.sussurro_alvos.clear();
                            self.erro_sussurro = None;
                        } else if self.seletor_reacao.is_some() {
                            self.seletor_reacao = None;
                        } else if self.quadro.aberto {
                            self.quadro.aberto = false;
                        } else if self.roletas.aberto {
                            self.roletas.aberto = false;
                        } else if self.criador_enquete.aberto {
                            self.criador_enquete.fechar();
                        } else if self.xadrez_ajustes {
                            self.xadrez_ajustes = false;
                        } else if self.editando.is_some() {
                            self.editando = None;
                            self.rascunho.clear();
                        } else if self.resposta_pendente.is_some() {
                            self.resposta_pendente = None;
                        } else if self.video_em_tela_cheia.is_some() {
                            return self.sai_da_tela_cheia();
                        } else if let Some(m) = self.volta_na_praca() {
                            return self.xadrez_update(m);
                        } else if let Some(w) = &mut self.wordle
                            && w.modo != ui::wordle::ModoWordle::Minimizado
                        {
                            w.modo = ui::wordle::ModoWordle::Minimizado;
                        } else if self.xadrez.as_ref().is_some_and(|x| x.revisando()) {
                            return self.xadrez_update(ui::xadrez::XadrezMsg::SaiDaRevisao);
                        } else if self
                            .xadrez
                            .as_ref()
                            .is_some_and(|x| x.modo != ui::wordle::ModoWordle::Minimizado)
                        {
                            return self.xadrez_update(ui::xadrez::XadrezMsg::Modo(
                                ui::wordle::ModoWordle::Minimizado,
                            ));
                        }
                    } else if let Some(m) = self.tecla_do_xadrez(&key) {
                        return self.xadrez_update(m);
                    } else if self.ptt.ativo
                        && self.na_chamada
                        && !repeat
                        && ptt::corresponde_completo(&self.ptt.tecla, &key, Some(&physical_key))
                        && !self.ptt_transmitindo
                    {
                        self.ptt_transmitindo = true;
                        self.manda(Comando::PttTransmitindo(true));
                    } else if let Some(t) = texto
                        && self.digita_sem_foco(&key, &physical_key, modifiers, &t)
                    {
                        return self.escreve(&t);
                    }
                }
                iced::Event::Keyboard(iced::keyboard::Event::KeyReleased {
                    key,
                    physical_key,
                    ..
                }) if self.ptt.ativo
                    && self.ptt_transmitindo
                    && ptt::corresponde_completo(&self.ptt.tecla, &key, Some(&physical_key)) =>
                {
                    self.ptt_transmitindo = false;
                    self.manda(Comando::PttTransmitindo(false));
                }
                _ => {}
            },
            Msg::FechaAviso => self.aviso = None,
            Msg::DispensaAvisoEco => self.aviso_eco = false,
            Msg::AlternaPainelGif => {
                self.alterna_painel(PainelFlutuante::Gif);
                if self.painel == Some(PainelFlutuante::Gif) {
                    return self.prepara_gifs();
                }
            }
            Msg::Seletor(m) => return self.aplica_seletor(m),
            Msg::GifBaixado { id, bytes } => {
                crate::gifanim::prepara(&crate::gifanim::chave_mensagem(&id), bytes.clone());
                self.imagens.insert(id, image::Handle::from_bytes(bytes));
            }
            Msg::EnviaGif(url) => {
                let resposta_a = self.resposta_pendente.take();
                self.manda_mensagem(String::new(), None, Some(url), resposta_a, None);
                if self.painel == Some(PainelFlutuante::Gif) {
                    self.painel = None;
                }
            }
            Msg::VotaEnquete { id, opcao } => {
                self.manda(Comando::VotarEnquete { id, opcao });
            }
            Msg::AlternaMenuSussurro => self.alterna_painel(PainelFlutuante::Sussurro),
            Msg::AlternaAlvoSussurro { uid, nome } => {
                let alvo = ui::chat::AlvoSussurro { uid, nome };
                if let Some(pos) = self
                    .sussurro_alvos
                    .iter()
                    .position(|a| a.uid == alvo.uid && a.nome == alvo.nome)
                {
                    self.sussurro_alvos.remove(pos);
                } else {
                    self.sussurro_alvos.push(alvo);
                }
                self.erro_sussurro = None;
            }
            Msg::IniciaSussurro { uid, nome } => {
                self.sussurro_alvos = vec![ui::chat::AlvoSussurro { uid, nome }];
                self.painel = None;
                self.erro_sussurro = None;
            }
            Msg::LimpaSussurro => {
                self.sussurro_alvos.clear();
                self.erro_sussurro = None;
            }
            Msg::Historico(m) => return self.aplica_historico(m),
            Msg::BuscaChatInput(v) => {
                if v.is_empty() {
                    self.historico.achadas = None;
                } else {
                    self.painel = Some(PainelFlutuante::Busca);
                }
                self.busca_chat = v;
            }
            Msg::LimpaNaoLidas => {
                return self.aplica_historico(ui::historico::HistoricoMsg::Presente);
            }
            Msg::AlternarQuadro => {
                self.quadro.aberto = !self.quadro.aberto;
            }
            Msg::Wordle(m) => return self.wordle_update(m),
            Msg::Xadrez(m) => return self.xadrez_update(m),
            Msg::WordleDevTrocou(res) => match res {
                Ok(()) => {
                    if let Some(w) = &mut self.wordle {
                        w.atual.clear();
                        w.erro = None;
                        w.rodada_dia = None;
                    }
                    return Task::batch([
                        Task::done(Msg::Toast(
                            "A palavra do Wordle foi trocada com sucesso!".to_string(),
                        )),
                        Task::done(Msg::Wordle(ui::wordle::WordleMsg::Abre(None))),
                        Task::done(Msg::Wordle(ui::wordle::WordleMsg::CarregaGrupo(None))),
                    ]);
                }
                Err(e) => {
                    return Task::done(Msg::Toast(format!("Erro ao sortear nova palavra: {e}")));
                }
            },
            Msg::Quadro(qmsg) => match qmsg {
                ui::quadro::QuadroMsg::NovoPonto(x, y) => {
                    if let Some(pontos) = &mut self.quadro.traco_em_andamento {
                        pontos.push(x);
                        pontos.push(y);
                    } else {
                        self.quadro.traco_em_andamento = Some(vec![x, y]);
                    }
                }
                ui::quadro::QuadroMsg::FinalizarTraco => {
                    if let Some(pontos) = self.quadro.traco_em_andamento.take()
                        && pontos.len() >= 2
                    {
                        let traco = ui::quadro::Traco {
                            c: self.quadro.cor_atual.clone(),
                            l: self.quadro.espessura_atual,
                            p: pontos,
                            b: if self.quadro.borracha { 1 } else { 0 },
                        };
                        self.quadro.adicionar_traco(traco.clone());
                        self.manda(Comando::EnviarTraco(traco));
                    }
                }
                ui::quadro::QuadroMsg::MudarCor(cor) => {
                    self.quadro.cor_atual = cor;
                    self.quadro.borracha = false;
                }
                ui::quadro::QuadroMsg::MudarEspessura(esp) => {
                    self.quadro.espessura_atual = esp;
                }
                ui::quadro::QuadroMsg::AlternarBorracha => {
                    self.quadro.borracha = !self.quadro.borracha;
                }
                ui::quadro::QuadroMsg::LimparQuadro => {
                    self.quadro.limpar();
                    self.manda(Comando::LimparQuadro);
                }
                ui::quadro::QuadroMsg::Fechar => {
                    self.quadro.aberto = false;
                }
            },
            Msg::AlternarRoletas => {
                self.roletas.aberto = !self.roletas.aberto;
            }
            Msg::Roleta(rmsg) => match rmsg {
                ui::roleta::RoletaMsg::Selecionar(id) => {
                    self.roletas.selecionar(id);
                }
                ui::roleta::RoletaMsg::NovaRoleta => {
                    self.roletas.nova_roleta();
                }
                ui::roleta::RoletaMsg::RascunhoNome(n) => {
                    self.roletas.rascunho_nome = n;
                }
                ui::roleta::RoletaMsg::RascunhoOpcoes(o) => {
                    self.roletas.rascunho_opcoes = o;
                }
                ui::roleta::RoletaMsg::Salvar => {
                    let nome = self.roletas.rascunho_nome.trim().to_string();
                    let opcoes: Vec<String> = self
                        .roletas
                        .rascunho_opcoes
                        .split(['\n', ','])
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if opcoes.len() < 2 {
                        self.roletas.erro =
                            Some("A roleta precisa de pelo menos duas opções.".to_string());
                    } else {
                        self.roletas.erro = None;
                        let nome_final = if nome.is_empty() {
                            "Roleta".to_string()
                        } else {
                            nome
                        };
                        if let Some(r) = self.roletas.roleta_atual()
                            && self.roletas.roleta_selecionada_id.is_some()
                        {
                            self.manda(Comando::EditarRoleta {
                                id: r.id.clone(),
                                nome: nome_final,
                                opcoes,
                            });
                        } else {
                            self.manda(Comando::CriarRoleta {
                                nome: nome_final,
                                opcoes,
                            });
                        }
                    }
                }
                ui::roleta::RoletaMsg::Apagar(id) => {
                    self.manda(Comando::ApagarRoleta(id));
                    self.roletas.nova_roleta();
                }
                ui::roleta::RoletaMsg::Girar(id) => {
                    self.manda(Comando::GirarRoleta(id));
                }
                ui::roleta::RoletaMsg::TickAnimacao => {
                    self.roletas.atualizar_animacao();
                }
                ui::roleta::RoletaMsg::Fechar => {
                    self.roletas.aberto = false;
                }
            },
            Msg::AlternarCriadorEnquete => {
                if self.criador_enquete.aberto {
                    self.criador_enquete.fechar();
                } else {
                    self.criador_enquete.abrir();
                }
            }
            Msg::Enquete(emsg) => match emsg {
                ui::enquete::EnqueteMsg::Duracao(d) => {
                    self.criador_enquete.duracao = d;
                }
                ui::enquete::EnqueteMsg::Escolhe(id, opcao) => {
                    self.votando.entry(id).or_default().escolha = Some(opcao);
                }
                ui::enquete::EnqueteMsg::Resultados(id) => {
                    let v = self.votando.entry(id.clone()).or_default();
                    v.resultados = !v.resultados;
                    v.antes.clear();
                    ui::enquete::anima(&id);
                }
                ui::enquete::EnqueteMsg::Pergunta(p) => {
                    self.criador_enquete.pergunta = p;
                }
                ui::enquete::EnqueteMsg::Opcao(i, val) => {
                    if let Some(op) = self.criador_enquete.opcoes.get_mut(i) {
                        *op = val;
                    }
                }
                ui::enquete::EnqueteMsg::AdicionarOpcao => {
                    self.criador_enquete.adicionar_opcao();
                }
                ui::enquete::EnqueteMsg::RemoverOpcao(i) => {
                    self.criador_enquete.remover_opcao(i);
                }
                ui::enquete::EnqueteMsg::Criar => match self.criador_enquete.validar() {
                    Ok((pergunta, opcoes)) => {
                        let enquete =
                            sala::Enquete::nova(pergunta, opcoes, self.criador_enquete.duracao.0);
                        self.manda_mensagem(String::new(), None, None, None, Some(enquete));
                        self.criador_enquete.fechar();
                    }
                    Err(err) => {
                        self.criador_enquete.erro = Some(err);
                    }
                },
                ui::enquete::EnqueteMsg::Fechar => {
                    self.criador_enquete.fechar();
                }
            },
            _ => {}
        }
        Task::none()
    }
}

impl SalaAberta {
    /// Tira a seleção de todos os textos de mensagem, menos `menos`.
    pub(crate) fn limpa_selecoes(&mut self, menos: Option<&str>) {
        for (k, sel) in &mut self.selecionaveis {
            if Some(k.as_str()) != menos && sel.conteudo.selection().is_some() {
                sel.conteudo
                    .perform(iced::widget::text_editor::Action::Move(
                        iced::widget::text_editor::Motion::DocumentStart,
                    ));
            }
        }
    }

    /// The field shows `rascunho`, which many places write to directly.
    pub(crate) fn sincroniza_campo(&mut self) {
        use iced::widget::text_editor::{Action, Content, Motion};
        if self.campo.text() != self.rascunho {
            self.campo = Content::with_text(&self.rascunho);
            self.campo.perform(Action::Move(Motion::DocumentEnd));
        }
    }

    /// Nothing on the screen took this key: does it start a message? As in
    /// Discord, no click on the field is needed.
    fn digita_sem_foco(
        &self,
        key: &iced::keyboard::Key,
        fisica: &iced::keyboard::key::Physical,
        modifiers: iced::keyboard::Modifiers,
        texto: &str,
    ) -> bool {
        let fala = self.ptt.ativo
            && self.na_chamada
            && ptt::corresponde_completo(&self.ptt.tecla, key, Some(fisica));
        !fala
            && !texto.trim().is_empty()
            && !texto.chars().any(char::is_control)
            && !modifiers.control()
            && !modifiers.alt()
            && !modifiers.logo()
            && self.campo_a_vista()
    }

    /// Nothing is open over the conversation, so what is typed or pasted with
    /// no field in focus is for the message.
    fn campo_a_vista(&self) -> bool {
        use ui::wordle::ModoWordle::Minimizado;
        self.painel.is_none()
            && self.video_em_tela_cheia.is_none()
            && self.praca.is_none()
            && self.wordle.as_ref().is_none_or(|w| w.modo == Minimizado)
            && self.xadrez.as_ref().is_none_or(|x| x.modo == Minimizado)
            && !crate::anim::ha_janela()
    }

    /// Types `t` where the cursor is and leaves the field ready to go on.
    fn escreve(&mut self, t: &str) -> Task<Msg> {
        use iced::widget::text_editor::{Action, Edit};
        self.sincroniza_campo();
        self.campo
            .perform(Action::Edit(Edit::Paste(std::sync::Arc::new(
                t.to_string(),
            ))));
        self.update(Msg::Rascunho(self.campo.text()))
            .chain(iced::widget::operation::focus("chat-rascunho-input"))
    }

    /// Garante um texto selecionável para cada trecho de texto das mensagens
    /// (e joga fora os de mensagens que sumiram ou mudaram).
    pub(crate) fn sincroniza_selecionaveis(&mut self) {
        for m in &self.mensagens {
            if m.sistema.is_some() || self.blocos.get(&m.id).is_some_and(|(t, _)| *t == m.texto) {
                continue;
            }
            let blocos = ui::marcacao::blocos(&m.texto);
            for (idx, b) in blocos.iter().enumerate() {
                self.selecionaveis.insert(
                    format!("{}#{idx}", m.id),
                    ui::selecionavel::TextoSelecionavel::novo(b),
                );
            }
            let tipos = blocos.into_iter().map(|b| b.tipo).collect();
            self.blocos.insert(m.id.clone(), (m.texto.clone(), tipos));
        }
        let vivas: std::collections::HashSet<&str> =
            self.mensagens.iter().map(|m| m.id.as_str()).collect();
        self.blocos.retain(|id, _| vivas.contains(id.as_str()));
        self.selecionaveis.retain(|k, _| {
            k.rsplit_once('#').is_some_and(|(id, n)| {
                let n = n.parse().unwrap_or(usize::MAX);
                self.blocos.get(id).is_some_and(|(_, t)| n < t.len())
            })
        });
    }
}

/// Muda o modo da janela (tela cheia do sistema ou janela normal).
impl SalaAberta {
    /// Sai da tela cheia do vídeo e, se era a exclusiva, devolve a janela.
    pub(crate) fn sai_da_tela_cheia(&mut self) -> Task<Msg> {
        self.video_em_tela_cheia = None;
        if std::mem::take(&mut self.tela_cheia_exclusiva) {
            Task::done(Msg::ModoDaJanela(iced::window::Mode::Windowed))
        } else {
            Task::none()
        }
    }
}
