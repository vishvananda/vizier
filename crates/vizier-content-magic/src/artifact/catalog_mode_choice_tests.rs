//! Every shape of a mode choice survives a pack, and no two share their bytes.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::*;
use crate::{
    CastingBranch, CostExprId, ModeChooser, ModeCountCondition, ModeCountTest, ModeHistory,
};

fn choice() -> ModeChoiceDefinition {
    ModeChoiceDefinition {
        chooser: ModeChooser::Controller,
        branch: None,
        unchosen: None,
        commander_both: false,
        maximum_condition: None,
        allow_repetition: false,
        weights: Vec::new(),
        spree_costs: Vec::new(),
        cleave: None,
        awaken: None,
        overload: None,
        entwine: None,
        escalate: None,
        minimum: 1,
        maximum: 1,
        modes: Vec::new(),
    }
}

/// The branch after this one. A new branch gets its place here.
fn next(branch: Option<&CastingBranch>) -> Option<CastingBranch> {
    match branch {
        None => Some(CastingBranch::Kicker),
        Some(CastingBranch::Kicker) => Some(CastingBranch::Gift),
        Some(CastingBranch::Gift) => Some(CastingBranch::Teamwork),
        Some(CastingBranch::Teamwork) => Some(CastingBranch::TeamworkBoth),
        Some(CastingBranch::TeamworkBoth) => Some(CastingBranch::KickerModes),
        Some(CastingBranch::KickerModes) => Some(CastingBranch::Bargain),
        Some(CastingBranch::Bargain) => {
            Some(CastingBranch::AdditionalCost(crate::EntwineDefinition {
                mana_cost: CostExprId::from_index(3),
                additional_costs: Vec::new(),
            }))
        }
        Some(CastingBranch::AdditionalCost(_)) => None,
    }
}

fn bytes(choice: &ModeChoiceDefinition) -> Vec<u8> {
    let mut encoder = Encoder::default();
    encode(&mut encoder, choice).unwrap();
    encoder.finish()
}

fn read(bytes: &[u8]) -> Result<ModeChoiceDefinition, ArtifactError> {
    let mut decoder = Decoder::new(bytes)?;
    let choice = decode(&mut decoder)?;
    decoder.finish()?;
    Ok(choice)
}

#[test]
fn every_branch_and_history_survives_a_pack() {
    let mut shapes = vec![choice()];
    let mut branch = next(None);
    while let Some(current) = branch {
        branch = next(Some(&current));
        shapes.push(ModeChoiceDefinition {
            branch: Some(current),
            ..choice()
        });
    }
    assert_eq!(shapes.len(), 8);
    for unchosen in [ModeHistory::ThisTurn, ModeHistory::ThisGame] {
        shapes.push(ModeChoiceDefinition {
            unchosen: Some(unchosen),
            ..choice()
        });
    }
    for chooser in [ModeChooser::Random, ModeChooser::Opponent] {
        shapes.push(ModeChoiceDefinition {
            chooser,
            ..choice()
        });
    }
    shapes.push(ModeChoiceDefinition {
        maximum_condition: Some(ModeCountCondition {
            test: ModeCountTest::SourceKicked,
            minimum: 1,
            otherwise: 1,
        }),
        ..choice()
    });
    let mut seen = std::collections::BTreeSet::new();
    for shape in shapes {
        let bytes = bytes(&shape);
        assert_eq!(read(&bytes).unwrap(), shape);
        assert!(seen.insert(bytes), "{shape:?} shares its bytes");
    }
}

#[test]
fn a_further_branch_has_one_form() {
    let bargain = ModeChoiceDefinition {
        branch: Some(CastingBranch::Bargain),
        ..choice()
    };
    let bytes = bytes(&bargain);
    // The word after the minimum and the maximum names the branch.
    for tag in [0, 1, 7, 9] {
        let mut changed = bytes.clone();
        changed[4] = tag;
        assert_eq!(read(&changed), Err(ArtifactError::InvalidReference));
    }
    // The three branch bits must be empty beside a further branch.
    let mut both = bytes;
    both[3] |= 1 << 3;
    assert_eq!(read(&both), Err(ArtifactError::InvalidReference));
    let history = ModeChoiceDefinition {
        unchosen: Some(ModeHistory::ThisTurn),
        ..bargain
    };
    let mut encoder = Encoder::default();
    assert_eq!(
        encode(&mut encoder, &history),
        Err(ArtifactError::InvalidReference)
    );
}
