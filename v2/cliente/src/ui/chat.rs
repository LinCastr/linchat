//! Interface de chat e anexo de imagens (C1).

use crate::ui::fluido::button;
use iced::widget::{column, container, row, space, svg, text};
use iced::{Alignment, Element, Length};

use crate::{Msg, destaque, fraco, icones, negrito, tema, texto_perigo};

/// Primeiro caminho livre em `pasta` para `nome` ("a.zip", "a (1).zip", …).
pub fn caminho_livre(pasta: &std::path::Path, nome: &str) -> std::path::PathBuf {
    let base: String = nome
        .chars()
        .map(|c| if matches!(c, '/' | '\\') { '_' } else { c })
        .collect();
    let p = pasta.join(&base);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match base.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (base.clone(), String::new()),
    };
    (1..1000)
        .map(|i| pasta.join(format!("{stem} ({i}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| pasta.join(format!("{stem}-{}{ext}", std::process::id())))
}

/// Tamanho legível: "812 KB", "6,3 MB".
pub fn tamanho_legivel(b: u64) -> String {
    const KB: f64 = 1024.0;
    let x = b as f64;
    if x < KB {
        format!("{b} B")
    } else if x < KB * KB {
        format!("{:.0} KB", x / KB)
    } else if x < KB * KB * KB {
        format!("{:.1} MB", x / (KB * KB)).replace('.', ",")
    } else {
        format!("{:.2} GB", x / (KB * KB * KB)).replace('.', ",")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MensagemEmEdicao {
    pub id: String,
    pub texto_original: String,
}

/// Identifica se a mensagem pertence ao usuário local (por uid ou nome).
pub fn eh_minha_mensagem(m: &crate::sala::Mensagem, meu_nome: &str, meu_uid: Option<&str>) -> bool {
    if let (Some(u), Some(meu_u)) = (m.uid.as_deref(), meu_uid) {
        u == meu_u
    } else {
        m.autor == meu_nome
    }
}

/// Barra visual de indicação de edição ativa sobre o campo de envio.
pub fn barra_edicao<'a>() -> Element<'a, Msg> {
    let aviso = row![
        svg(icones::editar()).width(14).height(14),
        text("Editando mensagem — Esc cancela")
            .size(12)
            .style(fraco),
        space().width(Length::Fill),
        button(svg(icones::fechar()).width(14).height(14))
            .padding([2, 6])
            .style(tema::botao_secundario)
            .on_press(Msg::CancelaEdicaoChat),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(aviso)
        .padding([4, 12])
        .width(Length::Fill)
        .style(tema::painel_lateral)
        .into()
}

/// Trunca texto longo para cabeçalhos e citações curtas, sem as marcas de
/// formatação e com os spoilers cobertos.
pub fn trunca_trecho(texto: &str, max_chars: usize) -> String {
    let limpo = crate::ui::marcacao::limpa(texto).replace('\n', " ");
    let limpo = limpo.trim().to_string();
    if limpo.chars().count() > max_chars {
        let mut s: String = limpo.chars().take(max_chars).collect();
        s.push_str("...");
        s
    } else {
        limpo
    }
}

/// Barra visual de resposta ativa exibida sobre o campo de envio.
pub fn barra_resposta<'a>(resposta: &'a crate::sala::RespostaA) -> Element<'a, Msg> {
    let trecho = trunca_trecho(&resposta.texto, 60);
    let rotulo = if trecho.is_empty() {
        format!("Respondendo a {}", resposta.autor)
    } else {
        format!("Respondendo a {}: \"{}\"", resposta.autor, trecho)
    };

    let aviso = row![
        svg(icones::responder()).width(14).height(14),
        text(rotulo).size(12).style(fraco),
        space().width(Length::Fill),
        button(svg(icones::fechar()).width(14).height(14))
            .padding([2, 6])
            .style(tema::botao_secundario)
            .on_press(Msg::CancelaRespostaChat),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(aviso)
        .padding([4, 12])
        .width(Length::Fill)
        .style(tema::painel_lateral)
        .into()
}

/// Renderização visual da citação de resposta acima do corpo da mensagem.
pub fn citacao_resposta<'a>(
    resposta: &'a crate::sala::RespostaA,
    de: Option<&'a crate::avisos::Membro>,
) -> Element<'a, Msg> {
    let trecho = trunca_trecho(&resposta.texto, 160);
    let linha = linha_com_gancho(
        &resposta.autor,
        de,
        if trecho.is_empty() {
            "Anexo".to_string()
        } else {
            trecho
        },
        None,
    );
    if resposta.id.is_empty() {
        return linha;
    }
    button(linha)
        .padding(0)
        .style(tema::botao_transparente)
        .on_press(Msg::Historico(super::historico::HistoricoMsg::VaiAte(
            resposta.id.clone(),
        )))
        .into()
}

/// Small line over a message (who it answers, who used the command), tied to
/// the picture below by a hook.
pub fn linha_com_gancho<'a>(
    nome: &'a str,
    de: Option<&'a crate::avisos::Membro>,
    diz: String,
    comando: Option<&'a str>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    // The hook leaves the middle of the picture below and points at the quote.
    row![
        space().width(14),
        container(
            svg(icones::gancho())
                .width(34)
                .height(14)
                .style(tema::icone_cor(c.forte))
        )
        .padding(iced::Padding::ZERO.top(8)),
        super::avatar::avatar_com(
            de.and_then(|m| m.avatar.as_deref()),
            de.map_or(nome, |m| m.uid.as_str()),
            nome,
            16.0,
            None,
            c.fundo,
            None,
            false,
        ),
        text(nome).size(14).font(tema::media()).color(c.texto_medio),
        crate::ui::uma_linha::uma_linha(diz)
            .size(14)
            .color(c.texto_medio),
    ]
    .extend(comando.map(|cmd| {
        container(text(cmd).size(14).color(tema::cor_mencao()))
            .padding([0, 3])
            .style(|_| container::Style {
                background: Some(tema::fundo_mencao(false).into()),
                border: iced::border::rounded(3),
                ..Default::default()
            })
            .into()
    }))
    .height(22)
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

pub const EMOJIS_PERMITIDOS: &[&str] = &[
    "👍", "👎", "😂", "😮", "😢", "🔥", "❤️", "🎉", "👀", "🤔", "💀", "🙏", "✅", "❌", "🚀", "🧠",
];

/// Lista de reações já presentes em uma mensagem.
pub fn barra_reacoes_mensagem<'a>(
    id: &'a str,
    reacoes: &'a std::collections::HashMap<String, Vec<String>>,
    meu_nome: &str,
) -> Option<Element<'a, Msg>> {
    let mut itens: Vec<(&String, &Vec<String>)> =
        reacoes.iter().filter(|(_, q)| !q.is_empty()).collect();
    if itens.is_empty() {
        return None;
    }
    itens.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));

    let mut linha = row![].spacing(4).align_y(Alignment::Center);
    for (emoji, quem) in itens {
        let eh_meu = quem.iter().any(|n| n == meu_nome);
        let mut btn = button(
            row![
                text(emoji.as_str()).size(15).font(tema::FONTE_EMOJI),
                text(quem.len()).size(12),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([2, 6])
        .on_press(Msg::ReagirChat {
            id: id.to_string(),
            emoji: emoji.to_string(),
        });

        if eh_meu {
            btn = btn.style(tema::botao_primario);
        } else {
            btn = btn.style(tema::botao_secundario);
        }
        linha = linha.push(btn);
    }

    linha = linha.push(
        button(
            svg(icones::smile())
                .width(14)
                .height(14)
                .style(tema::icone_cor(tema::cores().texto_medio)),
        )
        .padding([3, 5])
        .style(tema::botao_secundario)
        .on_press(Msg::AlternaSeletorReacao(id.to_string())),
    );

    Some(linha.into())
}

/// Seletor rápido de emojis para reagir a uma mensagem específica.
pub fn seletor_rapido_emoji<'a>(id: &'a str) -> Element<'a, Msg> {
    let mut grade = row![].spacing(3).align_y(Alignment::Center);
    for &emoji in EMOJIS_PERMITIDOS.iter().take(8) {
        grade = grade.push(
            button(text(emoji).size(15).font(crate::tema::FONTE_EMOJI))
                .padding([2, 5])
                .style(tema::botao_secundario)
                .on_press(Msg::ReagirChat {
                    id: id.to_string(),
                    emoji: emoji.to_string(),
                }),
        );
    }

    let caixa = container(grade).padding([4, 6]).style(tema::painel_lateral);

    caixa.into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentoTexto<'a> {
    Texto(&'a str),
    Link(&'a str),
}

/// Identifica URLs (http://, https://, www.) em um texto plano.
pub fn separa_links<'a>(texto: &'a str) -> Vec<SegmentoTexto<'a>> {
    let mut segmentos = Vec::new();
    let mut restante = texto;

    while let Some(idx) = ["http://", "https://", "www."]
        .iter()
        .filter_map(|p| restante.find(p))
        .min()
    {
        if idx > 0 {
            segmentos.push(SegmentoTexto::Texto(&restante[..idx]));
        }
        let depois = &restante[idx..];
        let fim = depois
            .find(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"' || c == '\'')
            .unwrap_or(depois.len());
        let mut url_bruta = &depois[..fim];
        while url_bruta.ends_with('.')
            || url_bruta.ends_with(',')
            || url_bruta.ends_with(';')
            || url_bruta.ends_with(':')
            || url_bruta.ends_with('!')
            || url_bruta.ends_with('?')
            || url_bruta.ends_with(')')
        {
            url_bruta = &url_bruta[..url_bruta.len() - 1];
        }
        if !url_bruta.is_empty() {
            segmentos.push(SegmentoTexto::Link(url_bruta));
            restante = &depois[url_bruta.len()..];
        } else {
            segmentos.push(SegmentoTexto::Texto(&depois[..fim]));
            restante = &depois[fim..];
        }
    }

    if !restante.is_empty() {
        segmentos.push(SegmentoTexto::Texto(restante));
    }

    if segmentos.is_empty() {
        segmentos.push(SegmentoTexto::Texto(""));
    }

    segmentos
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrechoMensagem<'a> {
    Texto(&'a str),
    BlocoCodigo { linguagem: &'a str, codigo: &'a str },
}

/// Separa texto livre e blocos de código delimitados por ``` (cercas).
pub fn separa_blocos_codigo<'a>(texto: &'a str) -> Vec<TrechoMensagem<'a>> {
    let mut trechos = Vec::new();
    let mut restante = texto;

    while let Some(inicio) = restante.find("```") {
        if inicio > 0 {
            trechos.push(TrechoMensagem::Texto(&restante[..inicio]));
        }
        let depois_cerca = &restante[inicio + 3..];
        if let Some(fim) = depois_cerca.find("```") {
            let conteudo_bloco = &depois_cerca[..fim];
            let (linguagem, codigo) = if let Some(quebra) = conteudo_bloco.find('\n') {
                let lang = conteudo_bloco[..quebra].trim();
                let code = conteudo_bloco[quebra + 1..].trim_end_matches('\r');
                (lang, code)
            } else {
                ("", conteudo_bloco)
            };
            trechos.push(TrechoMensagem::BlocoCodigo {
                linguagem: if linguagem.is_empty() {
                    "código"
                } else {
                    linguagem
                },
                codigo: codigo.trim_matches('\n'),
            });
            restante = &depois_cerca[fim + 3..];
        } else {
            trechos.push(TrechoMensagem::Texto(restante));
            restante = "";
            break;
        }
    }

    if !restante.is_empty() {
        trechos.push(TrechoMensagem::Texto(restante));
    }

    if trechos.is_empty() {
        trechos.push(TrechoMensagem::Texto(""));
    }

    trechos
}

/// A block of code: `texto` is what the person reads and selects, `codigo`
/// what the button copies.
pub fn renderiza_bloco_codigo<'a>(
    linguagem: &'a str,
    codigo: &str,
    texto: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let mut linhas = column![].spacing(6);
    if !linguagem.is_empty() {
        linhas = linhas.push(text(linguagem).size(11).style(fraco));
    }
    let copiar = button(crate::ui::efeitos::ico(
        icones::copiar(),
        14.0,
        tema::cores().texto_fraco,
    ))
    .padding(4)
    .style(tema::botao_transparente)
    .on_press(Msg::CopiaTexto(codigo.to_string()));
    container(
        row![
            linhas.push(texto).width(Length::Fill),
            crate::ui::efeitos::com_dica(copiar, "Copiar", iced::widget::tooltip::Position::Top),
        ]
        .spacing(8),
    )
    .padding([8, 10])
    .width(Length::Fill)
    .max_width(720)
    .style(tema::painel_lateral)
    .into()
}

/// Texto da mensagem: links clicáveis no meio do texto (quebrando a linha
/// junto, como no Discord), emoji colorido e o "(editada)" no fim. Mensagem só
/// de emoji (até 27) sai grande.
/// Mensagem só de emoji (até 27): aparece grande, como no Discord.
pub fn so_emoji(texto: &str) -> bool {
    !texto.trim().is_empty()
        && texto
            .chars()
            .all(|ch| ch.is_whitespace() || tema::eh_emoji(ch))
        && texto.chars().filter(|ch| !ch.is_whitespace()).count() <= 27
}

pub fn renderiza_texto_com_links<'a>(texto: &'a str, editada: bool) -> Element<'a, Msg> {
    use iced::widget::span;
    let c = tema::cores();
    let so_emoji = so_emoji(texto);
    let mut spans: Vec<iced::widget::text::Span<'a, String>> = Vec::new();
    for s in separa_links(texto) {
        match s {
            SegmentoTexto::Texto(t) => {
                for (e, pedaco) in tema::trechos_de_emoji(t) {
                    let sp = span(pedaco);
                    spans.push(if e { sp.font(tema::FONTE_EMOJI) } else { sp });
                }
            }
            SegmentoTexto::Link(url) => {
                spans.push(span(url).color(tema::cor_link()).link(url.to_string()));
            }
        }
    }
    if editada {
        spans.push(span(" (editada)").size(11).color(c.texto_medio));
    }
    iced::widget::rich_text(spans)
        .size(if so_emoji { 44.0 } else { tema::TEXTO_CHAT })
        .on_link_click(Msg::AbreLink)
        .into()
}

/// Tag visual `(editada)` exibida ao lado do texto da mensagem.
pub fn tag_editada<'a>() -> Element<'a, Msg> {
    text(" (editada)").size(11).style(fraco).into()
}

/// Formata o texto descritivo de quem está digitando na sala.
pub fn texto_digitando(nomes: &[&str]) -> Option<String> {
    match nomes.len() {
        0 => None,
        1 => Some(format!("{} está digitando...", nomes[0])),
        2 => Some(format!("{} e {} estão digitando...", nomes[0], nomes[1])),
        _ => Some("Várias pessoas estão digitando...".to_string()),
    }
}

/// Barra visual informativa exibida quando alguém está digitando.
pub fn barra_digitando<'a>(texto: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Msg> {
    row![
        super::fluido::pontinhos(6.0, tema::cores().texto_medio),
        text(texto).size(13).style(fraco),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Extrai o prefixo de menção ativa no final do texto do rascunho.
/// Só detecta quando o '@' estiver no início do texto ou precedido de espaço.
pub fn detecta_mencao_rascunho(rascunho: &str) -> Option<&str> {
    let idx = rascunho.rfind('@')?;
    if idx > 0 {
        let antes = rascunho[..idx].chars().last()?;
        if !antes.is_whitespace() {
            return None;
        }
    }
    let trecho = &rascunho[idx + 1..];
    if trecho.contains(|c: char| c.is_whitespace()) {
        return None;
    }
    Some(trecho)
}

/// Filtra e ordena candidatos para autocompletar menção com base no prefixo.
///
/// Os candidatos são os membros da conversa (não só quem está na chamada:
/// dá para citar quem está offline), menos a própria pessoa.
pub fn filtra_candidatos_mencao<'a>(
    prefixo: &str,
    membros: &'a [crate::avisos::Membro],
    meu_usuario: Option<&str>,
) -> Vec<&'a crate::avisos::Membro> {
    let p_lower = prefixo.to_lowercase();
    let mut candidatos: Vec<&crate::avisos::Membro> = membros
        .iter()
        .filter(|m| !m.removida && m.usuario.as_deref() != meu_usuario)
        .filter(|m| {
            m.name.to_lowercase().contains(&p_lower)
                || m.usuario
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&p_lower)
        })
        .collect();

    candidatos.sort_by(|a, b| {
        let a_starts = a.name.to_lowercase().starts_with(&p_lower);
        let b_starts = b.name.to_lowercase().starts_with(&p_lower);
        b_starts.cmp(&a_starts).then_with(|| a.name.cmp(&b.name))
    });

    candidatos.truncate(8);
    candidatos
}

/// Verifica se o usuário local foi mencionado na mensagem.
pub fn citou_voce(
    m: &crate::sala::Mensagem,
    meu_nome: &str,
    meu_usuario: Option<&str>,
    meu_uid: Option<&str>,
) -> bool {
    if eh_minha_mensagem(m, meu_nome, meu_uid) {
        return false;
    }
    if let Some(uid) = meu_uid
        && !m.mencoes_uids.is_empty()
        && m.mencoes_uids.iter().any(|u| u == uid)
    {
        return true;
    }
    if !m.mencoes.is_empty() && m.mencoes.iter().any(|n| n.eq_ignore_ascii_case(meu_nome)) {
        return true;
    }
    texto_menciona(&m.texto, meu_nome) || meu_usuario.is_some_and(|u| texto_menciona(&m.texto, u))
}

/// O texto cita `@alvo` como palavra inteira, sem distinguir maiúsculas?
/// (`@ana` não cita quem se chama `ana47`.)
pub fn texto_menciona(texto: &str, alvo: &str) -> bool {
    if alvo.is_empty() {
        return false;
    }
    let t = texto.to_lowercase();
    let a = format!("@{}", alvo.to_lowercase());
    let fora_da_palavra = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
    t.match_indices(&a).any(|(i, _)| {
        fora_da_palavra(t[..i].chars().next_back())
            && fora_da_palavra(t[i + a.len()..].chars().next())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoNotificacaoChat {
    Mencao,
    Sussurro,
    Mensagem,
}

/// Prepara título e corpo para notificação do sistema com base no tipo de evento e conteúdo.
pub fn prepara_notificacao_chat(
    tipo: TipoNotificacaoChat,
    sala: &str,
    autor: &str,
    texto: &str,
    tem_imagem: bool,
    tem_gif: bool,
    tem_enquete: bool,
) -> (String, String) {
    let titulo = match tipo {
        TipoNotificacaoChat::Mencao => format!("{autor} mencionou você"),
        TipoNotificacaoChat::Sussurro => format!("{autor} sussurrou para você"),
        // A direct conversation comes without a name: the author says it all.
        TipoNotificacaoChat::Mensagem if sala.is_empty() => autor.to_string(),
        TipoNotificacaoChat::Mensagem => format!("{autor} ({sala})"),
    };
    let trecho = trunca_trecho(texto, 100);
    let corpo = if !trecho.is_empty() {
        trecho
    } else if tem_enquete {
        "Enquete".to_string()
    } else if tem_gif {
        "GIF".to_string()
    } else if tem_imagem {
        "Imagem".to_string()
    } else {
        "Nova mensagem".to_string()
    };
    (titulo, corpo)
}

/// Valida se a URL é HTTPS e aponta para o domínio do Giphy (mesma regra do servidor e v1).
pub fn eh_url_de_gif(url: &str) -> bool {
    let limpo = url.trim();
    if limpo.len() > 400 {
        return false;
    }
    let rest = match limpo.strip_prefix("https://") {
        Some(r) => r,
        None => return false,
    };
    let host = match rest.split('/').next() {
        Some(h) => h.split(':').next().unwrap_or("").to_lowercase(),
        None => return false,
    };
    host == "giphy.com" || host.ends_with(".giphy.com")
}

/// Indicador visual enquanto um GIF da mensagem está sendo baixado.
pub fn gif_carregando<'a>(url: &'a str) -> Element<'a, Msg> {
    container(
        row![
            text("Carregando GIF...").size(12).style(fraco),
            space().width(Length::Fixed(8.0)),
            button(text("Abrir").size(11))
                .style(tema::botao_secundario)
                .padding([2, 6])
                .on_press(Msg::AbreLink(url.to_string())),
        ]
        .align_y(Alignment::Center),
    )
    .padding(6)
    .style(tema::painel_lateral)
    .into()
}

/// Painel de busca e seleção de GIFs.
/// Alvo de mensagem privada (sussurro).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlvoSussurro {
    pub uid: Option<String>,
    pub nome: String,
}

impl AlvoSussurro {
    pub fn mesma_pessoa(&self, p: &crate::sala::Pessoa) -> bool {
        if let (Some(u1), Some(u2)) = (&self.uid, &p.uid) {
            return u1 == u2;
        }
        !self.nome.is_empty() && self.nome == p.nome
    }
}

/// Barra visual de sussurro pendente exibida sobre o campo de envio.
pub fn barra_sussurro<'a>(
    alvos: &'a [AlvoSussurro],
    presentes: usize,
    erro: Option<&'a str>,
) -> Element<'a, Msg> {
    let nomes = alvos
        .iter()
        .map(|a| a.nome.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    let texto_aviso = if let Some(e) = erro {
        e.to_string()
    } else if presentes > 0 {
        format!("Sussurrando para {nomes} — só texto, e quem não está aqui agora não recebe.")
    } else {
        format!("{nomes} não está na sala agora — o sussurro só sai quando voltar.")
    };

    let linha = row![
        crate::ui::efeitos::ico(crate::icones::fone(), 14.0, tema::cores().destaque),
        text(texto_aviso).size(12).style(if erro.is_some() {
            texto_perigo
        } else {
            destaque
        }),
        space().width(Length::Fill),
        button(svg(icones::fechar()).width(14).height(14))
            .style(tema::botao_secundario)
            .padding([2, 6])
            .on_press(Msg::LimpaSussurro),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(linha)
        .padding([4, 12])
        .width(Length::Fill)
        .style(tema::painel_lateral)
        .into()
}

/// Menu para marcar participantes da sala como alvos do sussurro.
pub fn menu_sussurro<'a>(
    pessoas: &'a [crate::sala::Pessoa],
    alvos: &'a [AlvoSussurro],
) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut lista = column![
        container(text("Sussurrar para").size(13).font(negrito()).style(fraco)).padding([4, 10])
    ]
    .spacing(2);
    let mut vazio = true;
    for p in pessoas.iter().filter(|p| !p.eu) {
        vazio = false;
        let marcado = alvos.iter().any(|a| a.mesma_pessoa(p));
        let marca: Element<'a, Msg> = if marcado {
            crate::ui::efeitos::ico(crate::icones::check(), 18.0, c.destaque)
        } else {
            space().width(18).into()
        };
        lista = lista.push(
            button(
                row![
                    crate::ui::avatar::avatar(
                        p.avatar.as_deref(),
                        p.uid.as_deref().unwrap_or(&p.nome),
                        &p.nome,
                        28.0,
                        None,
                        c.elevado,
                    ),
                    text(&p.nome).size(14).width(Length::Fill),
                    marca,
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 10])
            .style(tema::item_de_lista)
            .on_press(Msg::AlternaAlvoSussurro {
                uid: p.uid.clone(),
                nome: p.nome.clone(),
            }),
        );
    }
    if vazio {
        lista = lista.push(
            container(
                text("Ninguém mais com a conversa aberta.")
                    .size(13)
                    .style(fraco),
            )
            .padding([6, 10]),
        );
    }
    if !alvos.is_empty() {
        lista = lista.push(
            button(text("Falar com todos").size(14))
                .width(Length::Fill)
                .padding([8, 10])
                .style(tema::item_de_lista)
                .on_press(Msg::LimpaSussurro),
        );
    }
    container(lista)
        .padding(8)
        .width(260)
        .style(tema::flutuante)
        .into()
}

/// Marca visual do sussurro exibida antes do nome na mensagem.
pub fn marca_sussurro<'a>(para: &'a [String], eh_minha: bool) -> Element<'a, Msg> {
    let rotulo = if eh_minha && !para.is_empty() {
        format!("só para {}", para.join(", "))
    } else {
        "sussurro".to_string()
    };
    text(rotulo).size(12).style(destaque).into()
}

/// The server cuts a message after this, counting like JavaScript.
pub const MAX_LETRAS: i32 = 2000;

pub fn letras_que_restam(rascunho: &str) -> i32 {
    MAX_LETRAS - rascunho.trim().encode_utf16().count() as i32
}

/// A message the server has not confirmed yet: gray, where it will be.
pub fn mensagem_enviando(texto: &str) -> Element<'_, Msg> {
    container(text(texto).size(16).style(fraco))
        .padding(iced::Padding::ZERO.left(72).right(16).top(2).bottom(2))
        .into()
}

/// Divisor visual de novas mensagens não lidas inserido entre mensagens (`unread-divider`).
pub fn divisor_nao_lidas<'a>() -> Element<'a, Msg> {
    let linha_esq = container(space().height(1))
        .width(Length::Fill)
        .style(tema::linha_divisor_nao_lidas);
    let linha_dir = container(space().height(1))
        .width(Length::Fill)
        .style(tema::linha_divisor_nao_lidas);
    let etiqueta = text("Novas mensagens")
        .size(10)
        .font(negrito())
        .style(texto_perigo);

    row![linha_esq, etiqueta, linha_dir]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([6, 0])
        .into()
}

/// Pílula de mensagens não lidas exibida acima do envio (`chatUnreadPill`).
pub fn pilula_nao_lidas<'a>(quantidade: usize) -> Element<'a, Msg> {
    let rotulo = if quantidade == 1 {
        "1 mensagem nova ↓".to_string()
    } else {
        format!("{quantidade} mensagens novas ↓")
    };

    let btn = button(text(rotulo).size(12).font(negrito()))
        .style(tema::botao_nao_lidas)
        .padding([4, 12])
        .on_press(Msg::LimpaNaoLidas);

    container(btn)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .padding([2, 0])
        .into()
}

/// Chave de identidade usada para registro de voto em enquete (UID se existir, nome caso contrário).
pub fn minha_chave_voto(meu_nome: &str, meu_uid: Option<&str>) -> String {
    meu_uid
        .map(String::from)
        .unwrap_or_else(|| format!("nome:{meu_nome}"))
}

/// Resultado da interpretação de comandos do chat (/rolar, /sortear, /enquete, /wordle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComandoChatResultado {
    MensagemTexto(String),
    CriarEnquete(crate::sala::Enquete),
    /// `/wordle`: abre o jogo do dia (e garante a mensagem na conversa).
    AbreWordle,
    /// `/xadrez`: the window that starts a game of chess.
    AbreXadrez,
    /// [DEV] Sorteia uma nova palavra para o Wordle de hoje para todos os jogadores.
    WordleTrocaPalavra,
    Erro(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SugestaoComando {
    pub nome: &'static str,
    pub sintaxe: &'static str,
    pub descricao: &'static str,
    pub preenche: &'static str,
}

/// Detecta se o rascunho atual começou com `/` para autocompletar comando.
pub fn detecta_comando_rascunho(rascunho: &str) -> Option<&str> {
    let limpo = rascunho.trim_start();
    if limpo.starts_with('/') && !limpo.contains(' ') {
        Some(&limpo[1..])
    } else {
        None
    }
}

/// Filtra os comandos disponíveis para sugestão no chat.
pub fn filtra_comandos_chat(filtro: &str, eh_dev: bool, eh_grupo: bool) -> Vec<SugestaoComando> {
    let f = filtro.to_lowercase();
    let mut todos = Vec::new();

    if eh_grupo {
        todos.push(SugestaoComando {
            nome: "/wordle",
            sintaxe: "/wordle",
            descricao: "Abre o jogo Wordle do dia",
            preenche: "/wordle",
        });
    }

    todos.extend([
        SugestaoComando {
            nome: "/xadrez",
            sintaxe: "/xadrez",
            descricao: "Joga xadrez com alguém ou contra o computador",
            preenche: "/xadrez",
        },
        SugestaoComando {
            nome: "/rolar",
            sintaxe: "/rolar 2d20",
            descricao: "Rola dados de RPG (ex: 2d6, 1d20)",
            preenche: "/rolar ",
        },
        SugestaoComando {
            nome: "/sortear",
            sintaxe: "/sortear pizza | sushi",
            descricao: "Sorteia entre opções separadas por |",
            preenche: "/sortear ",
        },
        SugestaoComando {
            nome: "/enquete",
            sintaxe: "/enquete Pergunta? | Opção 1 | Opção 2",
            descricao: "Cria uma enquete de votação interativa",
            preenche: "/enquete ",
        },
    ]);

    if eh_dev && eh_grupo {
        todos.push(SugestaoComando {
            nome: "/wordle-trocar",
            sintaxe: "/wordle-trocar",
            descricao: "[DEV] Sorteia uma nova palavra do Wordle hoje para todos",
            preenche: "/wordle-trocar",
        });
    }

    todos
        .into_iter()
        .filter(|c| c.nome[1..].starts_with(&f))
        .collect()
}

/// Analisa e processa comandos com prefixo `/` digitados no chat.
pub fn processa_comando_chat(entrada: &str) -> Option<ComandoChatResultado> {
    let limpo = entrada.trim();
    if !limpo.starts_with('/') {
        return None;
    }
    let (cmd, resto) = match limpo.split_once(char::is_whitespace) {
        Some((c, r)) => (c.to_lowercase(), r.trim()),
        None => (limpo.to_lowercase(), ""),
    };
    match cmd.as_str() {
        "/wordle" => Some(ComandoChatResultado::AbreWordle),
        "/xadrez" => Some(ComandoChatResultado::AbreXadrez),
        "/wordle-trocar" | "/wordle-novo" | "/wordle-reset" => {
            Some(ComandoChatResultado::WordleTrocaPalavra)
        }
        "/rolar" | "/dados" => {
            if resto.is_empty() {
                return Some(ComandoChatResultado::Erro("Uso: /rolar 2d6".into()));
            }
            Some(executa_comando_rolar(resto))
        }
        "/sortear" | "/escolher" => {
            if resto.is_empty() {
                return Some(ComandoChatResultado::Erro(
                    "Uso: /sortear pizza | hambúrguer | japonês".into(),
                ));
            }
            Some(executa_comando_sortear(resto))
        }
        "/enquete" => {
            if resto.is_empty() {
                return Some(ComandoChatResultado::Erro(
                    "Uso: /enquete Pergunta? | Opção 1 | Opção 2".into(),
                ));
            }
            Some(executa_comando_enquete(resto))
        }
        _ => None,
    }
}

pub fn executa_comando_rolar(resto: &str) -> ComandoChatResultado {
    let lower = resto.to_lowercase();
    let Some((quantos_str, lados_str)) = lower.split_once('d') else {
        return ComandoChatResultado::Erro("Uso: /rolar 2d6".into());
    };
    let quantos: u32 = if quantos_str.trim().is_empty() {
        1
    } else {
        match quantos_str.trim().parse() {
            Ok(n) => n,
            Err(_) => return ComandoChatResultado::Erro("Uso: /rolar 2d6".into()),
        }
    };
    let lados: u32 = match lados_str.trim().parse() {
        Ok(n) => n,
        Err(_) => return ComandoChatResultado::Erro("Uso: /rolar 2d6".into()),
    };
    let quantos = quantos.clamp(1, 50);
    let lados = lados.clamp(2, 1000);

    let mut valores = Vec::with_capacity(quantos as usize);
    let mut soma: u32 = 0;
    for _ in 0..quantos {
        let v = fastrand::u32(1..=lados);
        soma += v;
        valores.push(v);
    }
    let resultado = if quantos > 1 {
        let lista = valores
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        format!("🎲 {quantos}d{lados} = {soma} [{lista}]")
    } else {
        format!("🎲 {quantos}d{lados} = {soma}")
    };
    ComandoChatResultado::MensagemTexto(resultado)
}

pub fn executa_comando_sortear(resto: &str) -> ComandoChatResultado {
    let opcoes: Vec<&str> = resto
        .split('|')
        .map(|o| o.trim())
        .filter(|o| !o.is_empty())
        .collect();
    if opcoes.len() < 2 {
        return ComandoChatResultado::Erro("Uso: /sortear pizza | hambúrguer | japonês".into());
    }
    let idx = fastrand::usize(0..opcoes.len());
    let escolhida = opcoes[idx];
    ComandoChatResultado::MensagemTexto(format!("🎯 Sorteei entre {}: {escolhida}", opcoes.len()))
}

pub fn executa_comando_enquete(resto: &str) -> ComandoChatResultado {
    let partes: Vec<&str> = resto
        .split('|')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if partes.len() < 3 {
        return ComandoChatResultado::Erro("Uso: /enquete Pergunta? | Opção 1 | Opção 2".into());
    }
    let mut pergunta: String = partes[0].chars().take(140).collect();
    pergunta = pergunta.replace(['\r', '\n', '\t'], " ").trim().to_string();
    let opcoes: Vec<String> = partes[1..]
        .iter()
        .take(6)
        .map(|o| {
            let s: String = o.chars().take(60).collect();
            s.replace(['\r', '\n', '\t'], " ").trim().to_string()
        })
        .filter(|o| !o.is_empty())
        .collect();
    if pergunta.is_empty() || opcoes.len() < 2 {
        return ComandoChatResultado::Erro(
            "Precisa de uma pergunta e pelo menos duas opções.".into(),
        );
    }
    ComandoChatResultado::CriarEnquete(crate::sala::Enquete::nova(
        pergunta,
        opcoes,
        crate::ui::enquete::HORAS_PADRAO,
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn tamanho_legivel_usa_a_unidade_certa() {
        assert_eq!(tamanho_legivel(512), "512 B");
        assert_eq!(tamanho_legivel(2048), "2 KB");
        assert_eq!(tamanho_legivel(6 * 1024 * 1024 + 300 * 1024), "6,3 MB");
        assert_eq!(tamanho_legivel(3 * 1024 * 1024 * 1024), "3,00 GB");
    }

    #[test]
    fn caminho_livre_nao_sobrescreve() {
        let dir = std::env::temp_dir().join(format!("linchat-teste-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p1 = caminho_livre(&dir, "relatorio.zip");
        assert_eq!(p1, dir.join("relatorio.zip"));
        std::fs::write(&p1, b"x").unwrap();
        let p2 = caminho_livre(&dir, "relatorio.zip");
        assert_eq!(p2, dir.join("relatorio (1).zip"));
        // Barras no nome não saem da pasta.
        assert_eq!(caminho_livre(&dir, "../fuga"), dir.join(".._fuga"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    use super::*;

    #[test]
    fn autoria_de_mensagem() {
        let m = crate::sala::Mensagem {
            id: "1".into(),
            autor: "Val".into(),
            uid: Some("u123".into()),
            texto: "teste".into(),
            ts: 1000,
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
            sistema: None,
            extra: Default::default(),
        };
        assert!(eh_minha_mensagem(&m, "Val", Some("u123")));
        assert!(!eh_minha_mensagem(&m, "Val", Some("u999")));
        assert!(eh_minha_mensagem(&m, "Val", None));
        assert!(!eh_minha_mensagem(&m, "Outro", None));
    }

    #[test]
    fn truncamento_de_trecho() {
        let curto = "olá mundo";
        assert_eq!(trunca_trecho(curto, 10), "olá mundo");

        let longo = "este é um texto razoavelmente longo para teste de truncamento de mensagem";
        let truncado = trunca_trecho(longo, 10);
        assert_eq!(truncado, "este é um ...");

        let multilinha = "linha 1\nlinha 2\nlinha 3";
        assert_eq!(trunca_trecho(multilinha, 30), "linha 1 linha 2 linha 3");
    }

    #[test]
    fn reacoes_permitidas() {
        assert!(EMOJIS_PERMITIDOS.contains(&"👍"));
        assert!(EMOJIS_PERMITIDOS.contains(&"❤️"));
        assert!(EMOJIS_PERMITIDOS.contains(&"🔥"));
        assert!(!EMOJIS_PERMITIDOS.contains(&"xyz"));
    }

    #[test]
    fn formatacao_texto_digitando() {
        assert_eq!(texto_digitando(&[]), None);
        assert_eq!(
            texto_digitando(&["Alice"]),
            Some("Alice está digitando...".to_string())
        );
        assert_eq!(
            texto_digitando(&["Alice", "Bob"]),
            Some("Alice e Bob estão digitando...".to_string())
        );
        assert_eq!(
            texto_digitando(&["Alice", "Bob", "Carlos"]),
            Some("Várias pessoas estão digitando...".to_string())
        );
    }

    #[test]
    fn deteccao_de_mencao_no_rascunho() {
        assert_eq!(detecta_mencao_rascunho("olá @"), Some(""));
        assert_eq!(detecta_mencao_rascunho("@"), Some(""));
        assert_eq!(detecta_mencao_rascunho("@val"), Some("val"));
        assert_eq!(detecta_mencao_rascunho("olá @val"), Some("val"));
        assert_eq!(detecta_mencao_rascunho("email@dominio.com"), None);
        assert_eq!(detecta_mencao_rascunho("olá @val tudo bem"), None);
    }

    #[test]
    fn verificacao_citou_voce() {
        let m = crate::sala::Mensagem {
            id: "1".into(),
            autor: "Outro".into(),
            uid: Some("u2".into()),
            texto: "olá @Val tudo bem?".into(),
            ts: 1000,
            editada_em: None,
            imagem: None,
            gif: None,
            resposta_a: None,
            reacoes: std::collections::HashMap::new(),
            mencoes: vec!["Val".into()],
            mencoes_uids: vec!["u1".into()],
            sussurro: false,
            sussurro_para: Vec::new(),
            enquete: None,
            votos: std::collections::HashMap::new(),
            sistema: None,
            extra: Default::default(),
        };

        // Outro mencionou Val
        assert!(citou_voce(&m, "Val", None, Some("u1")));
        // Não mencionou Bob
        assert!(!citou_voce(&m, "Bob", None, Some("u99")));

        // Própria mensagem não cita a si mesmo para alerta
        let m_propria = crate::sala::Mensagem {
            id: "2".into(),
            autor: "Val".into(),
            uid: Some("u1".into()),
            texto: "@Val teste".into(),
            ts: 1000,
            editada_em: None,
            imagem: None,
            gif: None,
            resposta_a: None,
            reacoes: std::collections::HashMap::new(),
            mencoes: vec!["Val".into()],
            mencoes_uids: vec!["u1".into()],
            sussurro: false,
            sussurro_para: Vec::new(),
            enquete: None,
            votos: std::collections::HashMap::new(),
            sistema: None,
            extra: Default::default(),
        };
        assert!(!citou_voce(&m_propria, "Val", None, Some("u1")));
    }

    #[test]
    fn mencao_por_nome_ou_usuario_com_palavra_inteira() {
        assert!(texto_menciona("oi @Ttiag, tudo?", "ttiag"));
        assert!(texto_menciona("@ttiag", "Ttiag"));
        assert!(texto_menciona("valeu @Ana Clara!", "Ana Clara"));
        assert!(!texto_menciona("oi @ana47", "ana"));
        assert!(!texto_menciona("email a@ttiag.com", "ttiag"));
        assert!(!texto_menciona("sem arroba ttiag", "ttiag"));
        assert!(!texto_menciona("@", ""));
    }

    #[test]
    fn alvo_sussurro_comparacao() {
        let alvo = AlvoSussurro {
            uid: Some("u10".into()),
            nome: "Alice".into(),
        };
        let make_pessoa = |id: &str, nome: &str, uid: Option<&str>| crate::sala::Pessoa {
            id: id.into(),
            nome: nome.into(),
            uid: uid.map(String::from),
            eu: false,
            no_wordle: false,
            no_xadrez: false,
            espectador: false,
            mudo: false,
            surdo: false,
            apresentando: false,
            com_camera: false,
            conexao: None,
            volume: 1.0,
            volume_tela: 1.0,
            volume_anterior: None,
            volume_tela_anterior: None,
            falando: false,
            mudo_forcado: false,
            dono: false,
            qualidade: None,
            avatar: None,
            cor: None,
            cor_nome: None,
            efeito_nome: None,
            bio: None,
            status: None,
            arroba: None,
            atividade: None,
        };
        let p_igual_uid = make_pessoa("conn-1", "Alice Mudou Nome", Some("u10"));
        assert!(alvo.mesma_pessoa(&p_igual_uid));

        let p_sem_uid_mesmo_nome = make_pessoa("conn-2", "Alice", None);
        assert!(alvo.mesma_pessoa(&p_sem_uid_mesmo_nome));

        let p_diferente = make_pessoa("conn-3", "Bob", Some("u20"));
        assert!(!alvo.mesma_pessoa(&p_diferente));
    }

    #[test]
    fn separacao_de_links() {
        let texto = "acesse https://github.com/LinCastr ou www.google.com para ver.";
        let segmentos = separa_links(texto);
        assert_eq!(
            segmentos,
            vec![
                SegmentoTexto::Texto("acesse "),
                SegmentoTexto::Link("https://github.com/LinCastr"),
                SegmentoTexto::Texto(" ou "),
                SegmentoTexto::Link("www.google.com"),
                SegmentoTexto::Texto(" para ver."),
            ]
        );
    }

    #[test]
    fn separacao_de_blocos_de_codigo() {
        let texto =
            "olha esse código:\n```rust\nfn main() {\n    println!(\"oi\");\n}\n```\nlegal né?";
        let trechos = separa_blocos_codigo(texto);
        assert_eq!(trechos.len(), 3);
        assert_eq!(trechos[0], TrechoMensagem::Texto("olha esse código:\n"));
        assert_eq!(
            trechos[1],
            TrechoMensagem::BlocoCodigo {
                linguagem: "rust",
                codigo: "fn main() {\n    println!(\"oi\");\n}",
            }
        );
        assert_eq!(trechos[2], TrechoMensagem::Texto("\nlegal né?"));
    }

    #[test]
    fn validacao_url_de_gif() {
        assert!(eh_url_de_gif(
            "https://media.giphy.com/media/test/giphy.gif"
        ));
        assert!(eh_url_de_gif("https://giphy.com/gifs/funny-cat"));
        assert!(eh_url_de_gif("https://i.giphy.com/test.gif"));
        assert!(!eh_url_de_gif(
            "http://media.giphy.com/media/test/giphy.gif"
        ));
        assert!(!eh_url_de_gif("https://malicious.com/giphy.com"));
        assert!(!eh_url_de_gif("https://notgiphy.com"));
        assert!(!eh_url_de_gif("ftp://giphy.com/test.gif"));
        assert!(!eh_url_de_gif(""));
    }

    #[test]
    fn comandos_rolar_e_sortear_e_enquete() {
        // /rolar
        let r1 = processa_comando_chat("/rolar 2d6");
        assert!(
            matches!(r1, Some(ComandoChatResultado::MensagemTexto(txt)) if txt.starts_with("🎲 2d6 = "))
        );
        let r_invalido = processa_comando_chat("/rolar abc");
        assert!(matches!(r_invalido, Some(ComandoChatResultado::Erro(_))));

        // /sortear
        let s1 = processa_comando_chat("/sortear pizza | sushi | burger");
        assert!(
            matches!(s1, Some(ComandoChatResultado::MensagemTexto(txt)) if txt.starts_with("🎯 Sorteei entre 3: "))
        );
        let s_pouco = processa_comando_chat("/sortear apenas_um");
        assert!(matches!(s_pouco, Some(ComandoChatResultado::Erro(_))));

        // /enquete
        let e1 =
            processa_comando_chat("/enquete Qual o jogo hoje? | Valheim | Minecraft | Terraria");
        assert!(
            matches!(e1, Some(ComandoChatResultado::CriarEnquete(enq)) if enq.pergunta == "Qual o jogo hoje?" && enq.opcoes.len() == 3)
        );
        let e_invalida = processa_comando_chat("/enquete So a pergunta sem opcoes");
        assert!(matches!(e_invalida, Some(ComandoChatResultado::Erro(_))));

        // Não é comando
        assert_eq!(processa_comando_chat("olá mundo"), None);
    }

    #[test]
    fn notificacoes_chat_formatacao() {
        // Menção com texto longo
        let (t1, c1) = prepara_notificacao_chat(
            TipoNotificacaoChat::Mencao,
            "geral",
            "Alice",
            "Olá @Bob, dá uma olhada nisto aqui por favor!",
            false,
            false,
            false,
        );
        assert_eq!(t1, "Alice mencionou você");
        assert_eq!(c1, "Olá @Bob, dá uma olhada nisto aqui por favor!");

        // Sussurro com anexo de imagem
        let (t2, c2) = prepara_notificacao_chat(
            TipoNotificacaoChat::Sussurro,
            "geral",
            "Charlie",
            "",
            true,
            false,
            false,
        );
        assert_eq!(t2, "Charlie sussurrou para você");
        assert_eq!(c2, "Imagem");

        // Mensagem de sala com GIF
        let (t3, c3) = prepara_notificacao_chat(
            TipoNotificacaoChat::Mensagem,
            "devs",
            "Dave",
            "",
            false,
            true,
            false,
        );
        assert_eq!(t3, "Dave (devs)");
        assert_eq!(c3, "GIF");

        // Mensagem de sala com Enquete
        let (t4, c4) = prepara_notificacao_chat(
            TipoNotificacaoChat::Mensagem,
            "jogos",
            "Eve",
            "",
            false,
            false,
            true,
        );
        assert_eq!(t4, "Eve (jogos)");
        assert_eq!(c4, "Enquete");
    }
}
