//! `@name` inside a text: who can be mentioned and where the mentions are.

use std::ops::Range;
use std::sync::Arc;

use crate::avisos::Conversa;

/// (name or login, uid, shown name) of whoever can be mentioned here.
pub type Nomes = Arc<Vec<(String, String, String)>>;

pub fn nomes_de(conversa: Option<&Conversa>) -> Nomes {
    let mut v = Vec::new();
    for m in conversa.iter().flat_map(|c| &c.membros) {
        v.push((m.name.clone(), m.uid.clone(), m.name.clone()));
        if let Some(u) = m.usuario.as_ref().filter(|u| **u != m.name) {
            v.push((u.clone(), m.uid.clone(), m.name.clone()));
        }
    }
    Arc::new(v)
}

/// Bytes of `texto` taken by `nome` at its start, whatever the case.
fn prefixo(texto: &str, nome: &str) -> Option<usize> {
    let mut letras = texto.char_indices();
    for n in nome.chars() {
        let (_, t) = letras.next()?;
        if !t.to_lowercase().eq(n.to_lowercase()) {
            return None;
        }
    }
    let resto = letras.as_str();
    let acaba = resto
        .chars()
        .next()
        .is_none_or(|c| !c.is_alphanumeric() && c != '_');
    acaba.then_some(texto.len() - resto.len())
}

/// Where each mention is and the index in `nomes`; the longest name wins.
pub fn mencoes(texto: &str, nomes: &Nomes) -> Vec<(Range<usize>, usize)> {
    let palavra = |c: char| c.is_alphanumeric() || c == '_';
    texto
        .match_indices('@')
        .filter(|(i, _)| !texto[..*i].chars().next_back().is_some_and(palavra))
        .filter_map(|(i, _)| {
            nomes
                .iter()
                .enumerate()
                .filter(|(_, n)| !n.0.is_empty())
                .filter_map(|(k, n)| Some((prefixo(&texto[i + 1..], &n.0)?, k)))
                .max_by_key(|(tam, _)| *tam)
                .map(|(tam, k)| (i..i + 1 + tam, k))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_a_pessoa_certa() {
        let nomes: Nomes = Arc::new(
            ["Ana", "Ana Clara", "liz_", "Érica"]
                .iter()
                .map(|n| (n.to_string(), n.to_string(), n.to_string()))
                .collect(),
        );
        let quem = |t: &str| -> Vec<String> {
            mencoes(t, &nomes)
                .into_iter()
                .map(|(r, k)| format!("{}={}", &t[r], nomes[k].0))
                .collect()
        };
        assert_eq!(quem("oi @liz_, tudo?"), ["@liz_=liz_"]);
        assert_eq!(
            quem("@ana clara e @ANA"),
            ["@ana clara=Ana Clara", "@ANA=Ana"]
        );
        assert_eq!(quem("@érica"), ["@érica=Érica"]);
        assert!(quem("a@liz_ @liz_x @ninguem @").is_empty());
    }
}
