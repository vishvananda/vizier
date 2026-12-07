//! Immutable ordinary targeted-spell admission. Effects are recognized from
//! exact typed IR; their execution remains with the production interpreter.

use crate::CardPack;
use std::collections::BTreeSet;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, CardDefId, Layout, ManaSymbol,
    TargetChooser, TargetPredicate,
};
use vizier_rules::{ActionKind, Capability, Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn admitted(pack: &CardPack, definition: CardDefId) -> bool {
    let Some(card) = pack.get(definition) else {
        return false;
    };
    let Some(face) = pack.default_face(definition) else {
        return false;
    };
    let sorcery = pack.catalog().registries.card_types.id_for("Sorcery");
    let is_sorcery = sorcery.is_some_and(|kind| face.type_line.card_types.contains(&kind));
    let abilities = pack.abilities(definition);
    let [ability] = abilities.as_slice() else {
        return false;
    };
    card.layout == Layout::Normal
        && card.faces.len() == 1
        && card.deck_restrictions.is_empty()
        && card.casting_restrictions.is_empty()
        && card.keywords.is_empty()
        && face.type_line.card_types.len() == 1
        && (pack.is_instant(definition) || is_sorcery)
        && face.power.is_none()
        && face.toughness.is_none()
        && face.loyalty.is_none()
        && face.defense.is_none()
        && ordinary_cost(pack, definition)
        && metadata(ability)
        && program(pack, ability)
}

pub(super) fn ordinary_cost(pack: &CardPack, definition: CardDefId) -> bool {
    pack.default_face(definition)
        .map(|face| face.mana_cost)
        .and_then(|id| pack.catalog().cost(id))
        .is_some_and(|cost| {
            cost.symbols
                .iter()
                .all(|symbol| matches!(symbol, ManaSymbol::Generic(_) | ManaSymbol::Kind(_)))
        })
}

fn metadata(ability: &AbilityDefinition) -> bool {
    let [target] = ability.targets.as_slice() else {
        return false;
    };
    ability.kind == AbilityKind::Spell
        && ability.active_zones.zones.as_slice() == [AbilityZone::Stack]
        && ability.activation.is_none()
        && target.minimum == 1
        && target.maximum == 1
        && target.distinct
        && target.chooser == TargetChooser::AbilityController
        && matches!(
            target.predicate,
            TargetPredicate::Any | TargetPredicate::Spell
        )
        && ability.additional_costs.is_empty()
        && ability.target_count_cost_increase.is_none()
        && ability.variable_mana_requirement.is_none()
        && ability.variable_maximum.is_none()
        && ability.trigger.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.resolution_subgame.is_none()
        && ability.resolution_objects.is_empty()
        && ability.resolution_mana_spend_restrictions.is_empty()
        && ability.static_contributions.is_empty()
        && ability.mode_choice.is_none()
        && ability.traits == BTreeSet::from([AbilityTrait::SpellAbility])
        && ability.captures.is_empty()
        && ability.link.is_none()
        && ability.token_definitions.is_empty()
        && ability.programs.condition.is_none()
        && ability.programs.cost.is_none()
        && ability.programs.replacement.is_none()
        && ability.programs.continuous.is_empty()
}

fn program(pack: &CardPack, ability: &AbilityDefinition) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| pack.catalog().program(id))
    else {
        return false;
    };
    let [parameter] = program.parameters.as_slice() else {
        return false;
    };
    if program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || parameter.value_type != ValueType::Target
    {
        return false;
    }
    match program.operations.as_slice() {
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt { out: amount, value },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            },
            Operation::Return,
        ] => {
            ability.targets[0].predicate == TargetPredicate::Any
                && target == parameter
                && amount.value_type == ValueType::Int
                && amount != target
                && *value > 0
                && inputs.as_slice() == [*target, *amount]
                && program.required_capabilities
                    == BTreeSet::from([Capability::TargetValidation, Capability::DamageProposal])
        }
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] => {
            let mut required = BTreeSet::from([
                Capability::TargetValidation,
                Capability::CoreAction(ActionKind::CounterStackObject),
            ]);
            required.extend(
                ActionKind::CounterStackObject
                    .contract()
                    .required_capabilities
                    .iter()
                    .copied(),
            );
            ability.targets[0].predicate == TargetPredicate::Spell
                && target == parameter
                && inputs.as_slice() == [*target]
                && program.required_capabilities == required
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "targeted_spell_profile_tests.rs"]
mod tests;
