//! Lower a target to a fixed edge of its owner's library.

use oracle_ir_grammar::model::ir;

use crate::{AbilityAst, AbilityZone, TargetSpecPredicate, compiler_triggers};

use super::super::{
    Lowered, fixed_target_exile, graveyard_triggers, is_source_entry, lone_target_slot,
    target_domain, zone_triggers,
};
use super::{
    battlefield_move_target, card_in_any_graveyard, controller_graveyard,
    controller_graveyard_filter, first_target, movement, owner_hand_target, permanent_subtype,
    type_filter,
};

pub(super) fn target_predicate(
    target: &ir::TargetSpec,
    battlefield: bool,
) -> Option<TargetSpecPredicate> {
    if battlefield {
        return battlefield_move_target(target);
    }
    card_in_any_graveyard(target)
        .or_else(|| controller_graveyard(target))
        .or_else(|| graveyard_triggers::spell_types(controller_graveyard_filter(target)?))
        .or_else(|| {
            let ir::ObjectFilter::Subtype(subtype) = controller_graveyard_filter(target)? else {
                return None;
            };
            Some(
                TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                    zone: AbilityZone::Graveyard,
                    subtypes: vec![permanent_subtype(subtype)?],
                },
            )
        })
}

pub(super) fn bottom_target_predicate(
    target: &ir::TargetSpec,
    battlefield: bool,
) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    if !battlefield {
        return target_predicate(target, false);
    }
    target_predicate(target, true).or_else(|| match &target.filter {
        filter @ Filter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController)) => {
            owner_hand_target::conjunction(std::slice::from_ref(filter))
        }
        Filter::AllOf(terms) => {
            let ([kind, property @ Filter::Property { .. }]
            | [property @ Filter::Property { .. }, kind]) = terms.as_slice()
            else {
                return None;
            };
            fixed_target_exile::numeric(vec![type_filter(kind)?], property)
        }
        _ => None,
    })
}

pub(in crate::compiler::oracle_grammar) fn trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        Count, EventSpec, EventZone, Expr::Constant, LibraryPosition, MovementDestination,
        ObjectEvent, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, TargetSlot,
    };

    let (from, to, top_syntax) = if is_source_entry(event) {
        (
            None,
            Some(AbilityZone::Battlefield),
            "trigger.source_enters_target_library_top",
        )
    } else if zone_triggers::is_source_death(event) {
        (
            Some(AbilityZone::Battlefield),
            Some(AbilityZone::Graveyard),
            "trigger.source_dies_target_library_top",
        )
    } else if matches!(
        event,
        EventSpec::Object {
            event: ObjectEvent::LeavesBattlefield,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        }
    ) {
        (
            Some(AbilityZone::Battlefield),
            None,
            "trigger.source_leaves_target_library_top",
        )
    } else {
        return None;
    };
    let ir::Operation::Move {
        objects,
        destination: destination @ MovementDestination::Library { position, .. },
        qualifiers,
    } = operation
    else {
        return None;
    };
    let syntax = match position {
        LibraryPosition::Top => top_syntax,
        LibraryPosition::Bottom if is_source_entry(event) => {
            "trigger.source_enters_target_library_bottom"
        }
        _ => return None,
    };
    let target = lone_target_slot(announcement)?;
    if !qualifiers.is_empty() || target.players.is_some() {
        return None;
    }
    let battlefield = target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield);
    let minimum = match (&target.count, objects) {
        (Count::Exactly(Constant(1)), objects) if first_target(objects) => 1,
        (Count::UpTo(Constant(1)), ObjectSet::Targets(TargetSlot(0)))
            if matches!(position, LibraryPosition::Top)
                && is_source_entry(event)
                && !battlefield =>
        {
            0
        }
        _ => return None,
    };
    let (AbilityAst::SpellEffects(mut spell), _, mechanic) =
        movement(target, battlefield, destination)?
    else {
        return None;
    };
    if minimum == 0 {
        spell.targets.first_mut()?.minimum = minimum;
    }
    let mut ast = compiler_triggers::source_zone_change_effects_ast(from, to, spell.effects);
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    *targets = spell.targets;
    Some((ast, syntax, mechanic))
}
