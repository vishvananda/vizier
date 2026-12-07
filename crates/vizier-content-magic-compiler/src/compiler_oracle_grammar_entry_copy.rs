//! Structural entry-copy exceptions and their linked abilities.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{Lowered, single_operation, single_target, target_move, without_presentation};
use crate::PermanentType;

fn optional(body: &ir::Program) -> Option<&ir::Program> {
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    Some(body)
}

fn copy_exception(body: &ir::Program) -> Option<(PermanentType, &[ir::CopyException])> {
    let ir::Operation::ModifyEvent {
        change:
            ir::EventChange::Entry(ir::BattlefieldState::CopyOf {
                objects:
                    ir::ObjectSet::Zone {
                        kind: ir::ObjectKind::Permanent,
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        filter,
                    },
                exceptions,
                until: None,
            }),
    } = single_operation(optional(body)?)?
    else {
        return None;
    };
    Some((target_move::type_filter(filter)?, exceptions))
}

pub(super) fn ordinary(body: &ir::Program) -> Option<Lowered> {
    let (permanent_type, exceptions) = copy_exception(body)?;
    if !matches!(
        permanent_type,
        PermanentType::Artifact
            | PermanentType::Creature
            | PermanentType::Enchantment
            | PermanentType::Land
    ) {
        return None;
    }
    let add_card_type = match exceptions {
        [] => None,
        [ir::CopyException::AddCardTypes(types)]
            if matches!(types.as_slice(), [CardType::Enchantment]) =>
        {
            Some(PermanentType::Enchantment)
        }
        _ => return None,
    };
    Some(crate::compiler_copy::enters_as_copy(
        permanent_type,
        add_card_type,
    ))
}

pub(in crate::compiler::oracle_grammar) fn with_upkeep_recopy(
    ability: &ir::Ability,
) -> Option<Vec<Lowered>> {
    use ir::{CopyException, ObjectRef::Source};

    let ir::Ability::Replacement {
        active: ir::ReplacementActive::SourceEntering,
        event:
            ir::ReplacementEvent::Enter {
                objects: ir::ObjectFilter::SameObject(Source),
            },
        body,
    } = without_presentation(ability)
    else {
        return None;
    };
    let (
        PermanentType::Creature,
        [
            CopyException::KeepColors,
            CopyException::AddAbilities(added),
        ],
    ) = copy_exception(body)?
    else {
        return None;
    };
    let [ability] = added.as_slice() else {
        return None;
    };
    let ir::Ability::Triggered {
        announcement,
        event:
            ir::EventSpec::Turn {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                point: ir::TurnPoint::UpkeepBegins,
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        body,
    } = without_presentation(ability)
    else {
        return None;
    };
    let target = single_target(announcement)?;
    if target.kind != ir::TargetKind::Object(ir::ObjectDomain::permanent())
        || !matches!(
            target.filter,
            ir::ObjectFilter::CardType(CardType::Creature)
        )
    {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(Source)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(optional(body)?)?
    else {
        return None;
    };
    let [
        ir::Change::CopyOf {
            object: ir::ObjectRef::Target { slot, index: 0 },
            exceptions,
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    (slot.0 == target.slot.0
        && matches!(
            exceptions.as_slice(),
            [CopyException::KeepColors, CopyException::AddCurrentAbility]
        ))
    .then(|| crate::compiler_copy::enters_as_copy_with_upkeep_recopy().into())
}
