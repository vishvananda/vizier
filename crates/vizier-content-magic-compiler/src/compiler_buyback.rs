//! Buyback is an optional casting cost, independent of the spell's effects.
pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.buyback",
            mechanic: "casting.buyback",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
        }])
        .expect("buyback frame registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_cost_registry())
}

#[cfg(test)]
#[path = "compiler_buyback_tests.rs"]
pub(crate) mod tests;

use crate::{AdditionalCostSpec, CardCoverage, ManaCostExpr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuybackSpec {
    pub mana_cost: ManaCostExpr,
    pub additional_costs: Vec<AdditionalCostSpec>,
}

use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(crate) fn record(coverage: &mut CardCoverage) {
    coverage.syntax_forms.insert("keyword.buyback".to_owned());
    coverage.mechanic_ids.insert("casting.buyback".to_owned());
}

use std::collections::BTreeSet;

pub(crate) fn collect(
    spec: Option<&BuybackSpec>,
    card_types: &mut BTreeSet<String>,
    subtypes: &mut BTreeSet<String>,
    supertypes: &mut BTreeSet<String>,
) {
    if let Some(buyback) = spec {
        collect_costs(&buyback.additional_costs, card_types, subtypes, supertypes);
    }
}

/// The registry names that a face-level list of cost components reads.
pub(crate) fn collect_costs(
    costs: &[AdditionalCostSpec],
    card_types: &mut BTreeSet<String>,
    subtypes: &mut BTreeSet<String>,
    supertypes: &mut BTreeSet<String>,
) {
    if costs.is_empty() {
        return;
    }
    let ast = crate::ability_spec::spell_effects(Vec::new(), Vec::new(), None);
    let mut spec = crate::AbilitySpec::from_ast(&ast);
    spec.additional_costs = costs.to_vec();
    card_types.extend(
        spec.referenced_permanent_types()
            .map(|value| value.oracle_name().to_owned()),
    );
    subtypes.extend(spec.referenced_subtypes().map(str::to_owned));
    supertypes.extend(spec.referenced_supertypes().map(str::to_owned));
}
