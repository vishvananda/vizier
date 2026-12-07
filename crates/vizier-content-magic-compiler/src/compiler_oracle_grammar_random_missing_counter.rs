//! Lower the sole unannounced, source-bound random counter operation.

use oracle_ir_grammar::model::ir::{
    Announcement, CounterChoice, EventSpec, Instruction, ObjectRef, ObjectSet, Operation,
    PlayerRef, PlayerSet, Program, TurnPoint,
};
use vizier_rules::RandomMissingCounterKinds;

use crate::{EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerStep, ability_spec};

use super::super::{Lowered, counters, permanents, unannounced};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &Announcement,
    body: &Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                players: PlayerSet::One(PlayerRef::AbilityController),
                point: TurnPoint::CombatBegins,
            }
        )
    {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::PutChosenCounters {
                    objects: ObjectSet::One(ObjectRef::Source),
                    choice: CounterChoice::RandomMissing(kinds),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if kinds.len() > usize::from(RandomMissingCounterKinds::MAXIMUM_LEN) {
        return None;
    }
    let kinds = kinds
        .iter()
        .map(|kind| permanents::counter(kind).or_else(|| counters::layer_six_keyword_counter(kind)))
        .collect::<Option<Vec<_>>>()?;
    let whitelist = RandomMissingCounterKinds::new(kinds)?;
    let trigger = ability_spec::step_trigger_spec(
        TriggerStep::BeginningOfCombat,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    Some((
        ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::SampleMissingSourceCounter(whitelist)],
        ),
        "trigger.random_missing_source_counter",
        "counter.random_missing_source_kind",
    ))
}
