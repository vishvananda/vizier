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
                // `resolve_permitted` names the player of a grant.
                vizier_rules::DurationPlayer::PermittedPlayer => {
                    return Duration::Uses(crate::state::GameInt::ZERO);
                }
            },
            step: match step {
                vizier_rules::DurationStep::Upkeep => crate::state::StepKind::Upkeep,
                vizier_rules::DurationStep::Cleanup => crate::state::StepKind::Cleanup,
                vizier_rules::DurationStep::End => crate::state::StepKind::End,
                // A draw deadline is the end of the upkeep (`boundary`).
                vizier_rules::DurationStep::UpkeepEnd => crate::state::StepKind::Draw,
                vizier_rules::DurationStep::CombatEnd => crate::state::StepKind::EndOfCombat,
            },
            created_during: engine.active_flow().turn.turn,
        },
        vizier_rules::DurationKind::UntilNextTurn { player } => Duration::UntilNextTurn {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            player: match player {
                vizier_rules::DurationPlayer::EffectController => controller,
                vizier_rules::DurationPlayer::PermittedPlayer => {
                    return Duration::Uses(crate::state::GameInt::ZERO);
                }
            },
            created_during: engine.active_flow().turn.turn,
        },
        vizier_rules::DurationKind::Permanent => Duration::Permanent,
        // Only a creation with captures can name the player
        // (`requested_duration`). Every other path gets a spent duration,
        // which validation rejects.
        vizier_rules::DurationKind::DuringNextTurn { .. } => {
            Duration::Uses(crate::state::GameInt::ZERO)
        }
        vizier_rules::DurationKind::UntilOccurrence(event) => {
            Duration::UntilOccurrence { scope: turn, event }
        }
    }
}

/// The duration of a permission for `permitted`. A deadline can name that
/// player, and "during their next turn" always does (rule 611.2a).
pub(super) fn permission_duration(
    engine: RulesQuery<'_>,
    duration: vizier_rules::DurationKind,
    source: &ObjectReference,
    controller: PlayerId,
    permitted: PlayerId,
) -> Duration {
    use vizier_rules::{DurationKind, DurationPlayer};
    let (duration, player) = match duration {
        DurationKind::UntilNextStep {
            player: DurationPlayer::PermittedPlayer,
            step,
        } => (
            DurationKind::UntilNextStep {
                player: DurationPlayer::EffectController,
                step,
            },
            permitted,
        ),
        DurationKind::UntilNextTurn {
            player: DurationPlayer::PermittedPlayer,
        } => (
            DurationKind::UntilNextTurn {
                player: DurationPlayer::EffectController,
            },
            permitted,
        ),
        DurationKind::DuringNextTurn { .. } => {
            return Duration::DuringNextTurn {
                game: engine.address().game,
                flow: engine.active_flow_id(),
                player: permitted,
                created_during: engine.active_flow().turn.turn,
            };
        }
        other => (other, controller),
    };
    query_duration(engine, duration, source, player)
}

/// The duration of an effect that keeps no duration conditions of its own: a
/// rule or a permission. "While you control it" is then part of the duration.
pub(super) fn query_duration<'a>(
    engine: impl Into<RulesQuery<'a>>,
    duration: vizier_rules::DurationKind,
    source: &ObjectReference,
    controller: PlayerId,
) -> Duration {
    if is_source_control(&duration) {
        return match source {
            ObjectReference::Live(_) => Duration::WhileSourceControlled(source.clone()),
            ObjectReference::LastKnown(_) => Duration::Uses(crate::state::GameInt::ZERO),
        };
    }
    effect_duration(engine, duration, source, controller)
}

pub(super) fn is_source_control(duration: &vizier_rules::DurationKind) -> bool {
    matches!(duration, vizier_rules::DurationKind::WhileConditions(conditions)
    if matches!(conditions.as_slice(), [vizier_rules::DurationCondition::ObjectControlledBy {
        object: vizier_rules::DurationObject::Source,
        player: vizier_rules::DurationPlayer::EffectController,
    }]))
}

/// Whether every condition reads the affected object, so that the interval
/// belongs to that object and the source may leave first.
fn reads_only_affected(conditions: &[vizier_rules::DurationCondition]) -> bool {
    !conditions.is_empty()
        && conditions.iter().all(|condition| {
            matches!(
                condition,
                vizier_rules::DurationCondition::ObjectHasCounter {
                    object: vizier_rules::DurationObject::Affected,
                    ..
                } | vizier_rules::DurationCondition::ObjectIsTapped {
                    object: vizier_rules::DurationObject::Affected
                } | vizier_rules::DurationCondition::ObjectInState {
                    object: vizier_rules::DurationObject::Affected,
                    ..
                }
            )
        })
}

#[cfg(test)]
#[path = "effect_creation_duration_tests.rs"]
mod duration_tests;
