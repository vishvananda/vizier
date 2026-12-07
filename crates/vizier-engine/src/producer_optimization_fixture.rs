use super::*;
use crate::producer_plan::{FreeProductionRules, ProductionRules, SearchRules};
use std::cell::Cell;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Unit {
    pub source: u8,
    pub kind: u8,
}
#[derive(Clone)]
pub(super) struct Producer {
    pub source: u8,
    pub cost: usize,
    pub penalty: u64,
    pub output: Vec<Unit>,
}
pub(super) fn option(source: u8, kind: u8) -> Producer {
    Producer {
        source,
        cost: 0,
        penalty: 0,
        output: vec![Unit { source, kind }],
    }
}
pub(super) struct Rules {
    pub sources: Vec<u8>,
    pub options: Vec<Producer>,
    pub needed: usize,
    pub plans: Vec<Vec<u8>>,
    pub payments: Vec<Vec<Unit>>,
    pub visits: Vec<(usize, bool)>,
    pub paid: Cell<usize>,
    pub finished: Cell<usize>,
}
impl Rules {
    pub fn new(rows: &[Vec<Producer>], needed: usize) -> Self {
        Self {
            sources: rows
                .iter()
                .flatten()
                .map(|item| item.source)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            options: rows.iter().flatten().cloned().collect(),
            needed,
            plans: Vec::new(),
            payments: Vec::new(),
            visits: Vec::new(),
            paid: Cell::new(0),
            finished: Cell::new(0),
        }
    }
}
impl ProductionRules for Rules {
    type Source = u8;
    type Activation = Producer;
    type Unit = Unit;
    type Payment = Vec<Unit>;
    fn source(&self, option: &Producer) -> u8 {
        option.source
    }
    fn pay_activation(&self, option: &Producer, pool: &[Unit]) -> std::option::Option<Vec<Unit>> {
        self.paid.set(self.paid.get() + 1);
        pool.get(option.cost..).map(<[Unit]>::to_vec)
    }
    fn produced<'a>(&self, option: &'a Producer) -> &'a [Unit] {
        &option.output
    }
    fn finish(&self, pool: &[Unit]) -> std::option::Option<Vec<Unit>> {
        self.finished.set(self.finished.get() + 1);
        (pool.len() >= self.needed).then(|| pool.to_vec())
    }
}
impl FreeProductionRules for Rules {
    fn is_free(&self, option: &Producer) -> bool {
        option.cost == 0
    }
}
impl OptimizedRules for Rules {
    type Order = u8;
    fn penalty(&self, option: &Producer) -> u64 {
        option.penalty
    }
    fn candidate(&mut self, chosen: &[Producer], payment: Vec<Unit>) {
        self.plans
            .push(chosen.iter().map(|item| item.source).collect());
        self.payments.push(payment);
    }
    fn visit(&mut self, depth: usize, exhausted: bool) {
        self.visits.push((depth, exhausted));
    }
    fn order_key(&self, activation: &Producer) -> u8 {
        activation.source
    }
}
impl SearchRules for Rules {
    fn sources(&self) -> &[u8] {
        &self.sources
    }
    fn options(&self, source: &u8) -> Vec<Producer> {
        self.options
            .iter()
            .filter(|item| item.source == *source)
            .cloned()
            .collect()
    }
    fn penalty(&self, option: &Producer) -> u64 {
        OptimizedRules::penalty(self, option)
    }
    fn candidate(&mut self, chosen: &[Producer], payment: Vec<Unit>) {
        OptimizedRules::candidate(self, chosen, payment);
    }
    fn visit(&mut self, depth: usize, exhausted: bool) {
        OptimizedRules::visit(self, depth, exhausted);
    }
    fn stop(&self) -> bool {
        false
    }
}
pub(super) fn limits() -> Limits {
    Limits {
        penalty_ceiling: u64::MAX,
        visit_limit: Some(4096),
    }
}
pub(super) fn groups() -> Vec<Vec<Producer>> {
    vec![
        vec![option(5, 0), option(1, 0)],
        vec![option(9, 1), option(2, 1)],
    ]
}
pub(super) fn rows() -> Vec<Vec<Producer>> {
    (1..=3)
        .map(|source| vec![option(source, 0), option(source, 1)])
        .collect()
}
