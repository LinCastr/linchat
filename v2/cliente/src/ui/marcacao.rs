//! Discord formatting of a message: `**bold**`, `*italic*`, `__underline__`,
//! `~~strike~~`, `` `code` ``, `||spoiler||`, headings, quotes and lists. The
//! markers are taken out here; what is left is plain text plus the ranges each
//! style covers.

use std::ops::Range;

use crate::ui::chat::{TrechoMensagem, separa_blocos_codigo};

/// Styles of a range, added together.
pub type Estilo = u8;
pub const NEGRITO: Estilo = 1;
pub const ITALICO: Estilo = 2;
pub const RISCADO: Estilo = 4;
pub const SUBLINHADO: Estilo = 8;
pub const CODIGO: Estilo = 16;
pub const SPOILER: Estilo = 32;

pub type Marcas = Vec<(Range<usize>, Estilo)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tipo {
    Texto,
    /// `#`, `##`, `###`.
    Titulo(u8),
    /// `-#`: small print.
    Miudo,
    Citacao,
    Codigo {
        linguagem: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bloco {
    pub tipo: Tipo,
    pub texto: String,
    /// In order, without overlaps.
    pub marcas: Marcas,
}

/// The message cut in blocks, each one drawn in its own way.
pub fn blocos(texto: &str) -> Vec<Bloco> {
    let texto = texto.replace('\r', "");
    let mut v = Vec::new();
    for t in separa_blocos_codigo(&texto) {
        match t {
            TrechoMensagem::BlocoCodigo { linguagem, codigo } => {
                if v.last().is_some_and(|b: &Bloco| b.tipo == Tipo::Texto) {
                    tira_quebra_do_fim(&mut v);
                }
                v.push(Bloco {
                    tipo: Tipo::Codigo {
                        linguagem: linguagem.into(),
                    },
                    texto: codigo.into(),
                    marcas: vec![(0..codigo.len(), CODIGO)],
                });
            }
            TrechoMensagem::Texto(t) => {
                // The line break right after a code block is not an empty line.
                let t = if v.is_empty() {
                    t
                } else {
                    t.strip_prefix('\n').unwrap_or(t)
                };
                texto_em_blocos(t, &mut v);
            }
        }
    }
    v
}

fn tira_quebra_do_fim(v: &mut Vec<Bloco>) {
    let Some(b) = v.last_mut() else { return };
    if b.texto.ends_with('\n') {
        b.texto.pop();
    }
    if b.texto.is_empty() {
        v.pop();
    }
}

fn texto_em_blocos(texto: &str, v: &mut Vec<Bloco>) {
    let mut junto: Option<(Tipo, String)> = None;
    let fecha = |junto: &mut Option<(Tipo, String)>, v: &mut Vec<Bloco>| {
        if let Some((tipo, t)) = junto.take()
            && !t.is_empty()
        {
            let estilo = match tipo {
                Tipo::Titulo(_) => NEGRITO,
                _ => 0,
            };
            let (texto, marcas) = em_linha(&t, estilo);
            v.push(Bloco {
                tipo,
                texto,
                marcas,
            });
        }
    };
    let mut resto = texto;
    while !resto.is_empty() {
        if let Some(t) = resto.strip_prefix(">>> ") {
            fecha(&mut junto, v);
            junto = Some((Tipo::Citacao, t.into()));
            break;
        }
        let (linha, depois) = resto.split_once('\n').unwrap_or((resto, ""));
        resto = depois;
        let (tipo, linha) = tipo_da_linha(linha);
        match &mut junto {
            Some((t, s)) if *t == tipo && matches!(tipo, Tipo::Texto | Tipo::Citacao) => {
                s.push('\n');
                s.push_str(&linha);
            }
            _ => {
                fecha(&mut junto, v);
                junto = Some((tipo, linha));
            }
        }
    }
    fecha(&mut junto, v);
}

fn tipo_da_linha(linha: &str) -> (Tipo, String) {
    let com = |marca: &str| {
        linha
            .strip_prefix(marca)
            .map(str::trim)
            .filter(|r| !r.is_empty())
    };
    for (marca, tipo) in [
        ("# ", Tipo::Titulo(1)),
        ("## ", Tipo::Titulo(2)),
        ("### ", Tipo::Titulo(3)),
        ("-# ", Tipo::Miudo),
    ] {
        if let Some(r) = com(marca) {
            return (tipo, r.into());
        }
    }
    let (tipo, linha) = match linha.strip_prefix("> ") {
        Some(r) => (Tipo::Citacao, r),
        None => (Tipo::Texto, linha),
    };
    let sem_recuo = linha.trim_start_matches(' ');
    let item = sem_recuo
        .strip_prefix("- ")
        .or_else(|| sem_recuo.strip_prefix("* "))
        .filter(|r| !r.trim().is_empty());
    let linha = match item {
        Some(r) => {
            let recuo = linha.len() - sem_recuo.len();
            format!("{}  •  {r}", " ".repeat(recuo * 2))
        }
        None => linha.into(),
    };
    (tipo, linha)
}

fn em_linha(texto: &str, estilo: Estilo) -> (String, Marcas) {
    let (mut saida, mut marcas) = (String::with_capacity(texto.len()), Vec::new());
    junta(texto, estilo, &mut saida, &mut marcas);
    (saida, marcas)
}

fn poe(t: &str, estilo: Estilo, saida: &mut String, marcas: &mut Marcas) {
    let ini = saida.len();
    saida.push_str(t);
    if estilo == 0 || t.is_empty() {
        return;
    }
    match marcas.last_mut() {
        Some((r, e)) if r.end == ini && *e == estilo => r.end = saida.len(),
        _ => marcas.push((ini..saida.len(), estilo)),
    }
}

/// Where the text closed by `marca` ends, skipping `\` escapes.
fn fecho(texto: &str, marca: &str, serve: impl Fn(usize) -> bool) -> Option<usize> {
    let mut i = 0;
    while i < texto.len() {
        let resto = &texto[i..];
        if resto.starts_with(marca) && i > 0 && serve(i) {
            return Some(i);
        }
        let mut letras = resto.chars();
        let c = letras.next()?;
        i += c.len_utf8();
        if c == '\\'
            && let Some(p) = letras.next()
        {
            i += p.len_utf8();
        }
    }
    None
}

fn junta(texto: &str, estilo: Estilo, saida: &mut String, marcas: &mut Marcas) {
    let palavra = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut i = 0;
    'fora: while i < texto.len() {
        let resto = &texto[i..];
        let c = resto.chars().next().unwrap();
        // A link goes through as it is: `_` and `*` are common in them.
        if resto.starts_with("http://") || resto.starts_with("https://") {
            let fim = resto
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '|'))
                .unwrap_or(resto.len());
            // `**https://a.com**`: the closing marker is not part of the link.
            let fim = resto[..fim].trim_end_matches(['*', '~']).len();
            poe(&resto[..fim], estilo, saida, marcas);
            i += fim;
            continue;
        }
        if c == '\\'
            && let Some(p) = resto[1..].chars().next().filter(char::is_ascii_punctuation)
        {
            poe(&resto[1..1 + p.len_utf8()], estilo, saida, marcas);
            i += 1 + p.len_utf8();
            continue;
        }
        if c == '`' {
            for marca in ["``", "`"] {
                if let Some(d) = resto.strip_prefix(marca)
                    && let Some(f) = d.find(marca).filter(|f| !d[..*f].trim().is_empty())
                {
                    poe(&d[..f], estilo | CODIGO, saida, marcas);
                    i += f + 2 * marca.len();
                    continue 'fora;
                }
            }
        }
        for (marca, novo) in [
            ("||", SPOILER),
            ("~~", RISCADO),
            ("**", NEGRITO),
            ("__", SUBLINHADO),
            ("*", ITALICO),
            ("_", ITALICO),
        ] {
            let Some(d) = resto.strip_prefix(marca) else {
                continue;
            };
            let achado = match marca {
                "*" => {
                    if d.starts_with(char::is_whitespace) {
                        None
                    } else {
                        fecho(d, marca, |f| {
                            !d[..f].ends_with(char::is_whitespace)
                                && !d[..f].ends_with('*')
                                && !d[f + 1..].starts_with('*')
                        })
                    }
                }
                "_" => {
                    if palavra(texto[..i].chars().next_back()) {
                        None
                    } else {
                        fecho(d, marca, |f| {
                            !d[..f].ends_with('_') && !palavra(d[f + 1..].chars().next())
                        })
                    }
                }
                _ => {
                    let ultimo = marca.chars().next().unwrap();
                    fecho(d, marca, |f| !d[f + 2..].starts_with(ultimo))
                }
            };
            if let Some(f) = achado.filter(|f| !d[..*f].trim().is_empty()) {
                junta(&d[..f], estilo | novo, saida, marcas);
                i += f + 2 * marca.len();
                continue 'fora;
            }
        }
        poe(&resto[..c.len_utf8()], estilo, saida, marcas);
        i += c.len_utf8();
    }
}

/// The text without markers and with the spoilers covered, for the places that
/// show it in one line (notification, reply, search).
pub fn limpa(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for b in blocos(texto) {
        if !s.is_empty() {
            s.push('\n');
        }
        let mut fim = 0;
        for (r, _) in b.marcas.iter().filter(|(_, e)| e & SPOILER != 0) {
            s.push_str(&b.texto[fim..r.start]);
            s.extend(b.texto[r.clone()].chars().map(|_| '█'));
            fim = r.end;
        }
        s.push_str(&b.texto[fim..]);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text with each styled range in brackets.
    fn ve(t: &str) -> String {
        let (s, m) = em_linha(t, 0);
        let mut r = String::new();
        let mut fim = 0;
        for (q, e) in m {
            r += &s[fim..q.start];
            r += &format!("[{e}:{}]", &s[q.clone()]);
            fim = q.end;
        }
        r + &s[fim..]
    }

    #[test]
    fn inline_styles_like_discord() {
        assert_eq!(ve("a **b** c"), "a [1:b] c");
        assert_eq!(
            ve("*b* _c_ __d__ ~~e~~ ||f||"),
            "[2:b] [2:c] [8:d] [4:e] [32:f]"
        );
        assert_eq!(ve("***x***"), "[3:x]");
        assert_eq!(ve("**a *b* c**"), "[1:a ][3:b][1: c]");
        assert_eq!(ve("`**a**` ``b`c``"), "[16:**a**] [16:b`c]");
        assert_eq!(ve("**ação**\n_é_"), "[1:ação]\n[2:é]");
    }

    #[test]
    fn what_is_not_formatting_stays() {
        for t in [
            "snake_case_name",
            "2 * 3 * 4",
            "a ** b",
            "**",
            "****",
            "*",
            "_",
            "||",
            "`",
            "~~",
            "https://a.com/x_y_z*w*",
            "@my_name_ oi",
            "ç*",
        ] {
            assert_eq!(ve(t), t);
        }
        assert_eq!(ve(r"\*a\* \\"), r"*a* \");
        assert_eq!(ve("**https://a.com**"), "[1:https://a.com]");
        assert_eq!(ve("¯\\\\\\_(ツ)\\_/¯"), "¯\\_(ツ)_/¯");
    }

    #[test]
    fn message_in_blocks() {
        let v = blocos("oi\n# Big\n> q1\n> **q2**\n- a\n  - b\n-# tiny\n```rust\nx\n```\nend");
        let t: Vec<_> = v
            .iter()
            .map(|b| (b.tipo.clone(), b.texto.as_str()))
            .collect();
        assert_eq!(
            t,
            [
                (Tipo::Texto, "oi"),
                (Tipo::Titulo(1), "Big"),
                (Tipo::Citacao, "q1\nq2"),
                (Tipo::Texto, "  •  a\n      •  b"),
                (Tipo::Miudo, "tiny"),
                (
                    Tipo::Codigo {
                        linguagem: "rust".into()
                    },
                    "x"
                ),
                (Tipo::Texto, "end"),
            ]
        );
        let v = blocos(">>> a\n# b");
        assert_eq!((v.len(), v[0].texto.as_str()), (1, "a\n# b"));
        assert_eq!(blocos("#tag").len(), 1);
        assert_eq!(blocos("a\n\nb")[0].texto, "a\n\nb");
        assert!(blocos("").is_empty());
    }

    #[test]
    fn plain_text_hides_the_spoiler() {
        assert_eq!(limpa("**a** ||bc|| d"), "a ██ d");
    }
}
