//! Graft (CR 702.58) is an entry replacement paired with an optional counter move.
#[cfg(test)]
use crate::{AbilityAst, CounterKind, EffectPrimitive, EffectSpec};

#[cfg(test)]
pub(super) fn graft(count: u32) -> Vec<(AbilityAst, &'static str, &'static str)> {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::ZoneChange;
    trigger.step = None;
    trigger.to_zone = Some(crate::AbilityZone::Battlefield);
    trigger.subject = crate::TriggerSubject::Any;
    trigger.exclude_source = true;
    trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
        crate::PermanentType::Creature,
    ]));
    vec![
        (
            crate::ability_spec::static_effect_ast(EffectSpec::EntersWithCounters {
                counter: CounterKind::PlusOnePlusOne,
                count: crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(
                    i64::from(count),
                )),
            }),
            "keyword.graft.entry",
            "keyword.graft.entry",
        ),
        (
            crate::ability_spec::trigger_ast(
                trigger,
                vec![EffectSpec::Primitive(EffectPrimitive::TransferCounters {
                    donor: crate::EffectRecipient::Source,
                    recipient: crate::EffectRecipient::ResolutionObject { index: 0 },
                    counter: CounterKind::PlusOnePlusOne,
                    count: 1,
                    optional: true,
                })],
            ),
            "keyword.graft.move",
            "keyword.graft.move",
        ),
    ]
}

pub(super) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card.keywords.iter().any(|k| k == "Graft")
        && !abilities
            .iter()
            .any(|a| a.mechanic_id == "keyword.graft.move")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 5,
            detail: "Graft requires its printed numbered entry and move abilities".into(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests;
