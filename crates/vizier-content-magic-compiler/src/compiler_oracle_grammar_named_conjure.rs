//! Recognize a single public name, a fixed count of one and the controller's hand.

use oracle_ir_grammar::model::ir;

use crate::{
    EffectSpec, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerStep,
    TriggerSubject,
};

use super::super::{Lowered, damage, is_source_entry, is_source_entry_or_attack, unannounced};

pub(super) fn trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::Conjure {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        card: ir::ConjuredCard::Named(name),
        count: ir::Expr::Constant(1),
        destination: ir::ConjureDestination::Hand(arrival),
        owner: None,
    } = operation
    else {
        return None;
    };
    if !unannounced(announcement) || !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let effect = EffectSpec::ConjureNamedCard { name: name.clone() };
    let mechanic = "object.conjure_named_card";
    if matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        }
    ) {
        return Some((
            crate::ability_spec::step_trigger_ast(
                TriggerStep::Upkeep,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
                effect,
            ),
            "trigger.upkeep_named_conjure",
            mechanic,
        ));
    }
    if damage::source_combat_player(event) {
        return Some((
            crate::compiler_triggers::damage_trigger_ast(
                TriggerSubject::SourceCombatDamage,
                Some(TargetSpecPredicate::Player),
                effect,
            ),
            "trigger.source_combat_damage_player_named_conjure",
            mechanic,
        ));
    }
    if is_source_entry(event) {
        return Some((
            crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]),
            "trigger.source_entry_named_conjure",
            mechanic,
        ));
    }
    is_source_entry_or_attack(event).then(|| {
        (
            crate::compiler_triggers::source_entry_or_attack_trigger_ast(effect),
            "trigger.source_entry_or_attack_named_conjure",
            mechanic,
        )
    })
}
