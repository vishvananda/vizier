//! Exact per-face Room unlock triggers, including bounded counter targets.
use oracle_ir_grammar::model::ir;

use super::{
    Lowered, Source, counters, damage, single_announced_target, single_operation, tokens,
    unannounced,
};
use crate::{AbilityAst, TriggerControllerScope, TriggerEventKind};

pub(super) fn lower(ability: &ir::Ability, source: Source<'_>) -> Option<Lowered> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Player {
                event: ir::PlayerEvent::UnlocksDoor,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: Some(ir::ObjectFilter::SameObject(ir::ObjectRef::Source)),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let operation = single_operation(body)?;
    let (targets, effects, syntax, mechanic) = if unannounced(announcement) {
        let (effect, tokens::Recipe::Creature, _) = tokens::creation(operation, source.clause)?
        else {
            return None;
        };
        (
            Vec::new(),
            vec![effect],
            "trigger.room_door_create_token",
            "room.door_unlock.create_token",
        )
    } else if let Some((recipients, ir::Expr::Constant(amount))) = damage::from_source(operation)
        && *amount > 0
        && let Some(predicate) = single_announced_target(announcement)
            .and_then(|target| damage::target(target, recipients))
    {
        (
            vec![crate::ability_spec::one(predicate)],
            vec![crate::EffectSpec::Primitive(
                crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: crate::NumberExpr::Constant(*amount),
                    recipient: crate::EffectRecipient::Target,
                },
            )],
            "trigger.room_door_targeted_damage",
            "room.door_unlock.targeted_damage",
        )
    } else {
        let maximum = counters::support_amount(announcement, operation, false)?;
        if maximum != 2 {
            return None;
        }
        (
            vec![crate::compiler_support::target(maximum, false)],
            vec![crate::compiler_support::effect()],
            "trigger.room_door_counters",
            "room.door_unlock.counters",
        )
    };
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, effects);
    let AbilityAst::TriggeredEffects {
        trigger,
        targets: slots,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.event = TriggerEventKind::RoomDoorUnlocked;
    trigger.to_zone = None;
    trigger.controller_scope = TriggerControllerScope::SourceController;
    *slots = targets;
    Some((ast, syntax, mechanic))
}
