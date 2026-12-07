//! Bind a public choice to the explicit player observed by its trigger.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::public_object_selection::ChoiceActor;

use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TargetSpecControllerRelation,
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerStep,
};

pub(super) fn actor(event: &ir::EventSpec) -> ChoiceActor {
    match event {
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::All,
        } => ChoiceActor::ActivePlayer,
        ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: ir::PlayerSet::All,
            spells: ir::ObjectFilter::Any,
        } => ChoiceActor::SpellCaster,
        ir::EventSpec::Player {
            event: ir::PlayerEvent::PutsOntoBattlefield,
            players: ir::PlayerSet::All,
            objects: Some(objects),
        } if nontoken_creature(objects) => ChoiceActor::BattlefieldEntryActor,
        event if super::super::is_source_attack(event) => ChoiceActor::DefendingPlayer,
        _ => ChoiceActor::Controller,
    }
}

fn nontoken_creature(objects: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type, Not, Token};
    let AllOf(filters) = objects else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [Type(CardType::Creature), Not(excluded)] | [Not(excluded), Type(CardType::Creature)]
            if matches!(excluded.as_ref(), Token)
    )
}

pub(super) fn matches_player(actor: ChoiceActor, player: &ir::PlayerRef) -> bool {
    match actor {
        ChoiceActor::Controller => matches!(player, ir::PlayerRef::AbilityController),
        ChoiceActor::ActivePlayer
        | ChoiceActor::SpellCaster
        | ChoiceActor::BattlefieldEntryActor => {
            matches!(player, ir::PlayerRef::EventSubject)
        }
        ChoiceActor::DefendingPlayer => matches!(
            player,
            ir::PlayerRef::DefendingPlayerOf(object) if matches!(object.as_ref(), ir::ObjectRef::Source)
        ),
    }
}

pub(super) fn trigger(actor: ChoiceActor, effect: EffectSpec) -> Option<AbilityAst> {
    let mut step = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    match actor {
        ChoiceActor::ActivePlayer => {}
        ChoiceActor::SpellCaster => {
            return Some(
                crate::compiler_triggers::spell_cast::spell_cast_trigger_ast(
                    TargetSpecPredicate::Spell,
                    TriggerControllerScope::Any,
                    None,
                    effect,
                ),
            );
        }
        ChoiceActor::DefendingPlayer => {
            return Some(crate::compiler_ordered_zones::source_attack(effect));
        }
        ChoiceActor::BattlefieldEntryActor => {
            let mut filter = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics { nontoken, .. } = &mut filter else {
                return None;
            };
            *nontoken = true;
            step.event = TriggerEventKind::ZoneChange;
            step.step = None;
            step.to_zone = Some(AbilityZone::Battlefield);
            step.object_filter = Some(filter);
        }
        ChoiceActor::Controller => return None,
    }
    Some(crate::ability_spec::trigger_ast(step, vec![effect]))
}
