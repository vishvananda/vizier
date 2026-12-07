//! Bounded library recruitment uses the ordinary resolution choice and shared moves.
use crate::{
    AbilityAst, AbilityZone, ActivationSpec, AdditionalCostSpec, BoundedZoneCardTypes,
    TargetSpecPredicate,
};

pub(crate) fn battlefield(
    mut activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
    card_types: BoundedZoneCardTypes,
    required_subtypes: Vec<String>,
    maximum_mana_value: u32,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(spec) =
        super::battlefield_search_ast(Vec::new(), Vec::new(), required_subtypes.clone())
    else {
        return None;
    };
    let mut choice = spec.resolution_object_choice?;
    choice.predicate = TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
        zone: AbilityZone::Library,
        card_types,
        required_subtypes,
        maximum_mana_value,
    };
    activation.resolution_object_choice = Some(choice);
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: spec.effects,
            duration: None,
        },
        "activated.bounded_subtype_library_search",
        "library.bounded_subtype_to_battlefield",
    ))
}

#[cfg(test)]
#[path = "compiler_library_search_bounded_tests.rs"]
pub(crate) mod tests;
