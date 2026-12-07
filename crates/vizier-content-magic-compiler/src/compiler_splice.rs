//! Parse splice once, retaining its typed host qualification and costs.

#[cfg(test)]
#[path = "compiler_splice_nonmana.rs"]
pub(crate) mod nonmana;

#[cfg(test)]
#[path = "compiler_splice_other_cost.rs"]
pub(crate) mod other_cost;

use crate::CardCoverage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpliceQualificationSpec {
    CardTypes(Vec<String>),
    Subtype(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpliceSpec {
    pub qualification: SpliceQualificationSpec,
    pub mana_cost: crate::ManaCostExpr,
    pub additional_costs: Vec<crate::AdditionalCostSpec>,
}

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.splice_mana".to_owned());
    coverage.mechanic_ids.insert("casting.splice".to_owned());
}

pub(super) fn collect(
    specs: &[SpliceSpec],
    card_types: &mut std::collections::BTreeSet<String>,
    subtypes: &mut std::collections::BTreeSet<String>,
    supertypes: &mut std::collections::BTreeSet<String>,
) {
    for spec in specs {
        let ast = crate::ability_spec::spell_effects(Vec::new(), Vec::new(), None);
        let mut ability = crate::AbilitySpec::from_ast(&ast);
        ability.additional_costs.clone_from(&spec.additional_costs);
        card_types.extend(
            ability
                .referenced_permanent_types()
                .map(|kind| kind.oracle_name().to_owned()),
        );
        subtypes.extend(ability.referenced_subtypes().map(str::to_owned));
        supertypes.extend(ability.referenced_supertypes().map(str::to_owned));
        match &spec.qualification {
            SpliceQualificationSpec::CardTypes(types) => card_types.extend(types.iter().cloned()),
            SpliceQualificationSpec::Subtype(subtype) => {
                subtypes.insert(subtype.clone());
            }
        }
    }
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::new(vec![SyntaxForm {
            id: "mtg.frame.splice.mana",
            mechanic: "casting.splice",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-splice-sneak-disturb.jsonl"],
        }])
        .expect("splice frame registration has fixtures")
    })
}
pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registered_cost_registry())
}
