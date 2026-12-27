use std::fmt::Write as _;
// Render public voting by decoding its typed domain, selector and outcome.
use super::decode::ProgramDecoder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{
    ActionKind, Operation, ProposalKind, RegionKind, Register, SelectorKind, VOTE_OBJECTS_CAPTURE,
    VOTE_OPTIONS_CAPTURE, VoteDomain,
};
fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("ordered public vote")
}
pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    ProgramDecoder::new(program)?;
    let index = program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ConductVote,
                    ..
                }
            )
        })
        .ok_or_else(invalid)?;
    let Operation::ApplyAction {
        inputs,
        continuation_slot: Some(_),
        ..
    } = &program.operations[index]
    else {
        return Err(invalid());
    };
    let [player, objects, domain_reg] = inputs.as_slice() else {
        return Err(invalid());
    };
    let (literal, prefix) = program.operations[..index]
        .split_last()
        .ok_or_else(invalid)?;
    let Operation::ConstVoteDomain { out, value: domain } = literal else {
        return Err(invalid());
    };
    if out != domain_reg {
        return Err(invalid());
    }
    let tail = &program.operations[index + 1..];
    let mut text = String::from("Will of the council — ");
    text.push_str(if ability.trigger.is_some() {
        "When this creature enters, starting with you, each player votes for "
    } else {
        "Starting with you, each player votes for "
    });
    match domain {
        VoteDomain::Objects => {
            text.push_str(&subject(prefix, *player, *objects)?);
            let [
                Operation::LoadCapture {
                    out: winners,
                    capture_tag: VOTE_OBJECTS_CAPTURE,
                },
                Operation::ResolveRegion {
                    out: region,
                    kind,
                    owner,
                },
                Operation::ForEach {
                    collection,
                    item,
                    operations,
                    ..
                },
                Operation::Return,
            ] = tail
            else {
                return Err(invalid());
            };
            let [
                Operation::AsTarget { out: target, input },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: movement,
                },
            ] = operations.as_slice()
            else {
                return Err(invalid());
            };
            if collection != winners
                || item != input
                || movement.as_slice() != [*target, *region, *player]
            {
                return Err(invalid());
            }
            match (kind, owner) {
                (RegionKind::Exile, None) => text
                    .push_str(". Exile each permanent with the most votes or tied for most votes."),
                (RegionKind::Hand, Some(owner)) if owner == player => text.push_str(
                    ". Return each card with the most votes or tied for most votes to your hand.",
                ),
                (
                    RegionKind::Hand
                    | RegionKind::Library
                    | RegionKind::Graveyard
                    | RegionKind::Battlefield
                    | RegionKind::Stack
                    | RegionKind::Command
                    | RegionKind::Ante
                    | RegionKind::Exile,
                    Some(_) | None,
                ) => return Err(invalid()),
            }
        }
        VoteDomain::Colors(mask) => {
            if !matches!(prefix, [Operation::AsObjectSet { .. }])
                || !matches!(
                    tail,
                    [
                        Operation::Capture { capture_tag: 0, .. },
                        Operation::ConstDuration {
                            value: vizier_rules::DurationKind::Permanent,
                            ..
                        },
                        Operation::ApplyAction {
                            kind: ActionKind::CreateContinuousEffect,
                            ..
                        },
                        Operation::Return
                    ]
                )
            {
                return Err(invalid());
            }
            let colors = ["white", "blue", "black", "red", "green"]
                .into_iter()
                .enumerate()
                .filter_map(|(index, color)| (mask & (1 << index) != 0).then_some(color.to_owned()))
                .collect::<Vec<_>>();
            text.push_str(&list(&colors));
            text.push_str(". This creature gains protection from each color with the most votes or tied for most votes.");
        }
        VoteDomain::Named(names) => {
            if names.len() != 2 || !matches!(prefix, [Operation::AsObjectSet { .. }]) {
                return Err(invalid());
            }
            let [
                Operation::LoadCapture {
                    out: winners,
                    capture_tag: VOTE_OPTIONS_CAPTURE,
                },
                Operation::ConstInt { out: one, value: 1 },
                Operation::CompareInt {
                    out: condition,
                    left,
                    right,
                    comparison: vizier_rules::IntegerComparison::Equal,
                },
                Operation::If {
                    condition: tested,
                    then_operations,
                    else_operations,
                },
                Operation::Return,
            ] = tail
            else {
                return Err(invalid());
            };
            if winners != left || one != right || condition != tested {
                return Err(invalid());
            }
            let _ = write!(
                text,
                "{} or {}. If {} gets more votes, {} If {} gets more votes or the vote is tied, {}",
                names[0],
                names[1],
                names[0],
                branch(then_operations, *player)?,
                names[1],
                branch(else_operations, *player)?
            );
        }
        VoteDomain::SecretObjects { .. }
        | VoteDomain::Chosen { .. }
        | VoteDomain::Secret { .. }
        | VoteDomain::Number { .. }
        | VoteDomain::Players { .. } => {
            return Err(invalid());
        }
    }
    Ok(vec![RulesTextToken::Text(text)])
}
fn subject(
    prefix: &[Operation],
    player: Register,
    selected: Register,
) -> Result<String, RulesTextErrorKind> {
    let [
        Operation::ResolveRegion {
            out: region,
            kind,
            owner,
        },
        Operation::Select {
            out: initial,
            selector: SelectorKind::ObjectsInRegion,
            inputs,
            ..
        },
        rest @ ..,
    ] = prefix
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [*region] {
        return Err(invalid());
    }
    let mut objects = *initial;
    let mut types = 0;
    let mut excluded = 0;
    let mut not_controlled = false;
    let mut rest = rest;
    while !rest.is_empty() {
        if let [
            Operation::ConstInt {
                out: value,
                value: mask,
            },
            Operation::Select {
                out,
                selector,
                inputs,
                ..
            },
            tail @ ..,
        ] = rest
        {
            if inputs.as_slice() != [objects, *value] {
                return Err(invalid());
            }
            match selector {
                SelectorKind::ObjectsInSetByCardType if types == 0 => types = *mask,
                SelectorKind::ObjectsInSetWithoutCardType if excluded == 0 => excluded = *mask,
                _ => return Err(invalid()),
            }
            objects = *out;
            rest = tail;
        } else if let [
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetNotControlledByPlayer,
                inputs,
                ..
            },
        ] = rest
        {
            if inputs.as_slice() != [objects, player] {
                return Err(invalid());
            }
            objects = *out;
            not_controlled = true;
            rest = &[];
        } else {
            return Err(invalid());
        }
    }
    if objects != selected {
        return Err(invalid());
    }
    let names = [
        "artifact",
        "creature",
        "enchantment",
        "land",
        "planeswalker",
    ];
    let mut text = if types == 0 {
        "permanent".to_owned()
    } else {
        list(
            &names
                .iter()
                .enumerate()
                .filter_map(|(index, name)| {
                    (types & (1 << index) != 0).then_some((*name).to_owned())
                })
                .collect::<Vec<_>>(),
        )
    };
    if excluded != 0 {
        let index = names
            .iter()
            .enumerate()
            .find(|(index, _)| excluded == 1 << index)
            .map(|(index, _)| index)
            .ok_or_else(invalid)?;
        text = format!("non{} {text}", names[index]);
    }
    if *kind == RegionKind::Graveyard && *owner == Some(player) {
        text.push_str(" card in your graveyard");
    } else if *kind != RegionKind::Battlefield || owner.is_some() {
        return Err(invalid());
    }
    if not_controlled {
        text.push_str(" you don't control");
    }
    Ok(format!(
        "{} {text}",
        if text.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        }
    ))
}
fn list(values: &[String]) -> String {
    match values {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} or {two}"),
        [initial @ .., last] => format!("{}, or {last}", initial.join(", ")),
    }
}
fn branch(operations: &[Operation], player: Register) -> Result<String, RulesTextErrorKind> {
    match operations {
        [
            Operation::ApplyAction {
                kind: ActionKind::GrantExtraTurn,
                inputs,
                ..
            },
        ] if inputs.as_slice() == [player] => Ok("take an extra turn after this one.".to_owned()),
        [
            Operation::ConstInt { out, value },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs,
            },
        ] if *value > 0 && inputs.as_slice() == [player, *out] => {
            let count = super::vocabulary::cardinal_word(*value)
                .map_or_else(|| value.to_string(), str::to_owned);
            Ok(format!(
                "draw {count} card{}.",
                if *value == 1 { "" } else { "s" }
            ))
        }
        _ => Err(invalid()),
    }
}
