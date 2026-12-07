//! Bind a linked exile consumer to the unique producer on the same face.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{
    Lowered, activation, first_target, single_operation, single_target, target_domain,
    without_presentation,
};
use ir::{Ability, EventZone, ObjectFilter, ObjectKind, ObjectRef, ObjectSet};

pub(in crate::compiler::oracle_grammar) fn face(
    ability: &Ability,
    abilities: &[Ability],
) -> Option<Lowered> {
    let mut linked = abilities
        .iter()
        .filter(|ability| !matches!(without_presentation(ability), Ability::Keyword(_)));
    let (producer, consumer, None) = (linked.next()?, linked.next()?, linked.next()) else {
        return None;
    };
    let producer_program = exile_artifact_card(without_presentation(producer))?;
    if !reads_linked_activations(without_presentation(consumer)) {
        return None;
    }
    if std::ptr::eq(ability, producer) {
        Some(producer_program)
    } else if std::ptr::eq(ability, consumer) {
        Some(crate::compiler_imprint::copy_linked_activations())
    } else {
        None
    }
}

fn exile_artifact_card(ability: &Ability) -> Option<Lowered> {
    let Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let target = single_target(announcement)?;
    if !target_domain(target, &ObjectKind::Card, EventZone::Graveyard)
        || !matches!(target.filter, ObjectFilter::CardType(CardType::Artifact))
    {
        return None;
    }
    let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Exile {
                arrival,
                visibility: ir::ExileVisibility::FaceUp,
            },
        qualifiers,
    } = single_operation(body)?
    else {
        return None;
    };
    if !first_target(objects)
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some(crate::compiler_imprint::exile_artifact_card(
        activation,
        additional.into_iter().collect(),
    ))
}

fn reads_linked_activations(ability: &Ability) -> bool {
    let Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
    } = ability
    else {
        return false;
    };
    let [
        ir::Change::GainAbilitiesOf {
            objects:
                ObjectSet::Zone {
                    kind: ObjectKind::Card,
                    scope: ir::ZoneScope::Shared(EventZone::Exile),
                    filter: ObjectFilter::ExiledWith(ObjectRef::Source),
                },
            kinds,
            once_each_turn: false,
            spend_as: None,
        },
    ] = changes.as_slice()
    else {
        return false;
    };
    matches!(kinds.as_ref(), ir::Operand::List(kinds) if matches!(kinds.as_slice(),
        [ir::Operand::Term { family, form, operands }]
            if family == "CheckHasable" && form == "ActivatedAbility" && operands.is_empty()
    ))
}
