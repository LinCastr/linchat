//! `App`: construção, título e bandeja.

use super::*;

impl App {
    /// Keys that belong to the popup over the message field while it is open.
    pub(crate) fn usa_sugestoes(&mut self, msg: &Msg) -> Option<Task<Msg>> {
        use iced::keyboard::{Event, Key, key::Named};
        let tecla = match msg {
            Msg::EnviaChat => Named::Enter,
            Msg::EventoIced(iced::Event::Keyboard(Event::KeyPressed {
                key:
                    Key::Named(k @ (Named::ArrowUp | Named::ArrowDown | Named::Tab | Named::Escape)),
                ..
            })) => *k,
            _ => return None,
        };
        let meu_usuario = self.eu.as_ref().and_then(|e| e.usuario.as_deref());
        let Tela::Sala(s) = &mut self.tela else {
            return None;
        };
        if s.sugestoes_fechadas {
            return None;
        }
        let conversa = (self.avisos.conversas.iter()).find(|c| c.id == s.entrada.sala);
        let itens = ui::sugestoes::para(&s.rascunho, conversa, meu_usuario);
        let n = itens.len();
        let atual = itens.get(s.sugestao.min(n.checked_sub(1)?))?;
        match tecla {
            Named::ArrowUp => s.sugestao = (s.sugestao + n - 1) % n,
            Named::ArrowDown => s.sugestao = (s.sugestao + 1) % n,
            Named::Escape => s.sugestoes_fechadas = true,
            Named::Enter if atual.completa(&s.rascunho) => return None,
            _ => return Some(Task::done(atual.escolhe())),
        }
        Some(Task::none())
    }

    pub(crate) fn destinos_do_trocador(&self) -> Vec<ui::trocador::Destino<'_>> {
        let Some(t) = &self.trocador else {
            return Vec::new();
        };
        ui::trocador::destinos(
            &t.busca,
            &self.avisos,
            self.amigos_cache.as_ref().map_or(&[], |a| &a.amigos),
            self.eu.as_ref().and_then(|e| e.usuario.as_deref()),
            match &self.tela {
                Tela::Sala(s) => Some(s.entrada.sala.as_str()),
                _ => None,
            },
        )
    }

    /// Ctrl+K and, with the quick switcher open, the keys it uses.
    pub(crate) fn usa_trocador(&mut self, msg: &Msg) -> Option<Task<Msg>> {
        use iced::keyboard::{Event, Key, key::Named};
        let Msg::EventoIced(iced::Event::Keyboard(Event::KeyPressed { key, modifiers, .. })) = msg
        else {
            return None;
        };
        if modifiers.command()
            && !modifiers.shift()
            && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("k"))
        {
            if self.token.is_none() || self.trocador.take().is_some() {
                return Some(Task::none());
            }
            self.trocador = Some(Default::default());
            return Some(iced::widget::operation::focus(ui::trocador::CAMPO));
        }
        self.trocador.as_ref()?;
        let destinos = self.destinos_do_trocador();
        let n = destinos.len();
        let abre = |i: usize| destinos.get(i).map(ui::trocador::Destino::abre);
        let i = self.trocador.as_ref()?.escolhida;
        let (nova, saida) = match key {
            Key::Named(Named::ArrowDown) => ((i + 1) % n.max(1), None),
            Key::Named(Named::ArrowUp) => ((i + n.max(1) - 1) % n.max(1), None),
            Key::Named(Named::Enter) => (i, abre(i)),
            Key::Named(Named::Escape) => {
                self.trocador = None;
                return Some(Task::none());
            }
            _ => return None,
        };
        if let Some(m) = saida {
            self.trocador = None;
            return Some(Task::done(m));
        }
        if let Some(t) = &mut self.trocador {
            t.escolhida = nova;
        }
        Some(Task::none())
    }

    pub(crate) fn abre_menu(&mut self, alvo: AlvoMenu) {
        self.menu_contexto = Some(MenuContexto {
            alvo,
            x: self.cursor.x,
            y: self.cursor.y,
            ancora: ui::fluido::ancora(self.cursor),
        });
    }

    /// The profile editor differs from what is saved.
    pub(crate) fn perfil_alterado(&self) -> bool {
        let (Some(ed), Some(eu)) = (&self.modal_meu_perfil, &self.eu) else {
            return false;
        };
        let p = eu.perfil.as_ref();
        let salvo = |v: Option<&String>| v.cloned().unwrap_or_default();
        ed.nome != eu.name
            || ed.bio != salvo(p.and_then(|p| p.bio.as_ref()))
            || salvo(ed.cor.as_ref()) != salvo(p.and_then(|p| p.cor.as_ref()))
    }

    /// Picture of someone I know: me, a friend or a member of my conversations.
    pub(crate) fn foto_de(&self, uid: &str) -> Option<String> {
        if self.avisos.meu_uid() == Some(uid) {
            return self.eu.as_ref()?.avatar.clone();
        }
        let amigo = self
            .amigos_cache
            .iter()
            .flat_map(|a| &a.amigos)
            .find(|p| p.uid == uid)
            .and_then(|p| p.avatar.clone());
        amigo.or_else(|| {
            self.avisos
                .conversas
                .iter()
                .flat_map(|c| &c.membros)
                .find(|m| m.uid == uid)
                .and_then(|m| m.avatar.clone())
        })
    }

    /// Porta de entrada do `update`: trata a mensagem e, em seguida, pede as
    /// fotos que ficaram faltando (a tela só desenha, nunca busca).
    pub(crate) fn update(&mut self, msg: Msg) -> Task<Msg> {
        let msg = match msg {
            Msg::EventoDe(id, ev) if id == self.janela_id => Msg::EventoIced(ev),
            Msg::EventoDe(id, ev) => match self.evento_da_janela_do_video(id, ev) {
                Some(m) => m,
                None => return Task::none(),
            },
            m => m,
        };
        let msg = match msg {
            Msg::Saiu(m) => {
                anim::fim_saida();
                *m
            }
            m if self.fecha_janela(&m) && anim::comeca_saida() => {
                return Task::perform(tokio::time::sleep(anim::SAIDA), move |_| {
                    Msg::Saiu(Box::new(m.clone()))
                });
            }
            m => m,
        };
        if !matches!(
            msg,
            Msg::TickGif | Msg::TickCosmeticos | Msg::AnimTick | Msg::CosmeticoPronto
        ) {
            crate::cosmeticos::cutuca();
        }
        let editava = matches!(&self.tela, Tela::Sala(s) if s.editando.is_some());
        let presas = match &self.tela {
            Tela::Sala(s) => {
                let textos = s.enviando.iter().filter(|e| e.demora());
                let textos: Vec<_> = textos.map(|e| e.texto.clone()).collect();
                (!textos.is_empty()).then(|| (s.entrada.sala.clone(), textos.join("\n")))
            }
            _ => None,
        };
        let tarefa = self.atualiza(msg);
        let tarefa = Task::batch([tarefa, self.acerta_janela_do_video()]);
        // Closing the conversation ends its connection, and what was still
        // waiting to go out with it: back to the draft.
        if let Some((sala, texto)) = presas
            && !matches!(&self.tela, Tela::Sala(s) if s.entrada.sala == sala)
            && self
                .chamada_ativa
                .as_ref()
                .is_none_or(|c| c.entrada.sala != sala)
        {
            let guardado = self.rascunhos.entry(sala).or_default();
            *guardado = format!("{texto}\n{guardado}").trim().to_string();
        }
        if let Tela::Sala(s) = &mut self.tela {
            // While editing, the field holds an old message; what was being
            // written comes back afterwards.
            if editava && s.editando.is_none() && s.rascunho.is_empty() {
                let guardado = self.rascunhos.get(&s.entrada.sala);
                s.rascunho = guardado.cloned().unwrap_or_default();
            }
            s.sincroniza_campo();
            if s.editando.is_none() {
                let guardado = self.rascunhos.entry(s.entrada.sala.clone()).or_default();
                if *guardado != s.rascunho {
                    guardado.clone_from(&s.rascunho);
                }
            }
        }
        let mut pedidos = self.pede_imagens();
        pedidos.extend(
            crate::cosmeticos::pedidos()
                .into_iter()
                .map(|(url, animar)| baixa_cosmetico(self.srv.clone(), url, animar)),
        );
        if pedidos.is_empty() {
            tarefa
        } else {
            Task::batch([tarefa, Task::batch(pedidos)])
        }
    }

    /// Messages that take a window or popup off the screen: they wait for its
    /// exit animation (see `update`).
    fn fecha_janela(&self, m: &Msg) -> bool {
        use iced::keyboard::{Event, Key, key::Named};
        match m {
            Msg::FechaConfiguracoes
            | Msg::FechaModalPerfil
            | Msg::FechaLoja
            | Msg::FechaEstiloNome
            | Msg::FechaFoto
            | Msg::FechaVisaoJogo
            | Msg::FechaEncaminhar
            | Msg::FechaTrocador
            | Msg::FechaFavoritos
            | Msg::FechaStatusCustom
            | Msg::FechaManual
            | Msg::FechaPainelDiagnostico
            | Msg::FechaPopupVoz
            | Msg::FechaMenuContexto
            | Msg::FechaPainel
            | Msg::CancelaTela
            | Msg::CancelaPreviaCamera
            | Msg::CancelaAcaoCritica
            | Msg::GrupoCancela
            | Msg::EditaGrupoCancela
            | Msg::Quadro(ui::quadro::QuadroMsg::Fechar)
            | Msg::Roleta(ui::roleta::RoletaMsg::Fechar)
            | Msg::Enquete(ui::enquete::EnqueteMsg::Fechar) => true,
            Msg::AlternaMenuStatus => self.menu_status_aberto,
            Msg::ArquivoPorCima(false) => self.arquivo_por_cima,
            // Esc first cancels these, and the window stays.
            Msg::EventoIced(iced::Event::Keyboard(Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            })) => {
                self.capturando_atalho.is_none()
                    && self.jogos_reg_renomeando.is_none()
                    && !matches!(&self.tela, Tela::Sala(s) if s.capturando_ptt)
            }
            _ => false,
        }
    }

    /// Endereços de foto que as telas abertas vão querer desenhar.
    fn urls_de_imagens(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        v.extend(self.eu.as_ref().and_then(|e| e.avatar.clone()));
        v.extend(
            self.modal_outro_perfil
                .as_ref()
                .and_then(|p| p.avatar.clone()),
        );
        // Capas dos jogos das listas (minhas e do perfil aberto).
        let capas = |l: &api::ListasJogos| -> Vec<String> {
            l.favorito
                .iter()
                .chain(&l.gosto)
                .chain(&l.quero)
                .map(|j| api::capa_url(j.id))
                .collect()
        };
        if let Some(ed) = &self.modal_meu_perfil {
            v.extend(capas(&ed.jogos.listas));
        }
        for p in self.modal_outro_perfil.iter().chain(self.previas.values()) {
            v.extend(capas(&p.listas));
        }
        // Capas de música das atividades à vista (precisam ser https).
        let artes = |a: &api::Atividade| a.musica.as_ref().and_then(|m| m.arte.clone());
        for val in self.avisos.atividade_amigos.values() {
            if let Ok(a) = serde_json::from_value::<api::Atividade>(val.clone()) {
                v.extend(artes(&a));
            }
        }
        if let Some(a) = &self.atividade_atual {
            v.extend(artes(a));
        }
        // Capas dos jogos: da atividade (minha e dos amigos) e da lista registrada.
        let capa_do_jogo =
            |a: &api::Atividade| a.jogo.as_ref().and_then(|j| j.capa).map(api::capa_url);
        for val in self.avisos.atividade_amigos.values() {
            if let Ok(a) = serde_json::from_value::<api::Atividade>(val.clone()) {
                v.extend(capa_do_jogo(&a));
            }
        }
        if let Some(a) = &self.atividade_atual {
            v.extend(capa_do_jogo(a));
        }
        if self.modal_config == Some(ui::configuracoes::AbaConfig::JogosRegistrados) {
            v.extend(
                self.jogos_reg
                    .iter()
                    .filter_map(|j| j.capa)
                    .map(api::capa_url),
            );
        }
        for c in &self.avisos.conversas {
            v.extend(c.icone.clone().filter(|u| u.starts_with('/')));
            for m in &c.membros {
                v.extend(m.avatar.clone());
                v.extend(m.banner_url.clone());
            }
        }
        if let Some(g) = &self.gif_perfil {
            v.extend(g.resultados.iter().map(|g| g.previa.clone()));
        }
        // Prévias de GIF e GIF escolhido na janela de editar grupo.
        if let Some(m) = &self.modal_editar_grupo {
            v.extend(m.resultados_gif.iter().map(|g| g.previa.clone()));
            if let Some(ui::editar_grupo::IconeNovo::Gif(u)) = &m.novo_icone {
                v.push(u.clone());
            }
        }
        match &self.tela {
            Tela::Sala(s) => v.extend(s.pessoas.iter().filter_map(|p| p.avatar.clone())),
            Tela::Salas(s) => {
                if let Some(a) = &s.amigos {
                    for c in a.amigos.iter().chain(&a.recebidos).chain(&a.enviados) {
                        v.extend(c.avatar.clone());
                    }
                }
            }
            _ => {}
        }
        v
    }

    /// Pede as capas dos jogos das listas abertas (minhas e do perfil que estou vendo).
    /// O toque deve soar? Para quem está sendo chamado, enquanto houver toque.
    /// Para quem chamou: enquanto ninguém além de mim estiver na chamada e
    /// ainda houver gente sendo chamada (alguém entrou ou parou de chamar: cala).
    /// The cameras plugged in now, and which of them to use.
    pub(crate) fn le_cameras(&mut self) {
        self.cameras = captura_camera::lista_cameras();
        self.camera_selecionada = dispositivos::camera_preferida(
            &self.cameras,
            dispositivos::carrega_config().camera.as_ref(),
        );
    }

    /// Who owns the microphone and the speakers: the call, on screen or in the
    /// background, and without a call the open conversation.
    pub(crate) fn sala_do_audio(&mut self) -> Option<&mut SalaAberta> {
        let na_tela = match &self.tela {
            Tela::Sala(s) => s.na_chamada || self.chamada_ativa.is_none(),
            _ => false,
        };
        match &mut self.tela {
            Tela::Sala(s) if na_tela => Some(s),
            _ => self.chamada_ativa.as_deref_mut(),
        }
    }

    /// The open conversation and the one of the call in the background.
    pub(crate) fn salas_abertas(&mut self) -> impl Iterator<Item = &mut SalaAberta> {
        let na_tela = match &mut self.tela {
            Tela::Sala(s) => Some(&mut **s),
            _ => None,
        };
        na_tela.into_iter().chain(self.chamada_ativa.as_deref_mut())
    }

    /// The name of the conversation I am in a call in.
    pub(crate) fn titulo_da_chamada(&self) -> Option<String> {
        match &self.tela {
            Tela::Sala(s) if s.na_chamada => Some(s.titulo.clone()),
            _ => self.chamada_ativa.as_ref().map(|c| c.titulo.clone()),
        }
    }

    /// Fecha o popup da seta do microfone e para o medidor que ele ligou.
    pub(crate) fn fecha_popup_voz(&mut self) {
        if self.popup_voz.take().is_none() {
            return;
        }
        if let Tela::Sala(s) = &mut self.tela {
            s.popup_voz_aberto = false;
        }
        if let Some(ca) = &mut self.chamada_ativa {
            ca.popup_voz_aberto = false;
        }
    }

    /// With push to talk the key decides, not the level.
    pub(crate) fn aplica_sensibilidade(&self) {
        crate::escuta::define_limiar(self.painel_audio.sensibilidade.filter(|_| !self.ptt.ativo));
    }

    /// Whether something on the screen shows the microphone's level.
    pub(crate) fn escuta(&self) -> Option<crate::escuta::Escuta> {
        let pa = &self.painel_audio;
        let na_aba = self.modal_config == Some(ui::configuracoes::AbaConfig::VozVideo);
        let testando = pa.testando_mic && na_aba;
        let mostra = testando || self.popup_voz.is_some() || (na_aba && pa.sensibilidade.is_some());
        (mostra && self.janela_aberta).then(|| crate::escuta::Escuta {
            alvo: pa
                .entradas
                .iter()
                .find(|d| Some(&d.guid) == pa.entrada_selecionada.as_ref())
                .map(|d| d.nome.clone()),
            suprime: pa.supressao_ruido,
            tocar: testando,
        })
    }

    pub(crate) fn toque_devido(&self) -> Option<som::Toque> {
        if !self.avisos.toques.is_empty() {
            return Some(som::Toque::Recebendo);
        }
        let meu = self.avisos.meu_uid()?;
        self.avisos
            .chamando
            .iter()
            .any(|(conv, chamando)| {
                !chamando.is_empty()
                    && self.avisos.chamadas.get(conv).is_some_and(|dentro| {
                        dentro.iter().any(|u| u == meu) && dentro.iter().all(|u| u == meu)
                    })
            })
            .then_some(som::Toque::Chamando)
    }

    /// Grava os cosméticos (e já mostra: o servidor confirma depois).
    pub(crate) fn salva_cosmeticos(&mut self, e: crate::cosmeticos::Escolha) -> Task<Msg> {
        let (Some(token), Some(uid)) = (self.token.clone(), self.avisos.meu_uid()) else {
            return Task::none();
        };
        crate::cosmeticos::define_pessoa(uid, Some(e.clone()));
        let srv = self.srv.clone();
        em_segundo_plano(
            move || api::salva_cosmeticos(&srv, &token, &e).map_err(|e| format!("{e:#}")),
            Msg::CosmeticosSalvos,
        )
    }

    pub(crate) fn pede_capas(&self) -> Task<Msg> {
        Task::batch(self.pede_imagens())
    }

    /// Grava as minhas listas de jogos no servidor.
    pub(crate) fn salva_listas(&self) -> Task<Msg> {
        let (Some(token), Some(ed)) = (self.token.clone(), &self.modal_meu_perfil) else {
            return Task::none();
        };
        let (srv, listas) = (self.srv.clone(), ed.jogos.listas.clone());
        em_segundo_plano(
            move || api::salva_listas(&srv, &token, &listas).map_err(|e| format!("{e:#}")),
            Msg::JogosSalvos,
        )
    }

    /// Texto selecionado numa mensagem da conversa aberta, se houver.
    pub(crate) fn selecao_de_mensagem(&self) -> Option<String> {
        let Tela::Sala(s) = &self.tela else {
            return None;
        };
        s.selecionaveis
            .values()
            .find_map(|t| t.conteudo.selection())
            .filter(|t| !t.is_empty())
    }

    fn pede_imagens(&self) -> Vec<Task<Msg>> {
        self.urls_de_imagens()
            .into_iter()
            .filter(|u| avatar::precisa_baixar(u))
            .map(|u| baixa_imagem_de_perfil(self.srv.clone(), self.token.clone(), u))
            .collect()
    }

    pub(crate) fn novo() -> (Self, Task<Msg>) {
        const TAMANHO: iced::Size = iced::Size::new(1100.0, 720.0);
        let na_bandeja = std::env::args().any(|a| a == NA_BANDEJA);
        let srv = Servidor::padrao();
        std::thread::spawn(avatar::limpa_cache_antigo);
        let token = api::sessao_salva();
        let tarefa = match &token {
            Some(t) => pede_sessao(&srv, t),
            None => Task::done(Msg::Sessao(Ok(None))),
        };
        let (janela_id, abre_janela) = iced::window::open(janela(TAMANHO));
        let ptt = ptt::carrega_config();
        let cfg_audio = dispositivos::carrega_config();
        let cameras = captura_camera::lista_cameras();
        let camera_selecionada =
            dispositivos::camera_preferida(&cameras, cfg_audio.camera.as_ref());
        let espelhar_camera = !cfg_audio.camera_sem_espelho;
        captura_camera::ESPELHO.store(espelhar_camera, std::sync::atomic::Ordering::Relaxed);
        let painel_audio = PainelAudio {
            entradas: Vec::new(),
            saidas: Vec::new(),
            entrada_selecionada: cfg_audio.entrada_guid.filter(|g| !g.is_empty()),
            saida_selecionada: cfg_audio.saida_guid.filter(|g| !g.is_empty()),
            testando_mic: false,
            nivel_mic: 0.0,
            supressao_ruido: cfg_audio.supressao_ruido,
            sensibilidade: cfg_audio.sensibilidade,
        };
        crate::escuta::define_limiar(cfg_audio.sensibilidade.filter(|_| !ptt.ativo));
        let cfg_aparencia = tema::carrega_aparencia_salva();
        let cfg_bandeja = ui::bandeja::carrega_config();
        (
            App {
                srv,
                token,
                eu: None,
                tela: Tela::Carregando { sem_conexao: false },
                chamada_ativa: None,
                modal_meu_perfil: None,
                modal_outro_perfil: None,
                previas: Default::default(),
                ver_perfil: Default::default(),
                atividade_atual: None,
                atividade_enviada_em: None,
                jogos_reg: Vec::new(),
                jogos_reg_filtro: String::new(),
                processos_abertos: Vec::new(),
                modal_config: None,
                editar_perfil_janela: false,
                painel_audio,
                cameras,
                camera_selecionada,
                espelhar_camera,
                perfil_tela: ui::tela::ConfigCompartilharTela::guardada().perfil,
                arquivo_por_cima: false,
                ptt,
                capturando_ptt: false,
                portal_global_ativo: false,
                densidade: cfg_aparencia.densidade,
                painel_diag_aberto: false,
                metricas_servidor: None,
                carregando_metricas: false,
                modal_confirmacao: None,
                modal_manual_aberto: false,
                filtro_manual: String::new(),
                minimizar_para_bandeja: cfg_bandeja.minimizar_para_bandeja,
                handle_bandeja: None,
                atualizacao: None,
                atualizacao_status: None,
                atualizando: false,
                tentou_auto: false,
                avisos: avisos::EstadoAvisos::default(),
                filtro_conversas: String::new(),
                menu_status_aberto: false,
                popup_voz: None,
                pedidos_pendentes: 0,
                titulos_extra: HashMap::new(),
                menu_contexto: None,
                atalhos: atalhos::Atalhos::carrega(),
                capturando_atalho: None,
                aviso_atalho: None,
                toque_sonoro: None,
                previa_do_toque: None,
                janela_focada: !na_bandeja,
                modal_grupo: None,
                modal_status_custom: None,
                loja: None,
                estilo_nome: None,
                presenca_aberta: false,
                presenca_fecha_em: None,
                volume_mic: None,
                volume_saida: None,
                modal_encaminhar: None,
                trocador: None,
                rascunhos: HashMap::new(),
                modal_favoritos: None,
                toast: None,
                modal_editar_grupo: None,
                gif_perfil: None,
                amigos_cache: None,
                erro_global: None,
                cursor: iced::Point::ORIGIN,
                janela: TAMANHO,
                janela_aberta: !na_bandeja,
                janela_id,
                janela_do_video: None,
                prefs_conversas: prefs_conversas::PrefsConversas::carrega(),
                ligar_ao_abrir: None,
                texto_da_previa: String::new(),
                enviar_ao_abrir: None,
                abrir_apos_sair: None,
                avisos_cmd: None,
                modal_foto: None,
                modal_visao_jogo: None,
                jogos_reg_renomeando: None,
                popup_jogo: None,
                busca_config: String::new(),
                secao_config: 0,
            },
            Task::batch([
                if na_bandeja {
                    Task::none()
                } else {
                    abre_janela.discard()
                },
                tarefa,
                Task::done(Msg::VarreAtividade),
                Task::done(Msg::ChecaAtualizacao),
            ]),
        )
    }

    pub(crate) fn titulo(&self) -> String {
        let novas = match self.avisos.total_nao_lidas() {
            0 => String::new(),
            n => format!("({n}) "),
        };
        match &self.tela {
            Tela::Sala(s) => format!("{novas}{} — Linchat", s.titulo),
            _ => format!("{novas}Linchat"),
        }
    }

    /// A conversa "à vista" é a aberta com a janela em foco; só ela não conta
    /// não lidas. Ao ganhar foco, o que chegou nela deixa de ser pendente.
    pub(crate) fn sincroniza_conversa_ativa(&mut self) {
        let antes = self.avisos.conversa_ativa.take();
        self.avisos.conversa_ativa = match &self.tela {
            Tela::Sala(s) if self.janela_focada => Some(s.entrada.sala.clone()),
            _ => None,
        };
        if let Some(id) = self.avisos.conversa_ativa.clone() {
            if antes.as_ref() != Some(&id) {
                notifica::retira(notifica::Alvo::Conversa(id.clone()));
            }
            self.avisos.marca_lida(&id);
        }
    }

    /// Friend request: sound, and a system notification out of the window.
    pub(crate) fn notifica_amizade(&self, caso: &str, nome: &str) {
        let (titulo, corpo) = match caso {
            "pedido" => ("Pedido de amizade", format!("{nome} quer ser seu amigo.")),
            "aceita" => ("Pedido aceito", format!("Você e {nome} agora são amigos.")),
            _ => return,
        };
        if self.prefs_conversas.sons_de_retorno {
            som::toca_retorno(som::Retorno::Mensagem, self.prefs_conversas.volume_efeitos);
        }
        if !self.janela_focada {
            notifica::mostra(notifica::Notificacao {
                titulo: titulo.into(),
                corpo,
                foto: None,
                alvo: notifica::Alvo::Amigos,
                discreta: false,
            });
        }
    }

    /// Notificação do sistema para mensagem de conversa fora de vista,
    /// respeitando "Silenciar conversa" e as preferências de notificação.
    pub(crate) fn notifica_mensagem(&self, ev: &avisos::Evento) {
        let avisos::Evento::Mensagem {
            conversa,
            autor,
            uid,
            previa,
            sys,
            ..
        } = ev
        else {
            return;
        };
        let minha = uid
            .as_deref()
            .is_some_and(|u| Some(u) == self.avisos.meu_uid());
        let a_vista = self.avisos.conversa_ativa.as_deref() == Some(conversa.as_str());
        if sys.is_some() || minha || a_vista {
            return;
        }
        let meu = self.eu.as_ref().and_then(|e| e.usuario.as_deref());
        // Mesma regra do destaque no chat: `@usuario` ou `@nome de exibição`.
        let meu_nome = self.eu.as_ref().map(|e| e.name.as_str()).unwrap_or("");
        let mencao = meu.is_some_and(|u| ui::chat::texto_menciona(previa, u))
            || ui::chat::texto_menciona(previa, meu_nome);
        let silenciada = self.prefs_conversas.silenciadas.contains(conversa);
        let permite = if mencao {
            self.prefs_conversas.notificar_mencoes
        } else {
            !silenciada && self.prefs_conversas.notificar_mensagens
        };
        if !permite {
            return;
        }
        if self.prefs_conversas.sons_de_retorno {
            som::toca_retorno(som::Retorno::Mensagem, self.prefs_conversas.volume_efeitos);
        }
        let nome_conversa = self
            .avisos
            .conversas
            .iter()
            .find(|c| &c.id == conversa && c.tipo == "grupo")
            .map(|c| nome_da_conversa(c, meu))
            .unwrap_or_default();
        let autor = autor.as_deref().unwrap_or("Alguém");
        let tipo = if mencao {
            ui::chat::TipoNotificacaoChat::Mencao
        } else {
            ui::chat::TipoNotificacaoChat::Mensagem
        };
        // How the server names what has no text.
        let previa = match previa.as_str() {
            "[imagem]" => "Enviou uma imagem",
            "[arquivo]" => "Enviou um arquivo",
            "[GIF]" => "Enviou um GIF",
            "[enquete]" => "Abriu uma enquete",
            p => p,
        };
        let (titulo, corpo) = ui::chat::prepara_notificacao_chat(
            tipo,
            &nome_conversa,
            autor,
            previa,
            false,
            false,
            false,
        );
        notifica::mostra(notifica::Notificacao {
            titulo,
            corpo,
            foto: uid.as_deref().and_then(|u| self.foto_de(u)),
            alvo: notifica::Alvo::Conversa(conversa.clone()),
            discreta: !mencao,
        });
    }

    pub(crate) fn atende_toque(&mut self, id: String) -> Task<Msg> {
        self.avisos.toques.retain(|t| t.conversa != id);
        if self.avisos.toques.is_empty() {
            self.toque_sonoro = None;
        }
        // Já na sala da conversa: só entra na chamada.
        if matches!(&self.tela, Tela::Sala(s) if s.entrada.sala == id) {
            return Task::done(Msg::LigarConversa);
        }
        self.ligar_ao_abrir = Some(id.clone());
        Task::done(Msg::AbreSala(id))
    }

    /// The window in front of the others (or as close to it as the desktop lets).
    pub(crate) fn traz_janela(&mut self) -> Task<Msg> {
        if !self.janela_aberta {
            self.janela_aberta = true;
            let (id, abre) = iced::window::open(janela(self.janela));
            self.janela_id = id;
            return abre.discard();
        }
        notifica::foca_no_hyprland();
        Task::batch([
            iced::window::minimize(self.janela_id, false),
            iced::window::gain_focus(self.janela_id),
        ])
    }

    /// A game of chess changed: the open board follows it, and whoever is not
    /// looking at it hears that it is their turn.
    pub(crate) fn xadrez_mudou(&mut self, p: ui::xadrez::Partida) -> Task<Msg> {
        let andou = ui::xadrez::guarda(p.clone());
        // First, because an accepted invitation opens the board by itself.
        let tarefa = match &mut self.tela {
            Tela::Sala(s) => s.xadrez_chegou(&p),
            _ => Task::none(),
        };
        let olhando = self.janela_focada
            && matches!(&self.tela, Tela::Sala(s) if s.xadrez.as_ref().is_some_and(|x| x.id == p.id));
        if andou
            && !olhando
            && self.prefs_conversas.notificar_mensagens
            && let Some((titulo, corpo)) = ui::xadrez::para_avisar(&p, self.avisos.meu_uid())
        {
            notifica::mostra(notifica::Notificacao {
                titulo,
                corpo,
                foto: None,
                alvo: notifica::Alvo::Conversa(p.conversa.clone()),
                discreta: false,
            });
            if !matches!(&self.tela, Tela::Sala(s) if s.entrada.sala == p.conversa)
                && self.prefs_conversas.sons_de_retorno
            {
                som::toca_retorno(
                    som::Retorno::XadrezLance,
                    self.prefs_conversas.volume_efeitos,
                );
            }
        }
        tarefa
    }

    /// Fetches the full profile behind the small card and the column of a
    /// direct conversation.
    pub(crate) fn pede_previa(&self, usuario: String) -> Task<Msg> {
        let Some(token) = self.token.clone() else {
            return Task::none();
        };
        let srv = self.srv.clone();
        em_segundo_plano(
            move || {
                api::busca_perfil(&srv, &token, &usuario)
                    .map(Box::new)
                    .map_err(|e| format!("{e:#}"))
            },
            Msg::PreviaCarregada,
        )
    }

    pub(crate) fn pede_previa_da_conversa(&self) -> Task<Msg> {
        let Tela::Sala(s) = &self.tela else {
            return Task::none();
        };
        let meu_usuario = self.eu.as_ref().and_then(|e| e.usuario.as_deref());
        self.avisos
            .conversas
            .iter()
            .find(|c| c.id == s.entrada.sala)
            .and_then(|c| c.outra_pessoa(meu_usuario)?.usuario.clone())
            .map_or_else(Task::none, |u| self.pede_previa(u))
    }

    pub(crate) fn vai_pras_salas(&mut self) -> Task<Msg> {
        self.tela = Tela::Salas(Salas::default());
        self.atualiza_bandeja();
        Task::done(Msg::CarregaAmigos)
    }

    pub(crate) fn atualiza_bandeja(&self) {
        if let Some(handle) = &self.handle_bandeja {
            let (mutado, em_chamada, sala) = match &self.tela {
                Tela::Sala(s) if s.na_chamada => (s.mudo, true, Some(s.entrada.sala.clone())),
                _ => {
                    if let Some(ca) = &self.chamada_ativa {
                        (ca.mudo, ca.na_chamada, Some(ca.entrada.sala.clone()))
                    } else if let Tela::Sala(s) = &self.tela {
                        (s.mudo, false, Some(s.entrada.sala.clone()))
                    } else {
                        (false, false, None)
                    }
                }
            };
            let minimizar = self.minimizar_para_bandeja;
            let handle = handle.clone();
            tokio::spawn(async move {
                let _ = handle
                    .update(move |tray| {
                        tray.mutado = mutado;
                        tray.em_chamada = em_chamada;
                        tray.sala = sala;
                        tray.minimizar_para_bandeja = minimizar;
                    })
                    .await;
            });
        }
    }
}
