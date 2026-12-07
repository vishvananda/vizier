//! Canonical rendering of the spell-owned tapped-creature targeting condition.
use crate::{ManaSymbol, RulesTextToken};

pub(super) fn cost_reduction(generic: u32) -> Vec<RulesTextToken> {
    vec![
        RulesTextToken::Text("This spell costs ".to_owned()),
        RulesTextToken::ManaSymbol(ManaSymbol::Generic(generic)),
        RulesTextToken::Text(" less to cast if it targets a tapped creature.".to_owned()),
    ]
}
