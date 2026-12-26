//! Chooser-visible scalar stack decision in the recipient graph.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;
use vizier_magic::state::TeamId;
use vizier_magic::{
    AnalysisHandle, SemanticCounterAdjustmentProgress, SemanticObjectReference,
    SemanticPendingValueChoice, SemanticRecordedDamage, SemanticRecordedRecipient,
    SemanticRecordedTarget, SemanticRecordedValue, SemanticScalarPlayerIteration,
    SemanticScalarQueryObservation, SemanticTimeTravelProgress, SemanticValueChoiceSubject,
};

use super::{WireError, WireErrorKind, Wired, ids, nonzero, proto};
use crate::wire::{decode_reference, encode_reference};

#[path = "recipient_graph_counter_choice.rs"]
mod counter_choice;

/// The number of earlier object choices that one record can hold.
const MAXIMUM_RECORDED_SELECTIONS: usize = 32;
/// The number of kept values, or of players in one of them.
const MAXIMUM_RECORDED_VALUES: usize = 32;

pub(super) fn encode_progress(
    value: &vizier_magic::SemanticResolutionProgress,
) -> Wired<proto::ResolutionProgress> {
    Ok(proto::ResolutionProgress {
        wait: value.wait,
        visit: value.visit,
        answers: value
            .answers
            .iter()
            .copied()
            .map(super::super::decision_value::encode)
            .collect(),
        selections: value
            .selections
            .iter()
            .map(|objects| encode_selection(objects))
            .collect::<Wired<_>>()?,
        values: value
            .values
            .iter()
            .map(encode_value)
            .collect::<Wired<_>>()?,
    })
}

type RecordedValue = SemanticRecordedValue<SemanticObjectReference>;

fn encode_value(value: &RecordedValue) -> Wired<proto::RecordedValue> {
    use proto::recorded_value::Value;
    let value = match value {
        SemanticRecordedValue::Absent => Value::Absent(true),
        SemanticRecordedValue::Bool(value) => Value::Boolean(*value),
        SemanticRecordedValue::Integer(value) => Value::Integer(*value),
        SemanticRecordedValue::Player(player) => Value::Player(player.0),
        SemanticRecordedValue::Players(players) => Value::Players(proto::RecordedPlayers {
            players: players.iter().map(|player| player.0).collect(),
        }),
        SemanticRecordedValue::Object(object) => Value::Object(encode_object(Some(object))?),
        SemanticRecordedValue::Objects(objects) => Value::Objects(proto::RecordedSelection {
            objects: objects
                .iter()
                .map(|object| encode_object(Some(object)))
                .collect::<Wired<_>>()?,
        }),
        SemanticRecordedValue::Target(target) => Value::Target(encode_target(target)?),
        SemanticRecordedValue::Targets(targets) => Value::Targets(proto::RecordedTargets {
            targets: targets.iter().map(encode_target).collect::<Wired<_>>()?,
        }),
        SemanticRecordedValue::Damage(damage) => Value::Damage(proto::RecordedDamage {
            total: damage.total,
            recipients: damage
                .recipients
                .iter()
                .map(|recipient| {
                    Ok(proto::RecordedRecipient {
                        target: Some(encode_target(&recipient.target)?),
                        amount: recipient.amount,
                        bound: recipient.bound,
                        excess: recipient.excess,
                    })
                })
                .collect::<Wired<_>>()?,
        }),
    };
    Ok(proto::RecordedValue { value: Some(value) })
}

type RecordedTarget = SemanticRecordedTarget<SemanticObjectReference>;

fn encode_target(target: &RecordedTarget) -> Wired<proto::RecordedTarget> {
    use proto::recorded_target::Target;
    let target = match target {
        SemanticRecordedTarget::Object(object) => Target::Object(encode_object(Some(object))?),
        SemanticRecordedTarget::Player(player) => Target::Player(player.0),
        SemanticRecordedTarget::Team(team) => Target::Team(team.0),
    };
    Ok(proto::RecordedTarget {
        target: Some(target),
    })
}

fn decode_target(target: proto::RecordedTarget) -> Wired<RecordedTarget> {
    use proto::recorded_target::Target;
    let target = target.target.ok_or_else(missing_target)?;
    Ok(match target {
        Target::Object(object) => SemanticRecordedTarget::Object(seen(decode_object(object)?)?),
        Target::Player(player) => SemanticRecordedTarget::Player(PlayerId(player)),
        Target::Team(team) => SemanticRecordedTarget::Team(TeamId(team)),
    })
}

fn missing_target() -> WireError {
    WireError::new(
        WireErrorKind::MissingField,
        "graph.resolution_progress.values.target",
    )
}

/// The count of targets or recipients that one value can hold.
fn bounded(count: usize) -> Wired<()> {
    if count > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "graph.resolution_progress.values.targets",
        ));
    }
    Ok(())
}

fn decode_value(value: proto::RecordedValue) -> Wired<RecordedValue> {
    use proto::recorded_value::Value;
    let value = value.value.ok_or_else(|| {
        WireError::new(
            WireErrorKind::MissingField,
            "graph.resolution_progress.values",
        )
    })?;
    Ok(match value {
        Value::Absent(true) => SemanticRecordedValue::Absent,
        Value::Absent(false) => {
            return Err(WireError::new(
                WireErrorKind::MissingField,
                "graph.resolution_progress.values.absent",
            ));
        }
        Value::Boolean(value) => SemanticRecordedValue::Bool(value),
        Value::Integer(value) => SemanticRecordedValue::Integer(value),
        Value::Player(player) => SemanticRecordedValue::Player(PlayerId(player)),
        Value::Players(players) => {
            if players.players.len() > MAXIMUM_RECORDED_VALUES {
                return Err(WireError::new(
                    WireErrorKind::CollectionTooLarge,
                    "graph.resolution_progress.values.players",
                ));
            }
            SemanticRecordedValue::Players(players.players.into_iter().map(PlayerId).collect())
        }
        Value::Object(object) => SemanticRecordedValue::Object(seen(decode_object(object)?)?),
        Value::Objects(objects) => SemanticRecordedValue::Objects(
            decode_selection(objects)?
                .into_iter()
                .map(seen)
                .collect::<Wired<_>>()?,
        ),
        Value::Target(target) => SemanticRecordedValue::Target(decode_target(target)?),
        Value::Targets(targets) => {
            bounded(targets.targets.len())?;
            SemanticRecordedValue::Targets(
                targets
                    .targets
                    .into_iter()
                    .map(decode_target)
                    .collect::<Wired<_>>()?,
            )
        }
        Value::Damage(damage) => {
            bounded(damage.recipients.len())?;
            SemanticRecordedValue::Damage(SemanticRecordedDamage {
                total: damage.total,
                recipients: damage
                    .recipients
                    .into_iter()
                    .map(|recipient| {
                        Ok(SemanticRecordedRecipient {
                            target: decode_target(recipient.target.ok_or_else(missing_target)?)?,
                            amount: recipient.amount,
                            bound: recipient.bound,
                            excess: recipient.excess,
                        })
                    })
                    .collect::<Wired<_>>()?,
            })
        }
    })
}

/// A kept value holds no object that the viewer may not see.
fn seen(object: Option<SemanticObjectReference>) -> Wired<SemanticObjectReference> {
    object.ok_or_else(|| {
        WireError::new(
            WireErrorKind::MissingField,
            "graph.resolution_progress.values.reference",
        )
    })
}

fn encode_object(object: Option<&SemanticObjectReference>) -> Wired<proto::RecordedObject> {
    Ok(proto::RecordedObject {
        reference: object
            .map(|object| ids::reference(object).map(|object| encode_reference(&object)))
            .transpose()?,
    })
}

fn decode_object(object: proto::RecordedObject) -> Wired<Option<SemanticObjectReference>> {
    object
        .reference
        .map(|reference| ids::semantic_reference(&decode_reference(reference)?))
        .transpose()
}

fn encode_selection(
    objects: &[Option<SemanticObjectReference>],
) -> Wired<proto::RecordedSelection> {
    Ok(proto::RecordedSelection {
        objects: objects
            .iter()
            .map(|object| encode_object(object.as_ref()))
            .collect::<Wired<_>>()?,
    })
}

fn decode_selection(
    selection: proto::RecordedSelection,
) -> Wired<Vec<Option<SemanticObjectReference>>> {
    if selection.objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "graph.resolution_progress.selections.objects",
        ));
    }
    selection.objects.into_iter().map(decode_object).collect()
}

/// The rebuild checks the position and the kind of each answer.
pub(super) fn decode_progress(
    value: proto::ResolutionProgress,
) -> Wired<vizier_magic::SemanticResolutionProgress> {
    if value.answers.len() > 32 {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "graph.resolution_progress.answers",
        ));
    }
    if value.selections.len() > MAXIMUM_RECORDED_SELECTIONS {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "graph.resolution_progress.selections",
        ));
    }
    if value.values.len() > MAXIMUM_RECORDED_VALUES {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "graph.resolution_progress.values",
        ));
    }
    Ok(vizier_magic::SemanticResolutionProgress {
        wait: value.wait,
        visit: value.visit,
        answers: value
            .answers
            .into_iter()
            .map(super::super::decision_value::decode)
            .collect::<Wired<_>>()?,
        selections: value
            .selections
            .into_iter()
            .map(decode_selection)
            .collect::<Wired<_>>()?,
        values: value
            .values
            .into_iter()
            .map(decode_value)
            .collect::<Wired<_>>()?,
    })
}

pub(super) fn encode(value: &SemanticPendingValueChoice) -> Wired<proto::PendingValueChoice> {
    let (handle, subject) = match value.subject {
        SemanticValueChoiceSubject::Spell(handle) => (
            handle.0,
            proto::pending_value_choice::Subject::Spell(handle.0),
        ),
        SemanticValueChoiceSubject::Ability(handle) => (
            handle.0,
            proto::pending_value_choice::Subject::Ability(handle.0),
        ),
    };
    validate(handle, &value.candidates, &value.prior)?;
    validate_observations(&value.historical_queries)?;
    validate_iteration(value.player_iteration.as_ref())?;
    validate_time_travel(value.time_travel.as_ref(), value)?;
    validate_adjustments(value)?;
    validate_called_coins(value)?;
    Ok(proto::PendingValueChoice {
        subject: Some(subject),
        called_coin_wins: value.called_coin_wins,
        counter_choice: value.counter_choice.as_ref().map(counter_choice::encode),
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        candidates: value
            .candidates
            .iter()
            .copied()
            .map(super::super::decision_value::encode)
            .collect(),
        prior: value
            .prior
            .iter()
            .copied()
            .map(super::super::decision_value::encode)
            .collect(),
        committed_prefix: value.committed_prefix,
        historical_queries: value
            .historical_queries
            .iter()
            .map(|observation| proto::ScalarQueryObservation {
                instruction: observation.instruction,
                player: observation.player.0,
                value: observation.value,
            })
            .collect(),
        time_travel: value
            .time_travel
            .as_ref()
            .map(|progress| proto::TimeTravelProgress {
                repetition: u32::from(progress.repetition),
                prior: progress.prior.clone(),
            }),
        counter_adjustments: value.counter_adjustments.as_ref().map(|progress| {
            proto::CounterAdjustmentProgress {
                current_kind: Some(vizier_protocol::vizier::mtg::v2::CounterKindId {
                    value: progress.current_kind.0,
                }),
                add: progress.add.clone(),
            }
        }),
        player_iteration: value.player_iteration.as_ref().map(|progress| {
            proto::ScalarPlayerIteration {
                players: progress.players.iter().map(|player| player.0).collect(),
                index: progress.index,
            }
        }),
    })
}

pub(super) fn decode(value: proto::PendingValueChoice) -> Wired<SemanticPendingValueChoice> {
    let counter_adjustments = value
        .counter_adjustments
        .map(|progress| {
            Ok(SemanticCounterAdjustmentProgress {
                current_kind: crate::state::CounterKindId(
                    progress
                        .current_kind
                        .ok_or_else(|| {
                            WireError::new(
                                WireErrorKind::MissingField,
                                "graph.counter_adjustments.current_kind",
                            )
                        })?
                        .value,
                ),
                add: progress.add,
            })
        })
        .transpose()?;
    let time_travel = value
        .time_travel
        .map(|p| {
            Ok(SemanticTimeTravelProgress {
                repetition: u16::try_from(p.repetition).map_err(|_| {
                    WireError::new(WireErrorKind::InvalidDomain, "graph.time_travel.repetition")
                })?,
                prior: p.prior,
            })
        })
        .transpose()?;
    let player_iteration = value
        .player_iteration
        .map(|progress| SemanticScalarPlayerIteration {
            players: progress.players.into_iter().map(PlayerId).collect(),
            index: progress.index,
        });
    validate_iteration(player_iteration.as_ref())?;
    let historical_queries = value
        .historical_queries
        .into_iter()
        .map(|observation| SemanticScalarQueryObservation {
            instruction: observation.instruction,
            player: PlayerId(observation.player),
            value: observation.value,
        })
        .collect::<Vec<_>>();
    validate_observations(&historical_queries)?;
    let candidates = value
        .candidates
        .into_iter()
        .map(super::super::decision_value::decode)
        .collect::<Wired<Vec<_>>>()?;
    let prior = value
        .prior
        .into_iter()
        .map(super::super::decision_value::decode)
        .collect::<Wired<Vec<_>>>()?;
    let subject = match value.subject {
        Some(proto::pending_value_choice::Subject::Spell(handle)) => {
            SemanticValueChoiceSubject::Spell(AnalysisHandle(handle))
        }
        Some(proto::pending_value_choice::Subject::Ability(handle)) => {
            SemanticValueChoiceSubject::Ability(AnalysisHandle(handle))
        }
        None => {
            return Err(WireError::new(
                WireErrorKind::MissingField,
                "graph.pending_value_choice.subject",
            ));
        }
    };
    let handle = match subject {
        SemanticValueChoiceSubject::Spell(handle) | SemanticValueChoiceSubject::Ability(handle) => {
            handle.0
        }
    };
    validate(handle, &candidates, &prior)?;
    let decoded = SemanticPendingValueChoice {
        called_coin_wins: value.called_coin_wins,
        counter_choice: value
            .counter_choice
            .map(counter_choice::decode)
            .transpose()?,
        subject,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        candidates,
        prior,
        committed_prefix: value.committed_prefix,
        historical_queries,
        player_iteration,
        time_travel,
        counter_adjustments,
    };
    validate_time_travel(decoded.time_travel.as_ref(), &decoded)?;
    validate_adjustments(&decoded)?;
    validate_called_coins(&decoded)?;
    counter_choice::validate(&decoded)?;
    Ok(decoded)
}

fn validate_time_travel(
    progress: Option<&SemanticTimeTravelProgress>,
    choice: &SemanticPendingValueChoice,
) -> Wired<()> {
    if progress
        .is_some_and(|p| p.prior.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) * 2)
        || progress.is_some()
            && (choice.player_iteration.is_some()
                || !choice.prior.is_empty()
                || choice.committed_prefix
                || !choice.historical_queries.is_empty())
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.time_travel",
        ));
    }
    Ok(())
}

fn validate_adjustments(value: &SemanticPendingValueChoice) -> Wired<()> {
    use crate::state::DecisionValue;
    if let Some(progress) = &value.counter_adjustments
        && (!matches!(value.subject, SemanticValueChoiceSubject::Ability(_))
            || progress.add.len() >= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            || value.candidates.as_slice()
                != [DecisionValue::Bool(false), DecisionValue::Bool(true)]
            || !value.prior.is_empty()
            || value.committed_prefix
            || !value.historical_queries.is_empty()
            || value.player_iteration.is_some()
            || value.time_travel.is_some())
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.counter_adjustments",
        ));
    }
    Ok(())
}

fn validate_called_coins(value: &SemanticPendingValueChoice) -> Wired<()> {
    use crate::state::DecisionValue;
    if value.called_coin_wins.is_some()
        && (!matches!(value.subject, SemanticValueChoiceSubject::Ability(_))
            || value.candidates.as_slice()
                != [DecisionValue::Bool(false), DecisionValue::Bool(true)]
            || !value.prior.is_empty()
            || value.committed_prefix
            || !value.historical_queries.is_empty()
            || value.player_iteration.is_some()
            || value.time_travel.is_some()
            || value.counter_adjustments.is_some())
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.called_coin_wins",
        ));
    }
    Ok(())
}

fn validate_iteration(progress: Option<&SemanticScalarPlayerIteration>) -> Wired<()> {
    if let Some(progress) = progress {
        if progress.players.is_empty()
            || progress.players.len() > usize::from(u16::MAX)
            || !usize::try_from(progress.index).is_ok_and(|index| index < progress.players.len())
            || progress
                .players
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != progress.players.len()
        {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "graph.pending_value_choice.player_iteration",
            ));
        }
        for player in &progress.players {
            nonzero(u64::from(player.0), "graph.scalar_player_iteration.player")?;
        }
    }
    Ok(())
}

fn validate_observations(observations: &[SemanticScalarQueryObservation]) -> Wired<()> {
    if observations.len() > 128
        || observations
            .windows(2)
            .any(|pair| pair[0].instruction >= pair[1].instruction)
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.pending_value_choice.historical_queries",
        ));
    }
    for observation in observations {
        nonzero(
            u64::from(observation.player.0),
            "graph.scalar_query_observation.player",
        )?;
    }
    Ok(())
}

fn validate(
    handle: u64,
    candidates: &[vizier_magic::state::DecisionValue],
    prior: &[vizier_magic::state::DecisionValue],
) -> Wired<()> {
    nonzero(handle, "graph.pending_value_choice.subject")?;
    if prior.len() > 32
        || candidates.is_empty()
        || candidates.len() > usize::from(u16::MAX)
        || candidates
            .iter()
            .any(|candidate| candidate.domain() != candidates[0].domain())
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.pending_value_choice.candidates",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_iteration_round_trips_and_rejects_malformed_wire_progress() {
        let choice = SemanticPendingValueChoice {
            called_coin_wins: None,
            counter_choice: None,
            subject: SemanticValueChoiceSubject::Spell(AnalysisHandle(42)),
            command_player: PlayerId(1),
            decision_player: PlayerId(2),
            candidates: vec![
                vizier_magic::state::DecisionValue::Bool(false),
                vizier_magic::state::DecisionValue::Bool(true),
            ],
            prior: vec![],
            committed_prefix: false,
            historical_queries: vec![],
            time_travel: None,
            counter_adjustments: None,
            player_iteration: Some(SemanticScalarPlayerIteration {
                players: vec![PlayerId(1), PlayerId(2)],
                index: 1,
            }),
        };
        let message = encode(&choice).unwrap();
        assert_eq!(decode(message.clone()).unwrap(), choice);
        for (players, index) in [
            (vec![], 0),
            (vec![1, 1], 1),
            (vec![1, 0], 1),
            (vec![1, 2], 2),
            (vec![1, 2], u32::MAX),
        ] {
            let mut malformed = message.clone();
            malformed.player_iteration = Some(proto::ScalarPlayerIteration { players, index });
            assert!(decode(malformed).is_err());
        }
    }
}
