//! Combat payments carry typed declarations, never invented subject objects.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind, Wired, nonzero, proto};
use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticCombatDeclaration};

const LIMIT: usize = vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES;
const PATH: &str = "graph.pending_payment.combat_declaration";
fn invalid() -> WireError {
    WireError::new(WireErrorKind::InvalidDomain, PATH)
}
fn handles(values: Vec<u64>) -> Wired<Vec<AnalysisHandle>> {
    if values.len() > LIMIT {
        return Err(invalid());
    }
    values
        .into_iter()
        .map(|value| nonzero(value, PATH).map(AnalysisHandle))
        .collect()
}

pub(super) fn encode(
    value: Option<&SemanticCombatDeclaration>,
) -> Wired<Option<proto::PendingCombatDeclaration>> {
    use proto::pending_combat_declaration::Declaration;
    let Some(value) = value else {
        return Ok(None);
    };
    let declaration = match value {
        SemanticCombatDeclaration::Attack {
            attacker_defenders,
            attackers,
            defender,
            bands,
        } => {
            if attackers.len() > LIMIT
                || bands.len() > LIMIT
                || bands.iter().map(Vec::len).sum::<usize>() > LIMIT
            {
                return Err(invalid());
            }
            Declaration::Attack(proto::PendingAttackDeclaration {
                attacker_defenders: attacker_defenders
                    .iter()
                    .map(|(attacker, target)| proto::PendingAttackerDefender {
                        attacker: attacker.0,
                        defender: Some(match target {
                            vizier_magic::SimulationTarget::Card(handle) => {
                                proto::pending_attacker_defender::Defender::Planeswalker(handle.0)
                            }
                            vizier_magic::SimulationTarget::Player(player) => {
                                proto::pending_attacker_defender::Defender::Player(player.0)
                            }
                        }),
                    })
                    .collect(),
                attackers: attackers.iter().map(|handle| handle.0).collect(),
                defender: defender.0,
                bands: bands
                    .iter()
                    .map(|band| proto::PendingAttackBand {
                        attackers: band.iter().map(|handle| handle.0).collect(),
                    })
                    .collect(),
            })
        }
        SemanticCombatDeclaration::Block { blocks } => {
            if blocks.len() > LIMIT {
                return Err(invalid());
            }
            Declaration::Block(proto::PendingBlockDeclaration {
                blocks: blocks
                    .iter()
                    .map(|(blocker, attacker)| proto::PendingBlockAssignment {
                        blocker: blocker.0,
                        attacker: attacker.0,
                    })
                    .collect(),
            })
        }
    };
    let encoded = proto::PendingCombatDeclaration {
        declaration: Some(declaration),
    };
    decode(Some(encoded.clone()))?;
    Ok(Some(encoded))
}

pub(super) fn decode(
    value: Option<proto::PendingCombatDeclaration>,
) -> Wired<Option<SemanticCombatDeclaration>> {
    use proto::pending_combat_declaration::Declaration;
    let Some(value) = value else {
        return Ok(None);
    };
    Ok(Some(match value.declaration.ok_or_else(invalid)? {
        Declaration::Attack(value) => {
            if value.defender == 0
                || value.bands.len() > LIMIT
                || value
                    .bands
                    .iter()
                    .map(|band| band.attackers.len())
                    .sum::<usize>()
                    > LIMIT
            {
                return Err(invalid());
            }
            SemanticCombatDeclaration::Attack {
                attacker_defenders: decode_defenders(value.attacker_defenders)?,
                attackers: handles(value.attackers)?,
                defender: PlayerId(value.defender),
                bands: value
                    .bands
                    .into_iter()
                    .map(|band| handles(band.attackers))
                    .collect::<Wired<_>>()?,
            }
        }
        Declaration::Block(value) => {
            if value.blocks.len() > LIMIT {
                return Err(invalid());
            }
            SemanticCombatDeclaration::Block {
                blocks: value
                    .blocks
                    .into_iter()
                    .map(|block| {
                        Ok((
                            AnalysisHandle(nonzero(block.blocker, PATH)?),
                            AnalysisHandle(nonzero(block.attacker, PATH)?),
                        ))
                    })
                    .collect::<Wired<_>>()?,
            }
        }
    }))
}

fn decode_defenders(
    choices: Vec<proto::PendingAttackerDefender>,
) -> Wired<Vec<(AnalysisHandle, vizier_magic::SimulationTarget)>> {
    if choices.len() > LIMIT {
        return Err(invalid());
    }
    let mut seen = std::collections::BTreeSet::new();
    choices
        .into_iter()
        .map(|choice| {
            let attacker = AnalysisHandle(nonzero(choice.attacker, PATH)?);
            if !seen.insert(attacker) {
                return Err(invalid());
            }
            let defender = match choice.defender.ok_or_else(invalid)? {
                proto::pending_attacker_defender::Defender::Planeswalker(handle) => {
                    vizier_magic::SimulationTarget::Card(AnalysisHandle(nonzero(handle, PATH)?))
                }
                proto::pending_attacker_defender::Defender::Player(player) if player > 0 => {
                    vizier_magic::SimulationTarget::Player(PlayerId(player))
                }
                proto::pending_attacker_defender::Defender::Player(_) => return Err(invalid()),
            };
            Ok((attacker, defender))
        })
        .collect()
}
