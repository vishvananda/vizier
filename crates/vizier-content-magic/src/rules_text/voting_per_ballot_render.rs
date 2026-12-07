//! Decode per-vote numeric payoffs from their complete typed instruction shape.
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, ProposalKind, Register, VoteDomain};

#[path = "voting_spell_render.rs"]
mod spells;

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("per-ballot voting payoff")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if let Some(result) = spells::render(catalog, face, ability, program) {
        return result;
    }
    let [
        Operation::AsTarget {
            out: target,
            input: source,
        },
        Operation::AsObjectSet {
            out: objects,
            input: object_source,
        },
        Operation::ConstVoteDomain {
            out: domain,
            value: VoteDomain::Named(names),
        },
        Operation::ApplyAction {
            kind: ActionKind::ConductVote,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        Operation::LoadCapture {
            out: first_count,
            capture_tag: vizier_rules::VOTE_FIRST_COUNT_CAPTURE,
        },
        rest @ ..,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [player, vote_objects, vote_domain] = inputs.as_slice() else {
        return Err(invalid());
    };
    if source != object_source
        || objects != vote_objects
        || domain != vote_domain
        || names.len() != 2
    {
        return Err(invalid());
    }
    let second_index = rest
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::LoadCapture {
                    capture_tag: vizier_rules::VOTE_SECOND_COUNT_CAPTURE,
                    ..
                }
            )
        })
        .ok_or_else(invalid)?;
    let (first, tail) = rest.split_at(second_index);
    let [
        Operation::LoadCapture {
            out: second_count, ..
        },
        tail @ ..,
        Operation::Return,
    ] = tail
    else {
        return Err(invalid());
    };
    let mut output = TokenBuilder::default();
    output.text("Council's dilemma — ");
    output.text(if ability.trigger.is_some() {
        "When this creature enters, starting with you, each player votes for "
    } else {
        "Starting with you, each player votes for "
    });
    output.text(format!("{} or {}. ", names[0], names[1]));
    payoff(&mut output, first, *first_count, (*target, *player), None)?;
    output.text(format!(" for each {} vote", names[0]));
    let creates_token = matches!(
        tail.last(),
        Some(Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            ..
        })
    );
    output.text(if creates_token { " and " } else { ". " });
    let token = if creates_token {
        let [id] = ability.token_definitions.as_slice() else {
            return Err(invalid());
        };
        Some((catalog, face, catalog.token(*id).ok_or_else(invalid)?))
    } else {
        None
    };
    payoff(&mut output, tail, *second_count, (*target, *player), token)?;
    output.text(format!(" for each {} vote.", names[1]));
    Ok(output.finish())
}

type TokenContext<'a> = (
    &'a DefinitionCatalog,
    AbilitySource<'a>,
    &'a crate::TokenDefinition,
);

fn payoff(
    output: &mut TokenBuilder,
    operations: &[Operation],
    votes: Register,
    (source, player): (Register, Register),
    token: Option<TokenContext<'_>>,
) -> Result<(), RulesTextErrorKind> {
    let [Operation::ConstInt { out: amount, value }, rest @ ..] = operations else {
        return Err(invalid());
    };
    if *value <= 0 {
        return Err(invalid());
    }
    let (counter, rest) = if let [Operation::ConstInt { out, value }, rest @ ..] = rest {
        (
            Some((
                *out,
                CounterKind::from_runtime_tag(*value).ok_or_else(invalid)?,
            )),
            rest,
        )
    } else {
        (None, rest)
    };
    let [
        Operation::CheckedMultiply {
            out: scaled,
            left,
            right,
        },
        Operation::ProposeEvent { kind, inputs },
    ] = rest
    else {
        return Err(invalid());
    };
    if left != amount || *right != votes {
        return Err(invalid());
    }
    match (kind, counter, token) {
        (ProposalKind::CounterChange, Some((kind, counter)), None)
            if inputs.as_slice() == [source, kind, *scaled] =>
        {
            let count = if *value == 1 {
                "a".to_owned()
            } else {
                super::vocabulary::cardinal_word(*value)
                    .map_or_else(|| value.to_string(), str::to_owned)
            };
            output.text(format!("Put {count} "));
            output.token(RulesTextToken::Counter(counter));
            output.text(if *value == 1 {
                " on this creature"
            } else {
                "s on this creature"
            });
        }
        (ProposalKind::LifeChange, None, None) if inputs.as_slice() == [player, *scaled] => {
            output.text(format!("You gain {value} life"));
        }
        (ProposalKind::CreateToken, None, Some((catalog, face, token)))
            if inputs.len() == 3 && inputs[1..] == [player, *scaled] =>
        {
            super::misc_render::append_token_creation(
                output,
                catalog,
                face,
                super::misc_render::TokenQuantity::Fixed(*value),
                token,
                false,
                false,
            )?;
        }
        _ => return Err(invalid()),
    }
    Ok(())
}
