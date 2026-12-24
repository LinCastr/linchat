//! Telas de fora da sala (login, salas) e pequenos widgets compartilhados.

use super::*;
use iced::widget::column;

/// `Err` com o motivo quando não deu pra perguntar ao PipeWire — que é
/// diferente de "ninguém tocando", e dizer a segunda coisa no lugar da
/// primeira esconde o defeito (aconteceu com um linchat-audio desatualizado).
pub(crate) fn lista_apps_tocando() -> Result<Vec<AppTocando>, String> {
    let bin = crate::portal_tela::acha_linchat_audio()
        .ok_or("o linchat-audio não foi achado: reinstale o app")?;
    let saida = std::process::Command::new(&bin)
        .args(["listar", "--json"])
        .output()
        .map_err(|e| format!("não consegui rodar {}: {e}", bin.display()))?;
    if !saida.status.success() {
        let erro = String::from_utf8_lossy(&saida.stderr);
        return Err(format!(
            "o linchat-audio falhou: {}",
            erro.lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("sem detalhe")
        ));
    }
    let instalados = crate::apps_instalados::Instalados::carrega();
    Ok(String::from_utf8_lossy(&saida.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .map(|v| {
            let (nome, binario) = (&v["nome"], &v["binario"]);
            let (nome, binario) = (nome.as_str().unwrap_or(""), binario.as_str().unwrap_or(""));
            let pid = v["pid"].as_u64().unwrap_or(0) as u32;
            let programa = instalados.identifica(nome, binario, pid);
            AppTocando {
                nome: nome.into(),
                binario: binario.into(),
                titulo: programa.nome,
                icone: programa.icone,
                midia: v["midia"].as_str().unwrap_or("").into(),
                discord: v["discord"].as_bool().unwrap_or(false),
            }
        })
        // O próprio app nunca aparece: escolher ele é justamente o erro
        // que faz a voz da sala voltar na transmissão.
        .filter(|a| {
            !["linchat", "lincast", "concord"]
                .iter()
                .any(|n| a.binario.starts_with(n) || a.nome == "linchat-som")
        })
        // Um app com dois fluxos de som (abas do navegador, por exemplo)
        // aparece uma vez só: a captura é por nome e pega todos eles.
        .fold(Vec::<AppTocando>::new(), |mut lista, a| {
            if !lista
                .iter()
                .any(|x| x.nome == a.nome && x.binario == a.binario && x.discord == a.discord)
            {
                lista.push(a);
            }
            lista
        }))
}

// --- telas de fora da sala --------------------------------------------------

fn logo<'a>(lado: f32) -> Element<'a, Msg> {
    image(image::Handle::from_bytes(
        include_bytes!("../assets/icone-256.png").as_slice(),
    ))
    .width(lado)
    .height(lado)
    .into()
}

/// While the session is checked, before the first screen.
pub(crate) const CAMPO_USUARIO: &str = "login-usuario";

pub(crate) fn tela_abrindo<'a>(sem_conexao: bool) -> Element<'a, Msg> {
    let aviso = if sem_conexao {
        "Sem conexão com o servidor. Tentando de novo…"
    } else {
        "Abrindo…"
    };
    ui::aurora::sobre(
        column![logo(72.0), text(aviso).size(14).style(fraco)]
            .spacing(16)
            .align_x(Alignment::Center),
    )
}

pub(crate) fn tela_login<'a>(l: &'a Login, srv: &'a Servidor) -> Element<'a, Msg> {
    let c = tema::cores();
    let (titulo, sub, acao) = if l.criando {
        ("Criar uma conta", "Leva menos de um minuto.", "Continuar")
    } else {
        (
            "Boas-vindas de volta!",
            "Que bom ver você de novo.",
            "Entrar",
        )
    };
    let pode = !l.enviando
        && !l.usuario.trim().is_empty()
        && l.senha.len() >= if l.criando { 8 } else { 1 };
    let campo = |rotulo: &'static str, dica: &'static str, valor: &'a str, secreto: bool| {
        column![
            text(rotulo).size(14).font(negrito()),
            text_input(dica, valor)
                .id(if secreto {
                    "login-senha"
                } else {
                    CAMPO_USUARIO
                })
                .secure(secreto)
                .on_input(if secreto { Msg::Senha } else { Msg::Usuario })
                .on_submit(Msg::Entrar)
                .padding([11, 12])
                .size(15)
                .style(tema::campo),
        ]
        .spacing(8)
    };

    let mut col = column![
        column![
            logo(64.0),
            space().height(6),
            text(titulo).size(24).font(negrito()),
            text(sub).size(15).style(fraco),
        ]
        .spacing(4)
        .width(Length::Fill)
        .align_x(Alignment::Center),
        campo("Nome de usuário", "", &l.usuario, false),
        campo(
            "Senha",
            if l.criando {
                "8 caracteres ou mais"
            } else {
                ""
            },
            &l.senha,
            true
        ),
    ]
    .spacing(20);
    if let Some(e) = &l.erro {
        col = col.push(text(e.as_str()).size(14).style(crate::texto_perigo));
    }
    let entrar = button(
        container(
            text(if l.enviando { "Aguarde…" } else { acao })
                .size(15)
                .font(negrito()),
        )
        .center_x(Length::Fill),
    )
    .width(Length::Fill)
    .padding([11, 12])
    .style(tema::botao_primario)
    .on_press_maybe(pode.then_some(Msg::Entrar));
    let trocar = row![
        text(if l.criando {
            "Já tem uma conta?"
        } else {
            "Ainda não tem conta?"
        })
        .size(14)
        .style(fraco),
        button(
            text(if l.criando { "Entrar" } else { "Criar uma" })
                .size(14)
                .color(tema::cor_link())
        )
        .padding(0)
        .style(tema::botao_link)
        .on_press(Msg::AlternaCriar),
    ]
    .spacing(6);
    col = col.push(column![entrar, trocar].spacing(12));

    let cartao = container(col)
        .width(420)
        .padding(32)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(c.elevado)),
            text_color: Some(c.texto),
            border: iced::border::rounded(16),
            shadow: tema::sombra(),
            ..Default::default()
        });
    let host = srv.base.split("://").nth(1).unwrap_or(&srv.base);
    iced::widget::stack![
        ui::aurora::sobre(cartao),
        container(text(host).size(12).style(fraco))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .padding(16),
    ]
    .into()
}

/// Nome que a conversa mostra: o do grupo, ou o da outra pessoa na direta.
pub(crate) fn nome_da_conversa(c: &avisos::Conversa, meu_usuario: Option<&str>) -> String {
    if c.tipo == "grupo" {
        return if c.nome.is_empty() {
            "Grupo".into()
        } else {
            c.nome.clone()
        };
    }
    c.membros
        .iter()
        .find(|m| m.usuario.as_deref() != meu_usuario)
        .map(|m| m.name.clone())
        .unwrap_or_else(|| "Conversa".into())
}

/// Tela de fora de qualquer conversa: a coluna da esquerda e os amigos.
pub(crate) fn tela_salas<'a>(
    s: &'a Salas,
    coluna: Element<'a, Msg>,
    largura_janela: f32,
) -> Element<'a, Msg> {
    let recusa = (s.recusa.as_ref())
        .map(|r| container(aviso(r.clone(), Some(Msg::FechaAviso))).padding([10, 16]));
    let amigos = ui::amigos::painel_amigos(
        s.amigos.as_ref(),
        &s.estado_amigos,
        s.carregando_amigos,
        largura_janela,
    );
    let central = container(Column::new().extend(recusa.map(Into::into)).push(amigos))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(tema::painel_principal);
    row![coluna, linha_vertical(), central].into()
}

// --- peças pequenas ---------------------------------------------------------

pub(crate) fn negrito() -> Font {
    Font {
        weight: font::Weight::Semibold,
        ..crate::tema::FONTE
    }
}

pub(crate) fn fraco(_: &iced::Theme) -> text::Style {
    text::Style {
        color: Some(tema::cores().texto_medio),
    }
}

pub(crate) fn destaque(_: &iced::Theme) -> text::Style {
    text::Style {
        color: Some(tema::cores().destaque),
    }
}

pub(crate) fn texto_perigo(_: &iced::Theme) -> text::Style {
    text::Style {
        color: Some(tema::cores().perigo_texto()),
    }
}

pub(crate) fn rotulo(t: &str) -> Element<'_, Msg> {
    text(t)
        .size(14)
        .font(negrito())
        .color(tema::texto_forte())
        .into()
}

pub(crate) fn linha_horizontal<'a>() -> Element<'a, Msg> {
    container(space())
        .width(Length::Fill)
        .height(1)
        .style(tema::divisoria)
        .into()
}

pub(crate) fn linha_vertical<'a>() -> Element<'a, Msg> {
    container(space())
        .width(1)
        .height(Length::Fill)
        .style(tema::divisoria)
        .into()
}

pub(crate) fn botao_icone<'a>(
    icone: svg::Handle,
    ligado: bool,
    perigoso: bool,
    msg: Option<Msg>,
) -> Element<'a, Msg> {
    let c = tema::cores();
    let cor = if perigoso {
        c.perigo
    } else if ligado {
        tema::texto_forte()
    } else {
        c.texto_medio
    };
    button(svg(icone).width(20).height(20).style(tema::icone_cor(cor)))
        .padding(6)
        .style(tema::botao_icone(ligado, perigoso))
        .on_press_maybe(msg)
        .into()
}

pub(crate) fn aviso<'a>(t: String, fechar: Option<Msg>) -> Element<'a, Msg> {
    let c = tema::cores();
    let mut r = row![
        svg(icones::alerta())
            .width(16)
            .height(16)
            .style(tema::icone_cor(c.perigo)),
        text(t).size(13),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(m) = fechar {
        r = r.push(crate::ui::efeitos::com_dica(
            botao_icone(icones::fechar(), false, false, Some(m)),
            "Fechar",
            iced::widget::tooltip::Position::Top,
        ));
    }
    container(r)
        .padding(iced::Padding::from([6, 8]).left(14))
        .style(tema::flutuante)
        .into()
}
