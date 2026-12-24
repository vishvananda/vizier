use crate::{SubtypeId, TargetPredicate};

use super::{RulesTextToken, TermCase, TokenBuilder, append_card_type_list, number_expr};

/// Present creature and other permanent subtypes before basic land types.
/// Target predicates retain their canonical registry order in the artifact.
pub(super) fn append_permanent_subtypes(
    output: &mut TokenBuilder,
    catalog: &crate::DefinitionCatalog,
    subtypes: &[SubtypeId],
) {
    let land_types = [
        crate::BasicLandType::Plains,
        crate::BasicLandType::Island,
        crate::BasicLandType::Swamp,
        crate::BasicLandType::Mountain,
        crate::BasicLandType::Forest,
    ];
    let mut ordered = subtypes.to_vec();
    ordered.sort_by_key(|subtype| {
        land_types.iter().any(|land_type| {
            catalog.registries.subtypes.id_for(land_type.oracle_name()) == Some(*subtype)
        })
    });
    super::append_subtypes(output, &ordered, " or ");
}

pub(super) fn append_spell_card_types_target(
    output: &mut TokenBuilder,
    predicate: &TargetPredicate,
) {
    let TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent {
        card_types,
        aura_subtype,
    } = predicate
    else {
        unreachable!("called only for spell card type targets");
    };
    if aura_subtype.is_some() {
        output.text("instant or Aura");
    } else {
        super::append_card_type_list(output, card_types, "or");
    }
    output.text(" spell that targets a permanent you control");
}

pub(super) fn append_creature_blocking_or_blocked_by_source(output: &mut TokenBuilder) {
    output.text("creature blocking or blocked by this creature");
}

pub(super) fn append_permanent_without_subtypes(output: &mut TokenBuilder, subtypes: &[SubtypeId]) {
    output.text("non-");
    super::append_subtypes(output, subtypes, " or non-");
    output.text(" permanent");
}

pub(super) fn append_spell_subtypes(
    output: &mut super::TokenBuilder,
    subtypes: &[crate::SubtypeId],
) {
    super::append_subtypes(output, subtypes, " or ");
    output.text(" spell");
}

pub(super) fn append_continuously_controlled_creature(
    output: &mut TokenBuilder,
    subtypes: &[SubtypeId],
) {
    output.text("non-");
    super::append_subtypes(output, subtypes, " or non-");
    output.text(" creature ");
    output.token(super::RulesTextToken::PlayerReference(
        super::PlayerReference::ActivePlayer,
        super::TermCase::Canonical,
    ));
    output.text(" has controlled continuously since the beginning of the turn");
}

pub(super) fn append_numeric_target(
    output: &mut TokenBuilder,
    comparison: &crate::TargetNumericComparison,
) {
    append_numeric_target_with_bound(output, comparison, false);
}

pub(in super::super) fn append_fixed_numeric_target(
    output: &mut TokenBuilder,
    comparison: &crate::TargetNumericComparison,
) {
    append_numeric_target_with_bound(output, comparison, true);
}

fn append_numeric_target_with_bound(
    output: &mut TokenBuilder,
    comparison: &crate::TargetNumericComparison,
    suffix_mana_value_bound: bool,
) {
    if comparison.required_types.is_empty() {
        output.text(match comparison.role {
            crate::TargetObjectRole::Spell => "spell",
            crate::TargetObjectRole::Permanent => "permanent",
        });
    } else {
        append_card_type_list(output, &comparison.required_types, "or");
        if comparison.role == crate::TargetObjectRole::Spell {
            output.text(" spell");
        }
    }
    if let crate::TargetNumericValue::Counter(kind) = comparison.value {
        if comparison.comparison == crate::TargetComparison::GreaterThanOrEqual
            && comparison.operand == crate::NumberExpr::Constant(1)
        {
            output.text(" with a ");
            output.text(kind.source_name());
            output.text(" counter on it");
        } else {
            output.text(" with ");
            output.text(match comparison.comparison {
                crate::TargetComparison::LessThan => "fewer than ",
                crate::TargetComparison::LessThanOrEqual => "at most ",
                crate::TargetComparison::Equal => "exactly ",
                crate::TargetComparison::GreaterThanOrEqual => "at least ",
            });
            output.token(number_expr(comparison.operand.clone()));
            output.text(" ");
            output.text(kind.source_name());
            output.text(" counters");
        }
        return;
    }
    output.text(match comparison.value {
        crate::TargetNumericValue::ManaValue => " with mana value ",
        crate::TargetNumericValue::Power => " with power ",
        crate::TargetNumericValue::Toughness => " with toughness ",
        crate::TargetNumericValue::Counter(_) => unreachable!("counter target rendered above"),
    });
    let suffix_bound = matches!(
        comparison.value,
        crate::TargetNumericValue::Power | crate::TargetNumericValue::Toughness
    ) || suffix_mana_value_bound;
    output.text(match comparison.comparison {
        crate::TargetComparison::LessThan => "less than ",
        crate::TargetComparison::LessThanOrEqual if !suffix_bound => "less than or equal to ",
        crate::TargetComparison::GreaterThanOrEqual if !suffix_bound => "greater than or equal to ",
        _ => "",
    });
    output.token(number_expr(comparison.operand.clone()));
    if suffix_bound {
        output.text(match comparison.comparison {
            crate::TargetComparison::LessThanOrEqual => " or less",
            crate::TargetComparison::GreaterThanOrEqual => " or greater",
            _ => "",
        });
    }
}

pub(in super::super) fn append_alternative_subtypes(
    output: &mut TokenBuilder,
    subtypes: &[crate::SubtypeId],
) {
    for (index, subtype) in subtypes.iter().enumerate() {
        if index != 0 {
            output.text(if subtypes.len() == 2 {
                " or "
            } else if index + 1 == subtypes.len() {
                ", or "
            } else {
                ", "
            });
        }
        output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    }
}
