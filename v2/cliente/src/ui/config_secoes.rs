//! Sections of a settings tab: the sidebar lists them under the open tab,
//! scrolls smoothly to the one clicked and follows the scrolling.

use std::time::{Duration, Instant};

use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::advanced::widget::{Id, operate};
use iced::widget::{container, text};
use iced::{Element, Rectangle, Task, Vector};

use super::configuracoes::{AbaConfig, ID_ROLAGEM};
use crate::{Msg, negrito};

const DURACAO: Duration = Duration::from_millis(260);

/// Where the sections are and how far the tab is scrolled.
#[derive(Debug, Clone, Default)]
pub struct Medida {
    pub rolado: f32,
    maximo: f32,
    topos: Vec<f32>,
}

impl Medida {
    /// The section being read: the last one whose title already went up.
    pub fn atual(&self) -> usize {
        if self.maximo > 1.0 && self.rolado >= self.maximo - 1.0 {
            return self.topos.len().saturating_sub(1);
        }
        self.topos
            .iter()
            .rposition(|y| *y <= self.rolado + 40.0)
            .unwrap_or(0)
    }

    fn alvo(&self, i: usize) -> f32 {
        self.topos
            .get(i)
            .map_or(0.0, |y| (y - 4.0).clamp(0.0, self.maximo))
    }
}

/// Section title: findable by the sidebar.
pub fn titulo<'a>(t: &'static str) -> Element<'a, Msg> {
    container(text(t).size(20).font(negrito())).id(t).into()
}

struct Mede {
    titulos: &'static [&'static str],
    origem: f32,
    medida: Medida,
}

impl Operation<Medida> for Mede {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Medida>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        let achou = self
            .titulos
            .iter()
            .position(|t| id == Some(&Id::new(t)))
            .filter(|i| *i < self.medida.topos.len());
        if let Some(i) = achou {
            self.medida.topos[i] = bounds.y - self.origem;
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        conteudo: Rectangle,
        translacao: Vector,
        _: &mut dyn Scrollable,
    ) {
        if id == Some(&Id::new(ID_ROLAGEM)) {
            self.origem = conteudo.y;
            self.medida.rolado = translacao.y;
            self.medida.maximo = (conteudo.height - bounds.height).max(0.0);
        }
    }

    fn finish(&self) -> Outcome<Medida> {
        Outcome::Some(self.medida.clone())
    }
}

pub fn mede(aba: AbaConfig) -> Task<Medida> {
    let titulos = aba.secoes();
    operate(Mede {
        titulos,
        origem: 0.0,
        medida: Medida {
            topos: vec![0.0; titulos.len()],
            ..Default::default()
        },
    })
}

/// Scrolls to section `i`, easing out.
pub fn rola_ate(aba: AbaConfig, i: usize) -> Task<Msg> {
    mede(aba).then(move |m| {
        let (de, ate) = (m.rolado, m.alvo(i));
        if crate::desempenho::reduz_animacoes() || (ate - de).abs() < 1.0 {
            return vai_para(ate);
        }
        let inicio = Instant::now();
        Task::stream(iced::futures::stream::unfold(
            false,
            move |fim| async move {
                if fim {
                    return None;
                }
                tokio::time::sleep(Duration::from_millis(12)).await;
                let p = (inicio.elapsed().as_secs_f32() / DURACAO.as_secs_f32()).min(1.0);
                Some((de + (ate - de) * (1.0 - (1.0 - p).powi(3)), p >= 1.0))
            },
        ))
        .then(vai_para)
    })
}

fn vai_para(y: f32) -> Task<Msg> {
    iced::widget::operation::scroll_to(
        ID_ROLAGEM,
        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
    )
}

#[cfg(test)]
mod tests {
    use super::Medida;

    #[test]
    fn follows_the_scrolling() {
        let mut m = Medida {
            rolado: 0.0,
            maximo: 500.0,
            topos: vec![0.0, 300.0, 700.0],
        };
        assert_eq!(m.atual(), 0);
        m.rolado = 280.0;
        assert_eq!(m.atual(), 1);
        // The last section never reaches the top: the end of the tab selects it.
        m.rolado = 500.0;
        assert_eq!(m.atual(), 2);
        assert_eq!(m.alvo(2), 500.0);
        assert_eq!(m.alvo(9), 0.0);
    }
}
