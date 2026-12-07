//! Checked top-library exile and exact play-permission result.
use crate::{EffectSpec, LibraryTopAction};
use oracle_ir_grammar::model::ir::{
    self, Instruction, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
};

use super::{Lowered, controller_top_count, face_up_exile, unannounced};

pub(in crate::compiler::oracle_grammar::lowering) fn conditional_exile_play(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let ir::EventSpec::Turn {
        point: ir::TurnPoint::EndStepBegins,
        players: PlayerSet::One(PlayerRef::AbilityController),
    } = event
    else {
        return None;
    };
    let [movement, permission] = body.instructions.as_slice() else {
        return None;
    };
    let threshold = super::super::conditions::controlled_creature_power_threshold(condition)?;
    let action = exile_play(movement, permission)?;
    if !unannounced(announcement) || action != LibraryTopAction::ExileUntilNextExile {
        return None;
    }
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::End,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.intervening_condition = Some(crate::TriggerConditionSpec::All(vec![
        crate::EffectCondition::ControllerControlsCreaturePowerAtLeast(threshold),
    ]));
    Some((
        crate::ability_spec::trigger_ast(trigger, vec![EffectSpec::LibraryTop(action)]),
        "trigger.end_step_power_exile_for_play",
        "zone.exile_top_until_next_exile",
    ))
}

pub(super) fn exile_play(
    exile: &Instruction,
    permission: &Instruction,
) -> Option<LibraryTopAction> {
    let Instruction::Effect {
        operation:
            Operation::Move {
                objects,
                destination,
                qualifiers,
            },
        result: exiled,
    } = exile
    else {
        return None;
    };
    let count = u16::try_from(controller_top_count(objects)?).ok()?;
    if !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&count)
        || !face_up_exile(destination)
        || !qualifiers.is_empty()
    {
        return None;
    }
    let Instruction::Effect {
        operation:
            Operation::CreateContinuousEffect {
                source: ObjectRef::Source,
                affected: ir::EffectSubjects::Players(PlayerSet::One(PlayerRef::AbilityController)),
                changes,
                duration,
                evaluation: ir::EffectEvaluation::LiveObjects,
            },
        ..
    } = permission
    else {
        return None;
    };
    let [
        ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
            cards,
            origins,
            action: ir::CardPlayAction::Either,
            filter: ObjectFilter::Any,
            terms: None,
            cast_effects: None,
            counter_payment: None,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    let moved = match cards {
        ObjectSet::Transition {
            result,
            phase: ir::ObjectPhase::After,
        } => result,
        ObjectSet::One(ObjectRef::Result {
            result,
            phase: ir::ObjectPhase::After,
            index: 0,
        }) if count == 1 => result,
        _ => return None,
    };
    if moved.0 != exiled.0 || origins.0 != [ir::EventZone::Exile] {
        return None;
    }
    let duration = match duration {
        ir::Duration::UntilAnotherExiled {
            by: PlayerSet::One(PlayerRef::AbilityController),
            with: ObjectRef::Source,
        } if count == 1 => return Some(LibraryTopAction::ExileUntilNextExile),
        ir::Duration::EndOfTurn => vizier_rules::DurationKind::UntilEndOfTurn,
        ir::Duration::UntilEndOfNextTurn(PlayerRef::AbilityController) => {
            vizier_rules::DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Cleanup,
            }
        }
        ir::Duration::UntilNext {
            players: PlayerSet::One(PlayerRef::AbilityController),
            point: ir::TurnPoint::UpkeepBegins,
        } => vizier_rules::DurationKind::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Upkeep,
        },
        _ => return None,
    };
    Some(LibraryTopAction::ExileForPlay { count, duration })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printed_next_turn_play_duration_binds_to_its_exact_exiled_cards() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("testdata/wrenn-resolve-v240-face.json")).unwrap();
        let provider = face["identity"]["provider_id"].as_str().unwrap();
        assert_eq!(provider, "a7d8c99c-cd44-4bad-82e6-7c7cff9bd89f");
        assert_eq!(face["schema_version"], ir::SCHEMA_VERSION);
        let card: ir::Card = serde_json::from_value(face["readings"][0]["card"].clone()).unwrap();
        oracle_ir_grammar::model::validate::card(&card).unwrap();
        let [ir::Ability::Spell { announcement, body }] = card.abilities.as_slice() else {
            panic!("one canonical spell");
        };
        assert!(unannounced(announcement));
        let [movement, permission] = body.instructions.as_slice() else {
            panic!("one canonical move receipt and one permission");
        };
        assert_eq!(
            exile_play(movement, permission),
            Some(LibraryTopAction::ExileForPlay {
                count: 2,
                duration: vizier_rules::DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Cleanup,
                },
            })
        );
        let mut wrong = permission.clone();
        let ir::Instruction::Effect {
            operation: Operation::CreateContinuousEffect { changes, .. },
            ..
        } = &mut wrong
        else {
            panic!("printed permission")
        };
        let [ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { cards, .. })] =
            changes.as_mut_slice()
        else {
            panic!("printed play rule");
        };
        *cards = ObjectSet::Transition {
            result: ir::ResultId(42),
            phase: ir::ObjectPhase::After,
        };
        assert_eq!(exile_play(movement, &wrong), None);
    }
}
