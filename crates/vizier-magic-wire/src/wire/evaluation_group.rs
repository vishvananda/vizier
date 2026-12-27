#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_protocol::vizier::mtg::private::v2 as private;

use super::evaluation::{index16, invalid};
use super::{
    WireError, decode_location, decode_player, decode_reference, decode_target, encode_location,
    encode_player, encode_reference, encode_target, required,
};
use crate::state::{
    EvaluatedProposal, EvaluatedTokenCopy, EvaluatedTokenCreation, EvaluatedZoneMove,
    EvaluationGroup, TargetRef,
};

#[cfg(test)]
#[path = "evaluation_group_tests.rs"]
mod tests;

fn encode_counter(
    target: &TargetRef,
    counter_kind: i64,
    amount: i64,
) -> private::EvaluatedCounterChange {
    private::EvaluatedCounterChange {
        target: Some(encode_target(target)),
        counter_kind,
        amount,
    }
}
fn decode_counter(
    value: private::EvaluatedCounterChange,
) -> Result<(TargetRef, i64, i64), WireError> {
    vizier_content_magic::CounterKind::from_runtime_tag(value.counter_kind).ok_or_else(invalid)?;
    Ok((
        decode_target(required(value.target, "evaluation.counter.target")?)?,
        value.counter_kind,
        value.amount,
    ))
}

fn encode_move(movement: &EvaluatedZoneMove) -> private::EvaluatedZoneMove {
    private::EvaluatedZoneMove {
        target: Some(encode_target(&movement.target)),
        destination: Some(encode_location(movement.destination)),
        controller: Some(encode_player(movement.controller)),
        enters_tapped: movement.enters_tapped,
    }
}

fn decode_move(value: private::EvaluatedZoneMove) -> Result<EvaluatedZoneMove, WireError> {
    Ok(EvaluatedZoneMove {
        target: decode_target(required(value.target, "evaluation.move.target")?)?,
        destination: decode_location(required(value.destination, "evaluation.move.destination")?)?,
        controller: decode_player(required(value.controller, "evaluation.move.controller")?),
        enters_tapped: value.enters_tapped,
    })
}

fn encode_proposal(value: &EvaluatedProposal) -> private::EvaluatedProposal {
    use private::evaluated_proposal::Kind;
    private::EvaluatedProposal {
        kind: Some(match value {
            EvaluatedProposal::CounterChange {
                target,
                counter_kind,
                amount,
            } => Kind::CounterChange(encode_counter(target, *counter_kind, *amount)),
            EvaluatedProposal::CounterChangeBatch { changes } => {
                Kind::CounterChangeBatch(private::EvaluatedCounterChanges {
                    changes: changes
                        .iter()
                        .map(|(t, k, a)| encode_counter(t, *k, *a))
                        .collect(),
                })
            }
            EvaluatedProposal::Damage { target, amount } => {
                Kind::Damage(private::EvaluationDamageTarget {
                    target: Some(encode_target(target)),
                    amount: *amount,
                })
            }
            EvaluatedProposal::DamageBatch { recipients } => {
                Kind::DamageBatch(super::evaluation::damage::encode_batch(recipients))
            }
            EvaluatedProposal::Draw { player, count } => Kind::Draw(private::EvaluatedDraw {
                player: Some(encode_player(*player)),
                count: *count,
            }),
            EvaluatedProposal::LifeChange { player, amount } => {
                Kind::LifeChange(private::EvaluatedLifeChange {
                    player: Some(encode_player(*player)),
                    amount: *amount,
                })
            }
            EvaluatedProposal::CreateToken(creation) => {
                Kind::TokenCreation(private::EvaluatedTokenCreation {
                    definition: creation.definition.index(),
                    creation_x: creation.creation_x,
                    creation_toughness: creation.creation_toughness,
                    controller: Some(encode_player(creation.controller)),
                    count: u32::from(creation.count),
                    tapped: creation.tapped,
                })
            }
            EvaluatedProposal::CopyTokens(copy) => Kind::TokenCopy(private::EvaluatedTokenCopy {
                copied: Some(encode_reference(&copy.copied)),
                definition: copy.definition.index(),
                controller: Some(encode_player(copy.controller)),
                count: u32::from(copy.count),
                tapped: copy.tapped,
            }),
            EvaluatedProposal::ZoneMove(movement) => Kind::ZoneMove(encode_move(movement)),
            EvaluatedProposal::ZoneMoveBatch { moves } => {
                Kind::ZoneMoveBatch(private::EvaluatedZoneMoves {
                    moves: moves.iter().map(encode_move).collect(),
                })
            }
            EvaluatedProposal::LoseGame(player) => Kind::LoseGame(encode_player(*player)),
        }),
    }
}

fn decode_proposal(value: private::EvaluatedProposal) -> Result<EvaluatedProposal, WireError> {
    use private::evaluated_proposal::Kind;
    Ok(match required(value.kind, "evaluation.proposal")? {
        Kind::CounterChange(value) => {
            let (target, counter_kind, amount) = decode_counter(value)?;
            EvaluatedProposal::CounterChange {
                target,
                counter_kind,
                amount,
            }
        }
        Kind::CounterChangeBatch(value) => {
            super::bounded(value.changes.len(), "evaluation.counter.changes")?;
            EvaluatedProposal::CounterChangeBatch {
                changes: value
                    .changes
                    .into_iter()
                    .map(decode_counter)
                    .collect::<Result<_, _>>()?,
            }
        }
        Kind::Damage(value) => EvaluatedProposal::Damage {
            target: decode_target(required(value.target, "evaluation.damage.target")?)?,
            amount: value.amount,
        },
        Kind::DamageBatch(value) => {
            let request = super::evaluation::damage::decode(value)?;
            if request.result.is_some() || request.progress.is_some() {
                return Err(invalid());
            }
            EvaluatedProposal::DamageBatch {
                recipients: request.targets,
            }
        }
        Kind::Draw(value) => {
            if value.count < 0 {
                return Err(invalid());
            }
            EvaluatedProposal::Draw {
                player: decode_player(required(value.player, "evaluation.draw.player")?),
                count: value.count,
            }
        }
        Kind::LifeChange(value) => EvaluatedProposal::LifeChange {
            player: decode_player(required(value.player, "evaluation.life.player")?),
            amount: value.amount,
        },
        Kind::TokenCreation(value) => EvaluatedProposal::CreateToken(EvaluatedTokenCreation {
            definition: vizier_content_magic::TokenDefId::from_index(value.definition),
            creation_x: value.creation_x,
            creation_toughness: value.creation_toughness,
            controller: decode_player(required(value.controller, "evaluation.token.controller")?),
            count: index16(value.count)?,
            tapped: value.tapped,
        }),
        Kind::TokenCopy(value) => EvaluatedProposal::CopyTokens(EvaluatedTokenCopy {
            copied: decode_reference(required(value.copied, "evaluation.token.copied")?)?,
            definition: vizier_content_magic::TokenDefId::from_index(value.definition),
            controller: decode_player(required(value.controller, "evaluation.token.controller")?),
            count: index16(value.count)?,
            tapped: value.tapped,
        }),
        Kind::ZoneMove(value) => EvaluatedProposal::ZoneMove(decode_move(value)?),
        Kind::ZoneMoveBatch(value) => {
            if value.moves.is_empty() || value.moves.len() > usize::from(u16::MAX) {
                return Err(invalid());
            }
            EvaluatedProposal::ZoneMoveBatch {
                moves: value
                    .moves
                    .into_iter()
                    .map(decode_move)
                    .collect::<Result<_, _>>()?,
            }
        }
        Kind::LoseGame(player) => EvaluatedProposal::LoseGame(decode_player(player)),
    })
}

pub(super) fn encode(value: &EvaluationGroup) -> private::EvaluationGroup {
    use private::evaluation_group::Kind;
    let (kind, effects) = match value {
        EvaluationGroup::Simultaneous { maximum, effects } => {
            (Kind::SimultaneousMaximum(u32::from(*maximum)), effects)
        }
        EvaluationGroup::ZoneMoveThen { movement, effects } => {
            (Kind::ZoneMoveThen(encode_move(movement)), effects)
        }
    };
    private::EvaluationGroup {
        kind: Some(kind),
        effects: effects.iter().map(encode_proposal).collect(),
    }
}

pub(super) fn decode(value: private::EvaluationGroup) -> Result<EvaluationGroup, WireError> {
    use private::evaluation_group::Kind;
    // A deferred block can contain multiple separately bounded collections.
    super::bounded(value.effects.len(), "evaluation.group.effects")?;
    let effects = value
        .effects
        .into_iter()
        .map(decode_proposal)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(match required(value.kind, "evaluation.group.kind")? {
        Kind::SimultaneousMaximum(maximum) => {
            let maximum = index16(maximum)?;
            let kind = effects
                .first()
                .and_then(EvaluatedProposal::simultaneous_kind);
            if maximum == 0
                || effects.len() > usize::from(maximum)
                || effects
                    .iter()
                    .any(|effect| kind.is_none() || effect.simultaneous_kind() != kind)
            {
                return Err(invalid());
            }
            EvaluationGroup::Simultaneous { maximum, effects }
        }
        Kind::ZoneMoveThen(value) => {
            if effects.iter().any(|effect| {
                matches!(
                    effect,
                    EvaluatedProposal::Damage { .. }
                        | EvaluatedProposal::DamageBatch { .. }
                        | EvaluatedProposal::CounterChange { .. }
                        | EvaluatedProposal::CounterChangeBatch { .. }
                        | EvaluatedProposal::LifeChange { .. }
                        | EvaluatedProposal::CreateToken(_)
                        | EvaluatedProposal::CopyTokens(_)
                        | EvaluatedProposal::LoseGame(_)
                )
            }) {
                return Err(invalid());
            }
            EvaluationGroup::ZoneMoveThen {
                movement: decode_move(value)?,
                effects,
            }
        }
    })
}
