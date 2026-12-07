/// Conditional intervals must begin on a live permanent. LKI retains facts,
/// but cannot establish a new interval. Deadlines may begin before their phase.
fn admitted_duration(
    engine: RulesQuery<'_>,
    kind: &vizier_rules::DurationKind,
    source: &ObjectReference,
    controller: PlayerId,
) -> Option<Duration> {
    let requires_live_source = match kind {
        vizier_rules::DurationKind::WhileSourceRemainsTapped => true,
        vizier_rules::DurationKind::WhileConditions(conditions) => !conditions.is_empty(),
        _ => false,
    };
    if requires_live_source
        && !matches!(source, ObjectReference::Live(id)
            if engine.object(*id).is_some_and(|object|
                matches!(object.role, ObjectRole::Permanent(_))))
    {
        return None;
    }
    let duration = effect_duration(engine, kind.clone(), source, controller);
    (!requires_live_source || engine.duration_active(&duration)).then_some(duration)
}

pub(super) fn effect_duration<'a>(
    engine: impl Into<RulesQuery<'a>>,
    duration: vizier_rules::DurationKind,
    source: &ObjectReference,
    controller: PlayerId,
) -> Duration {
    let engine = engine.into();
    let turn = crate::state::TurnIdRef {
        game: engine.address().game,
        flow: engine.active_flow_id(),
        turn: engine.active_flow().turn.turn,
    };
    match duration {
        vizier_rules::DurationKind::UntilEndOfTurn => Duration::UntilEndOfTurn(turn),
        vizier_rules::DurationKind::UntilEndOfCombat => Duration::UntilEndOfCombat(turn),
        vizier_rules::DurationKind::WhileSource => match source {
            ObjectReference::Live(_) => Duration::WhileSource(source.clone()),
            ObjectReference::LastKnown(_) => Duration::Permanent,
        },
        vizier_rules::DurationKind::WhileSourceRemainsTapped => match source {
            ObjectReference::Live(source_id) => engine
                .object(*source_id)
                .and_then(|object| match &object.role {
                    ObjectRole::Permanent(permanent) => Some(Duration::WhileSourceRemainsTapped {
                        source: source.clone(),
                        tap_state_epoch: permanent.tap_state_epoch,
                    }),
                    _ => None,
                })
                .unwrap_or(Duration::Permanent),
            ObjectReference::LastKnown(_) => Duration::Permanent,
        },
        vizier_rules::DurationKind::WhileConditions(conditions) => {
            if conditions.iter().any(|condition| {
                matches!(
                    condition,
                    vizier_rules::DurationCondition::ObjectIsTapped {
                        object: vizier_rules::DurationObject::Source
                    }
                )
            }) {
                effect_duration(
                    engine,
                    vizier_rules::DurationKind::WhileSourceRemainsTapped,
                    source,
                    controller,
                )
            } else {
                effect_duration(
                    engine,
                    vizier_rules::DurationKind::WhileSource,
                    source,
                    controller,
                )
            }
        }
        vizier_rules::DurationKind::UntilNextStep { player, step } => Duration::UntilNextStep {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            player: match player {
                vizier_rules::DurationPlayer::EffectController => controller,
            },
            step: match step {
                vizier_rules::DurationStep::Upkeep => crate::state::StepKind::Upkeep,
                vizier_rules::DurationStep::Cleanup => crate::state::StepKind::Cleanup,
            },
            created_during: engine.active_flow().turn.turn,
        },
        vizier_rules::DurationKind::UntilNextTurn { player } => Duration::UntilNextTurn {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            player: match player {
                vizier_rules::DurationPlayer::EffectController => controller,
            },
            created_during: engine.active_flow().turn.turn,
        },
        vizier_rules::DurationKind::Permanent => Duration::Permanent,
    }
}

#[cfg(test)]
#[path = "effect_creation_duration_tests.rs"]
mod duration_tests;
