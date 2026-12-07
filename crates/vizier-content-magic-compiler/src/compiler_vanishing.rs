//! CR 702.63 expands into an entry replacement and two independent triggers.
use crate::{AbilityAst, CounterKind, EffectSpec, TriggerEventKind};

type Part = (AbilityAst, &'static str, &'static str);

pub(super) fn vanishing(count: Option<u32>) -> Vec<Part> {
    let mut parts = Vec::new();
    if let Some(count) = count {
        parts.push((
            crate::ability_spec::static_effect_ast(EffectSpec::EntersWithCounters {
                counter: CounterKind::Time,
                count: crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(
                    i64::from(count),
                )),
            }),
            "counter.entry_time_counters",
            "counter.entry_time_counters",
        ));
    }
    let mut upkeep = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    upkeep.intervening_condition = Some(crate::TriggerConditionSpec::All(vec![
        crate::EffectCondition::SourceCounterCountAfterChangeAtLeast {
            counter: CounterKind::Time,
            change: 0,
            threshold: 1,
        },
    ]));
    parts.push((
        crate::ability_spec::trigger_ast(
            upkeep,
            vec![EffectSpec::ChangeSourceCounters {
                counter: CounterKind::Time,
                amount: crate::ResolutionNumberExpression::Constant(-1),
                maximum: None,
            }],
        ),
        "trigger.upkeep_remove_time_counter",
        "trigger.upkeep_remove_time_counter",
    ));
    let mut last = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    last.event = TriggerEventKind::LastCounterRemoved(CounterKind::Time);
    last.step = None;
    last.subject = crate::TriggerSubject::Source;
    parts.push((
        crate::ability_spec::trigger_ast(
            last,
            vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        ),
        "trigger.last_time_counter_sacrifice",
        "trigger.last_time_counter_sacrifice",
    ));
    parts
}
