//! Atomic effect assembly retained across evaluator work slices.

use crate::state::{EvaluatedProposal, EvaluatedTokenCopy, EvaluatedTokenCreation};
use vizier_rules::Register;

use super::{EvaluationError, ProgramEffect, RegisterFile, TokenAttack, evaluate_zone_move};
pub(super) use crate::state::EvaluationGroup as Group;

pub(super) trait EvaluationGroupExt: Sized {
    fn zone_move_then(
        inputs: &[Register],
        registers: &RegisterFile,
    ) -> Result<Self, EvaluationError>;
    fn effects_mut(&mut self) -> &mut Vec<EvaluatedProposal>;
    fn push(&mut self, effect: ProgramEffect) -> Result<(), EvaluationError>;
    fn terminator_error(&self) -> EvaluationError;
    fn finish(self) -> Result<Vec<ProgramEffect>, EvaluationError>;
}

impl EvaluationGroupExt for Group {
    fn zone_move_then(
        inputs: &[Register],
        registers: &RegisterFile,
    ) -> Result<Self, EvaluationError> {
        Ok(Self::ZoneMoveThen {
            movement: evaluate_zone_move(inputs, registers)?,
            effects: Vec::new(),
        })
    }

    fn effects_mut(&mut self) -> &mut Vec<EvaluatedProposal> {
        match self {
            Self::Simultaneous { effects, .. } | Self::ZoneMoveThen { effects, .. } => effects,
        }
    }

    fn push(&mut self, effect: ProgramEffect) -> Result<(), EvaluationError> {
        let proposal = match effect {
            ProgramEffect::CounterChange {
                target,
                counter_kind,
                amount,
            } => EvaluatedProposal::CounterChange {
                target,
                counter_kind,
                amount,
            },
            ProgramEffect::Proposal(proposal) => proposal,
            ProgramEffect::Damage { target, amount } => {
                EvaluatedProposal::Damage { target, amount }
            }
            ProgramEffect::LifeChange { player, amount } => {
                EvaluatedProposal::LifeChange { player, amount }
            }
            // Attackers of one batch would each replace the same combat
            // record, and a creation proposal has no colors of its own.
            ProgramEffect::CreateToken {
                definition,
                creation_colors: None,
                creation_x,
                creation_toughness,
                controller,
                count,
                tapped,
                attacking: TokenAttack::Not,
            } => EvaluatedProposal::CreateToken(EvaluatedTokenCreation {
                definition,
                creation_x,
                creation_toughness,
                controller,
                count,
                tapped,
            }),
            ProgramEffect::CopyObjectTokens {
                size: None,
                copied,
                definition,
                controller,
                count,
                tapped,
                attacking: TokenAttack::Not,
            } => EvaluatedProposal::CopyTokens(EvaluatedTokenCopy {
                copied,
                definition,
                controller,
                count,
                tapped,
            }),
            ProgramEffect::CoreAction(super::CoreActionEffect::LoseGame { player }) => {
                EvaluatedProposal::LoseGame(player)
            }
            _ => {
                return Err(EvaluationError::UnsupportedOperation(
                    "effect group proposal",
                ));
            }
        };
        if let Self::Simultaneous { maximum, effects } = self {
            if effects.len() >= usize::from(*maximum) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: effects.len() + 1,
                    maximum: *maximum,
                });
            }
            let kind = proposal.simultaneous_kind();
            if kind.is_none()
                || effects
                    .first()
                    .is_some_and(|effect| effect.simultaneous_kind() != kind)
            {
                return Err(EvaluationError::UnsupportedOperation(
                    "mixed simultaneous proposals",
                ));
            }
        }
        self.effects_mut().push(proposal);
        Ok(())
    }

    fn terminator_error(&self) -> EvaluationError {
        EvaluationError::UnsupportedOperation(match self {
            Self::Simultaneous { .. } => "Simultaneous terminator",
            Self::ZoneMoveThen { .. } => "ProposeZoneMoveThen terminator",
        })
    }

    /// The effects of a finished group. They are emitted together, so they
    /// commit as one event.
    fn finish(self) -> Result<Vec<ProgramEffect>, EvaluationError> {
        match self {
            Self::ZoneMoveThen { movement, effects } => {
                Ok(vec![ProgramEffect::ZoneMoveThen { movement, effects }])
            }
            Self::Simultaneous { maximum, effects } => {
                if effects.len() > usize::from(maximum) {
                    return Err(EvaluationError::SelectionBoundExceeded {
                        actual: effects.len(),
                        maximum,
                    });
                }
                if effects
                    .first()
                    .is_some_and(|effect| matches!(effect, EvaluatedProposal::Damage { .. }))
                {
                    let recipients = effects
                        .into_iter()
                        .map(|effect| match effect {
                            EvaluatedProposal::Damage { target, amount } => Ok((target, amount)),
                            _ => Err(EvaluationError::UnsupportedOperation(
                                "mixed simultaneous proposals",
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    return Ok(vec![ProgramEffect::Proposal(
                        EvaluatedProposal::DamageBatch { recipients },
                    )]);
                }
                // Life changes, creations and game losses have no batch form.
                // Each one stays an effect of this one commit (rule 608.2f).
                if matches!(
                    effects.first(),
                    Some(
                        EvaluatedProposal::LifeChange { .. }
                            | EvaluatedProposal::CreateToken(_)
                            | EvaluatedProposal::CopyTokens(_)
                            | EvaluatedProposal::LoseGame(_)
                    )
                ) {
                    return effects.iter().map(scalar_effect).collect();
                }
                if effects
                    .first()
                    .is_some_and(|effect| matches!(effect, EvaluatedProposal::CounterChange { .. }))
                {
                    let changes = effects
                        .into_iter()
                        .map(|effect| match effect {
                            EvaluatedProposal::CounterChange {
                                target,
                                counter_kind,
                                amount,
                            } => Ok((target, counter_kind, amount)),
                            _ => Err(EvaluationError::UnsupportedOperation(
                                "mixed counter proposals",
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    return Ok(vec![ProgramEffect::Proposal(
                        EvaluatedProposal::CounterChangeBatch { changes },
                    )]);
                }
                let moves = effects
                    .into_iter()
                    .map(|effect| match effect {
                        EvaluatedProposal::ZoneMove(movement) => Ok(movement),
                        _ => Err(EvaluationError::UnsupportedOperation("Simultaneous")),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(if moves.is_empty() {
                    Vec::new()
                } else {
                    vec![ProgramEffect::Proposal(EvaluatedProposal::ZoneMoveBatch {
                        moves,
                    })]
                })
            }
        }
    }
}

/// The ordinary effect of one life change or creation of a finished group.
fn scalar_effect(proposal: &EvaluatedProposal) -> Result<ProgramEffect, EvaluationError> {
    match proposal {
        EvaluatedProposal::LifeChange { player, amount } => Ok(ProgramEffect::LifeChange {
            player: *player,
            amount: *amount,
        }),
        EvaluatedProposal::CreateToken(creation) => Ok(ProgramEffect::CreateToken {
            definition: creation.definition,
            creation_colors: None,
            creation_x: creation.creation_x,
            creation_toughness: creation.creation_toughness,
            controller: creation.controller,
            count: creation.count,
            tapped: creation.tapped,
            attacking: TokenAttack::Not,
        }),
        EvaluatedProposal::CopyTokens(copy) => Ok(ProgramEffect::CopyObjectTokens {
            size: None,
            copied: copy.copied.clone(),
            definition: copy.definition,
            controller: copy.controller,
            count: copy.count,
            tapped: copy.tapped,
            attacking: TokenAttack::Not,
        }),
        EvaluatedProposal::LoseGame(player) => Ok(ProgramEffect::CoreAction(
            super::CoreActionEffect::LoseGame { player: *player },
        )),
        EvaluatedProposal::CounterChange { .. }
        | EvaluatedProposal::CounterChangeBatch { .. }
        | EvaluatedProposal::Damage { .. }
        | EvaluatedProposal::DamageBatch { .. }
        | EvaluatedProposal::Draw { .. }
        | EvaluatedProposal::ZoneMove(_)
        | EvaluatedProposal::ZoneMoveBatch { .. } => Err(EvaluationError::UnsupportedOperation(
            "mixed simultaneous proposals",
        )),
    }
}
