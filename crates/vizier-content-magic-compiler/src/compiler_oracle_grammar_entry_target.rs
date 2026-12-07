//! Targeted battlefield-entry programs with operands bound at announcement.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::one;
use crate::{AbilityAst, EffectSpec, TargetSpecControllerRelation, TargetSpecPredicate};

use super::{
    Lowered, activation::controlled_creatures, is_source_entry, single_target, target_domain,
    target_move::permanent_type_alternatives,
};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    equipment: bool,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, ObjectRef, ObjectSet, Operation};

    is_source_entry(event).then_some(())?;
    let target = single_target(announcement)?;
    target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    )
    .then_some(())?;

    let (target, effects, syntax, capability) = match body.instructions.as_slice() {
        [
            Effect {
                operation:
                    Operation::Attach {
                        attachments: ObjectSet::One(ObjectRef::Source),
                        host:
                            ObjectRef::Target {
                                slot: ir::TargetSlot(0),
                                index: 0,
                            },
                    },
                ..
            },
        ] if equipment && controlled_creatures(&target.filter) => (
            crate::compiler_equip::equip_target_spec(),
            vec![EffectSpec::AttachSourceToTarget { optional: false }],
            "trigger.equipment_enters_attach_target",
            "attachment.source_enters_attach_target_creature_you_control",
        ),
        [Effect { operation, .. }] => (
            one(super::spell_program::creature_filter(target)?),
            vec![super::target_cant_block_this_turn(operation)?],
            "trigger.source_enters_target_cant_block",
            "combat.cant_block_until_end_of_turn",
        ),
        _ => return None,
    };
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, effects);
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(target);
    Some((ast, syntax, capability))
}

pub(super) fn opponent_permanent(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};

    let opponent = |filter: &ObjectFilter| {
        matches!(
            filter,
            ObjectFilter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    };
    let subject = match filter {
        filter if opponent(filter) => {
            return Some(TargetSpecPredicate::OpponentPermanentTypes(Vec::new()));
        }
        ObjectFilter::AllOf(filters) => match filters.as_slice() {
            [subject, controller] | [controller, subject] if opponent(controller) => subject,
            _ => return None,
        },
        _ => return None,
    };
    if matches!(subject, ObjectFilter::Not(inner) if matches!(inner.as_ref(), ObjectFilter::CardType(CardType::Land)))
    {
        let mut predicate = crate::compiler_zone_move::nonland_permanent_predicate();
        let TargetSpecPredicate::PermanentCharacteristics { controller, .. } = &mut predicate
        else {
            return None;
        };
        *controller = TargetSpecControllerRelation::OpponentOfSourceController;
        return Some(predicate);
    }
    Some(TargetSpecPredicate::OpponentPermanentTypes(
        permanent_type_alternatives(subject)?,
    ))
}
