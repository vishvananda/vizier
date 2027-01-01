//! Modal catalog encoding. Optional flags preserve non-Spree catalog bytes.
use super::{
    ArtifactError, Decoder, Encoder, ModeChoiceDefinition, ModeDefinition, additional_cost,
    decode_id, decode_ids, decode_target, encode_id, encode_ids, encode_target, encode_vec,
};

use super::values::{decode_resolution_object_choice, encode_resolution_object_choice};

const RESOLUTION_OBJECT_CHOICE: u32 = 1 << 29;
/// Set in the ordinal of a mode that has a weight.
const WEIGHTED: u32 = 1 << 28;
/// The high bits of the maximum hold the mode history.
const HISTORY_SHIFT: u16 = 14;
/// The bits below the history hold the casting branch.
const BRANCH_SHIFT: u16 = 11;
/// Set in the maximum of a mode choice that is drawn at random.
const RANDOM_CHOICE: u16 = 1 << 10;
const OPPONENT_CHOICE: u16 = 1 << 9;
/// The value of those bits for a count condition.
const COUNT_CONDITION: u16 = 5;
/// The value of the history bits when the branch follows in a word of its
/// own. The three branch bits have no free value, and a branch has no history.
const FURTHER_BRANCH: u16 = 3;
/// The branch in that word. It starts above the values of the three bits.
const BARGAIN: u16 = 8;
const MADNESS: u16 = 10;

pub(super) fn encode(
    encoder: &mut Encoder,
    choice: &ModeChoiceDefinition,
) -> Result<(), ArtifactError> {
    encoder.u16(
        choice.minimum
            | if choice.escalate.is_some() { 1 << 8 } else { 0 }
            | if choice.awaken.is_some() { 1 << 12 } else { 0 }
            | if choice.commander_both { 1 << 11 } else { 0 }
            | if choice.allow_repetition { 1 << 10 } else { 0 }
            | if choice.cleave.is_some() { 1 << 9 } else { 0 }
            | if choice.overload.is_some() {
                1 << 14
            } else {
                0
            }
            | if choice.entwine.is_some() { 1 << 15 } else { 0 }
            | if choice.spree_costs.is_empty() {
                0
            } else {
                1 << 13
            },
    );
    if let Some(awaken) = &choice.awaken {
        encode_id(encoder, awaken.mana_cost);
        encoder.u16(awaken.amount);
    }
    if let Some(cost) = &choice.cleave {
        encode_id(encoder, cost.mana_cost);
        encode_id(encoder, cost.mechanic);
    }
    if let Some(cost) = choice.overload {
        encode_id(encoder, cost);
    }
    if let Some(cost) = &choice.entwine {
        encode_id(encoder, cost.mana_cost);
        encode_vec(encoder, &cost.additional_costs, additional_cost::encode)?;
    }
    if let Some(cost) = &choice.escalate {
        encode_id(encoder, cost.mana_cost);
        encode_vec(encoder, &cost.additional_costs, additional_cost::encode)?;
    }
    if !choice.spree_costs.is_empty() {
        encode_ids(encoder, &choice.spree_costs)?;
    }
    let further = match &choice.branch {
        Some(crate::CastingBranch::Bargain) => Some(BARGAIN),
        Some(crate::CastingBranch::Madness) => Some(MADNESS),
        None
        | Some(
            crate::CastingBranch::Kicker
            | crate::CastingBranch::Gift
            | crate::CastingBranch::Teamwork
            | crate::CastingBranch::TeamworkBoth
            | crate::CastingBranch::AdditionalCost(_)
            | crate::CastingBranch::KickerModes,
        ) => None,
    };
    if further.is_some() && (choice.unchosen.is_some() || choice.maximum_condition.is_some()) {
        return Err(ArtifactError::InvalidReference);
    }
    let history = match choice.unchosen {
        None if further.is_some() => FURTHER_BRANCH,
        None => 0,
        Some(crate::ModeHistory::ThisTurn) => 1,
        Some(crate::ModeHistory::ThisGame) => 2,
    };
    let branch = match &choice.branch {
        None | Some(crate::CastingBranch::Bargain | crate::CastingBranch::Madness) => 0,
        Some(crate::CastingBranch::Kicker) => 1,
        Some(crate::CastingBranch::Gift) => 2,
        Some(crate::CastingBranch::Teamwork) => 3,
        Some(crate::CastingBranch::TeamworkBoth) => 6,
        Some(crate::CastingBranch::AdditionalCost(_)) => 4,
        Some(crate::CastingBranch::KickerModes) => 7,
    };
    // A branch has one mode to choose, so it has no count condition.
    let branch = if choice.maximum_condition.is_some() {
        COUNT_CONDITION
    } else {
        branch
    };
    if choice.maximum >= OPPONENT_CHOICE {
        return Err(ArtifactError::InvalidReference);
    }
    let random = match choice.chooser {
        crate::ModeChooser::Controller => 0,
        crate::ModeChooser::Random => RANDOM_CHOICE,
        crate::ModeChooser::Opponent => OPPONENT_CHOICE,
    };
    encoder.u16(choice.maximum | random | branch << BRANCH_SHIFT | history << HISTORY_SHIFT);
    if let Some(further) = further {
        encoder.u16(further);
    }
    if let Some(crate::CastingBranch::AdditionalCost(cost)) = &choice.branch {
        encode_id(encoder, cost.mana_cost);
        encode_vec(encoder, &cost.additional_costs, additional_cost::encode)?;
    }
    if let Some(count) = &choice.maximum_condition {
        match count.test {
            crate::ModeCountTest::Chooser(program) => {
                encoder.u16(0);
                encode_id(encoder, program);
            }
            crate::ModeCountTest::SourceKicked => encoder.u16(1),
            crate::ModeCountTest::PaidTimes(limit) => {
                encoder.u16(3);
                encoder.u16(limit);
            }
            crate::ModeCountTest::Value { program, register } => {
                encoder.u16(2);
                encode_id(encoder, program);
                encoder.u16(register);
            }
        }
        encoder.u16(count.minimum);
        encoder.u16(count.otherwise);
    }
    let mut weights = choice.weights.iter();
    encode_vec(encoder, &choice.modes, |encoder, mode| {
        let weight = weights.next();
        encoder.u32(
            mode.ordinal
                | if mode.resolution_object_choice.is_some() {
                    RESOLUTION_OBJECT_CHOICE
                } else {
                    0
                }
                | if weight.is_some() { WEIGHTED } else { 0 }
                | if mode.continuous_programs.is_empty() {
                    0
                } else {
                    1 << 30
                }
                | if mode.token_definitions.is_empty() {
                    0
                } else {
                    1 << 31
                },
        );
        if let Some(weight) = weight {
            encoder.u16(*weight);
        }
        encode_vec(encoder, &mode.targets, encode_target)?;
        encode_id(encoder, mode.program);
        if !mode.continuous_programs.is_empty() {
            encode_ids(encoder, &mode.continuous_programs)?;
        }
        if !mode.token_definitions.is_empty() {
            encode_ids(encoder, &mode.token_definitions)?;
        }
        if let Some(choice) = mode.resolution_object_choice.as_deref() {
            encode_resolution_object_choice(encoder, Some(choice))?;
        }
        Ok(())
    })
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<ModeChoiceDefinition, ArtifactError> {
    let minimum = decoder.u16()?;
    let awaken = if minimum & (1 << 12) != 0 {
        Some(crate::AwakenDefinition {
            mana_cost: decode_id(decoder)?,
            amount: decoder.u16()?,
        })
    } else {
        None
    };
    let cleave = if minimum & (1 << 9) != 0 {
        Some(crate::CleaveDefinition {
            mana_cost: decode_id(decoder)?,
            mechanic: decode_id(decoder)?,
        })
    } else {
        None
    };
    let overload = if minimum & (1 << 14) != 0 {
        Some(decode_id(decoder)?)
    } else {
        None
    };
    let entwine = if minimum & (1 << 15) != 0 {
        Some(crate::EntwineDefinition {
            mana_cost: decode_id(decoder)?,
            additional_costs: decoder.vec(additional_cost::decode)?,
        })
    } else {
        None
    };
    let mut definition = ModeChoiceDefinition {
        chooser: crate::ModeChooser::Controller,
        branch: None,
        maximum_condition: None,
        unchosen: None,
        commander_both: minimum & (1 << 11) != 0,
        allow_repetition: minimum & (1 << 10) != 0,
        escalate: if minimum & (1 << 8) != 0 {
            Some(crate::EntwineDefinition {
                mana_cost: decode_id(decoder)?,
                additional_costs: decoder.vec(additional_cost::decode)?,
            })
        } else {
            None
        },
        weights: Vec::new(),
        spree_costs: if minimum & (1 << 13) != 0 {
            decode_ids(decoder)?
        } else {
            Vec::new()
        },
        awaken,
        cleave,
        overload,
        entwine,
        minimum: minimum
            & !((1 << 15)
                | (1 << 14)
                | (1 << 13)
                | (1 << 12)
                | (1 << 11)
                | (1 << 10)
                | (1 << 9)
                | (1 << 8)),
        maximum: decoder.u16()?,
        modes: Vec::new(),
    };
    let history = definition.maximum >> HISTORY_SHIFT;
    definition.unchosen = match history {
        0 | FURTHER_BRANCH => None,
        1 => Some(crate::ModeHistory::ThisTurn),
        2 => Some(crate::ModeHistory::ThisGame),
        _ => return Err(ArtifactError::InvalidReference),
    };
    definition.branch = match (definition.maximum >> BRANCH_SHIFT) & 0b111 {
        0 if history == FURTHER_BRANCH => match decoder.u16()? {
            BARGAIN => Some(crate::CastingBranch::Bargain),
            MADNESS => Some(crate::CastingBranch::Madness),
            _ => return Err(ArtifactError::InvalidReference),
        },
        _ if history == FURTHER_BRANCH => return Err(ArtifactError::InvalidReference),
        0 => None,
        COUNT_CONDITION => {
            let test = match decoder.u16()? {
                0 => crate::ModeCountTest::Chooser(decode_id(decoder)?),
                1 => crate::ModeCountTest::SourceKicked,
                3 => crate::ModeCountTest::PaidTimes(decoder.u16()?),
                2 => crate::ModeCountTest::Value {
                    program: decode_id(decoder)?,
                    register: decoder.u16()?,
                },
                _ => return Err(ArtifactError::InvalidReference),
            };
            definition.maximum_condition = Some(crate::ModeCountCondition {
                test,
                minimum: decoder.u16()?,
                otherwise: decoder.u16()?,
            });
            None
        }
        1 => Some(crate::CastingBranch::Kicker),
        2 => Some(crate::CastingBranch::Gift),
        3 => Some(crate::CastingBranch::Teamwork),
        6 => Some(crate::CastingBranch::TeamworkBoth),
        7 => Some(crate::CastingBranch::KickerModes),
        4 => Some(crate::CastingBranch::AdditionalCost(
            crate::EntwineDefinition {
                mana_cost: decode_id(decoder)?,
                additional_costs: decoder.vec(additional_cost::decode)?,
            },
        )),
        _ => return Err(ArtifactError::InvalidReference),
    };
    definition.chooser = match definition.maximum & (RANDOM_CHOICE | OPPONENT_CHOICE) {
        0 => crate::ModeChooser::Controller,
        RANDOM_CHOICE => crate::ModeChooser::Random,
        OPPONENT_CHOICE => crate::ModeChooser::Opponent,
        _ => return Err(ArtifactError::InvalidReference),
    };
    definition.maximum &= OPPONENT_CHOICE - 1;
    let mut weights = Vec::new();
    definition.modes = decoder.vec(|decoder| {
        let ordinal = decoder.u32()?;
        if ordinal & WEIGHTED != 0 {
            weights.push(decoder.u16()?);
        }
        let targets = decoder.vec(decode_target)?;
        let program = decode_id(decoder)?;
        let continuous_programs = if ordinal & (1 << 30) != 0 {
            decode_ids(decoder)?
        } else {
            Vec::new()
        };
        let token_definitions = if ordinal & (1 << 31) != 0 {
            decode_ids(decoder)?
        } else {
            Vec::new()
        };
        let resolution_object_choice = if ordinal & RESOLUTION_OBJECT_CHOICE != 0 {
            Some(Box::new(
                decode_resolution_object_choice(decoder)?.ok_or(ArtifactError::InvalidReference)?,
            ))
        } else {
            None
        };
        Ok(ModeDefinition {
            continuous_programs,
            token_definitions,
            ordinal: ordinal & !((1 << 31) | (1 << 30) | RESOLUTION_OBJECT_CHOICE | WEIGHTED),
            targets,
            resolution_object_choice,
            program,
        })
    })?;
    if !weights.is_empty() && weights.len() != definition.modes.len() {
        return Err(ArtifactError::InvalidReference);
    }
    definition.weights = weights;
    Ok(definition)
}

#[cfg(test)]
#[path = "catalog_mode_choice_tests.rs"]
mod tests;
