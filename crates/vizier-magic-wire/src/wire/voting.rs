//! Typed public ballot progress in authoritative checkpoints.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    WireError, WireErrorKind, decode_color, decode_object_id, decode_player, decode_reference,
    encode_color, encode_object_id, encode_player, encode_reference, required,
};
use crate::state::VotingBallots as Voting;
use crate::state::{ObjectReference, VoteChoice, VotingInstruction};
use vizier_protocol::vizier::mtg::private::v2 as proto;
use vizier_rules::{SecretVoters, VoteDomain};
fn invalid() -> WireError {
    WireError::new(WireErrorKind::InvalidEnum, "vote")
}
pub(super) fn encode_domain(domain: &VoteDomain) -> proto::VoteDomain {
    use proto::vote_domain::Kind;
    proto::VoteDomain {
        kind: Some(match domain {
            VoteDomain::Objects => Kind::Objects(true),
            VoteDomain::SecretObjects { up_to_one } => Kind::SecretObjects(proto::SecretObjects {
                up_to_one: *up_to_one,
            }),
            VoteDomain::Colors(mask) => Kind::Colors(u32::from(*mask)),
            VoteDomain::Named(names) => Kind::Named(proto::VoteNames {
                names: names.clone(),
            }),
            VoteDomain::Secret {
                names,
                opponents_only,
            } => Kind::Secret(proto::SecretVoteNames {
                names: names.clone(),
                opponents_only: *opponents_only,
            }),
            VoteDomain::Number {
                lowest,
                highest,
                voters,
            } => Kind::Number(proto::SecretNumbers {
                lowest: u32::from(*lowest),
                highest: u32::from(*highest),
                opponents_only: *voters == SecretVoters::Opponents,
                target_and_controller: *voters == SecretVoters::ControllerAndTarget,
            }),
            VoteDomain::Chosen {
                voters,
                own_and_other,
            } => Kind::Chosen(proto::ChosenObjects {
                opponents_only: *voters == SecretVoters::Opponents,
                target_and_controller: *voters == SecretVoters::ControllerAndTarget,
                own_and_other: *own_and_other,
            }),
            VoteDomain::Players { others_only } => Kind::Players(proto::SecretPlayers {
                others_only: *others_only,
            }),
        }),
    }
}
fn decode_voters(opponents: bool, pair: bool) -> Result<SecretVoters, WireError> {
    match (opponents, pair) {
        (false, false) => Ok(SecretVoters::Everyone),
        (true, false) => Ok(SecretVoters::Opponents),
        (false, true) => Ok(SecretVoters::ControllerAndTarget),
        (true, true) => Err(invalid()),
    }
}
pub(super) fn decode_domain(domain: proto::VoteDomain) -> Result<VoteDomain, WireError> {
    use proto::vote_domain::Kind;
    let domain = match required(domain.kind, "vote.domain")? {
        Kind::Objects(true) => VoteDomain::Objects,
        Kind::Objects(false) => return Err(invalid()),
        Kind::SecretObjects(objects) => VoteDomain::SecretObjects {
            up_to_one: objects.up_to_one,
        },
        Kind::Colors(mask) => VoteDomain::Colors(u8::try_from(mask).map_err(|_| invalid())?),
        Kind::Named(names) => VoteDomain::Named(names.names),
        Kind::Secret(secret) => VoteDomain::Secret {
            names: secret.names,
            opponents_only: secret.opponents_only,
        },
        Kind::Number(numbers) => VoteDomain::Number {
            lowest: u8::try_from(numbers.lowest).map_err(|_| invalid())?,
            highest: u8::try_from(numbers.highest).map_err(|_| invalid())?,
            voters: decode_voters(numbers.opponents_only, numbers.target_and_controller)?,
        },
        Kind::Chosen(chosen) => VoteDomain::Chosen {
            voters: decode_voters(chosen.opponents_only, chosen.target_and_controller)?,
            own_and_other: chosen.own_and_other,
        },
        Kind::Players(players) => VoteDomain::Players {
            others_only: players.others_only,
        },
    };
    if !domain.is_valid() {
        return Err(invalid());
    }
    Ok(domain)
}
fn encode_choice(choice: &VoteChoice) -> proto::VoteChoice {
    use proto::vote_choice::Kind;
    proto::VoteChoice {
        kind: Some(match choice {
            VoteChoice::Object(ObjectReference::Live(object)) => {
                Kind::Object(encode_object_id(*object))
            }
            VoteChoice::Object(ObjectReference::LastKnown(snapshot)) => {
                Kind::HistoricalObject(vizier_protocol::vizier::mtg::v2::LastKnownId {
                    value: snapshot.index(),
                })
            }
            VoteChoice::Color(color) => Kind::Color(encode_color(*color)),
            VoteChoice::Option(index) => Kind::Option(u32::from(*index)),
            VoteChoice::Abstain => Kind::Abstain(true),
            VoteChoice::Hidden => Kind::Hidden(true),
        }),
    }
}
fn decode_choice(choice: proto::VoteChoice) -> Result<VoteChoice, WireError> {
    use proto::vote_choice::Kind;
    Ok(match required(choice.kind, "vote.choice")? {
        Kind::Object(object) => {
            VoteChoice::Object(ObjectReference::Live(decode_object_id(object)?))
        }
        Kind::HistoricalObject(snapshot) => VoteChoice::Object(ObjectReference::LastKnown(
            crate::state::LastKnownId::from_index(snapshot.value),
        )),
        Kind::Color(color) => VoteChoice::Color(decode_color(color)?),
        Kind::Abstain(true) => VoteChoice::Abstain,
        Kind::Abstain(false) | Kind::Hidden(false) => return Err(invalid()),
        Kind::Hidden(true) => VoteChoice::Hidden,
        Kind::Option(index) => VoteChoice::Option(
            u16::try_from(index)
                .ok()
                .filter(|index| *index < 63)
                .ok_or_else(invalid)?,
        ),
    })
}
pub(super) fn encode(request: &VotingInstruction) -> proto::EvaluationVote {
    proto::EvaluationVote {
        controller: Some(encode_player(request.controller)),
        domain: Some(encode_domain(&request.domain)),
        objects: Some(proto::EvaluationObjects {
            values: request.objects.iter().map(encode_reference).collect(),
        }),
        historical_objects: request
            .historical_objects
            .iter()
            .map(encode_reference)
            .collect(),
        optional_ballots: request.optional_ballots.clone(),
        partner: request.partner.map(encode_player),
        ballots: request.ballots.as_ref().map(|ballots| proto::VoteBallots {
            values: ballots
                .ballots()
                .map(|(voter, answer)| proto::VoteBallot {
                    voter: Some(encode_player(*voter)),
                    answer: answer.map(encode_choice),
                })
                .collect(),
        }),
    }
}
pub(super) fn decode(request: proto::EvaluationVote) -> Result<VotingInstruction, WireError> {
    super::evaluation::bounded_items(request.historical_objects.len())?;
    super::evaluation::bounded_items(request.optional_ballots.len())?;
    // Strictly ascending, so a schedule has one encoding.
    if !request
        .optional_ballots
        .windows(2)
        .all(|pair| pair[0] < pair[1])
    {
        return Err(invalid());
    }
    let mut result = VotingInstruction {
        controller: decode_player(required(request.controller, "vote.controller")?),
        domain: decode_domain(required(request.domain, "vote.domain")?)?,
        objects: required(request.objects, "vote.objects")?
            .values
            .into_iter()
            .map(decode_reference)
            .collect::<Result<_, _>>()?,
        historical_objects: request
            .historical_objects
            .into_iter()
            .map(decode_reference)
            .collect::<Result<_, _>>()?,
        optional_ballots: request.optional_ballots,
        partner: request.partner.map(decode_player),
        ballots: None,
    };
    if let Some(ballots) = request.ballots {
        super::evaluation::bounded_items(ballots.values.len())?;
        let mut voters = Vec::new();
        let mut answers = Vec::new();
        for ballot in ballots.values {
            voters.push(decode_player(required(ballot.voter, "vote.voter")?));
            answers.push(ballot.answer.map(decode_choice).transpose()?);
        }
        result.ballots = Some(
            Voting::from_parts(voters, result.alternatives().ok_or_else(invalid)?, answers)
                .map_err(|_| invalid())?,
        );
    }
    Ok(result)
}
