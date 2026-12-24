//! Chooser-bound discard placement continuation.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, SemanticDiscardPlacementOrigin, SemanticPendingDiscardPlacement,
    SemanticPendingSubject, SemanticPriorDiscardPlacement,
};

use super::object_group::{decode_prior as decode_group, encode_prior as encode_group};
use super::{
    WireError, WireErrorKind, Wired, encode_pending_subject, invalid, nonzero, proto,
    semantic_pending_subject,
};

fn validate_subject(subject: SemanticPendingSubject, random_count: u32) -> Wired<()> {
    use SemanticPendingSubject as Subject;
    match subject {
        Subject::ResolutionSpell(_) => Ok(()),
        // A simultaneous discard can resolve on an ability. Random placement
        // still requires the spell that supplied the random witness.
        Subject::ResolutionAbility(_) if random_count == 0 => Ok(()),
        Subject::ResolutionAbility(_)
        | Subject::Cast(_)
        | Subject::CastBack(_)
        | Subject::CastFace { .. }
        | Subject::RetainedResolutionAbility(_)
        | Subject::SpecialAction(_)
        | Subject::ActivatedAbility { .. }
        | Subject::CombatDeclaration
        | Subject::ReturnEntry(_)
        | Subject::TurnBoundary => Err(invalid("graph.pending_discard_placement.subject")),
    }
}

fn validate(
    cards: &[u64],
    prior: usize,
    random_count: u32,
    origin: SemanticDiscardPlacementOrigin,
) -> Wired<()> {
    if cards.is_empty() || cards.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_discard_placement.cards",
        ));
    }
    if prior > 64
        || (origin == SemanticDiscardPlacementOrigin::Legacy
            && ((random_count == 0 && prior == 0) || (random_count > 0 && prior != 0)))
        || (origin != SemanticDiscardPlacementOrigin::Legacy && (random_count != 0 || prior != 0))
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.pending_discard_placement.prior",
        ));
    }
    if random_count > 0
        && usize::try_from(random_count)
            .ok()
            .is_none_or(|count| count < cards.len())
    {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_discard_placement.random_count",
        ));
    }
    if origin == SemanticDiscardPlacementOrigin::DrawObservation && cards.len() != 1 {
        return Err(invalid("graph.pending_discard_placement.cards"));
    }
    let mut unique = BTreeSet::new();
    for card in cards {
        nonzero(*card, "graph.pending_discard_placement.cards")?;
        if !unique.insert(*card) {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "graph.pending_discard_placement.cards",
            ));
        }
    }
    Ok(())
}

pub(super) fn encode(
    value: &SemanticPendingDiscardPlacement,
) -> Wired<proto::PendingDiscardPlacement> {
    validate_subject(value.subject, value.random_count)?;
    let (subject, subject_kind, _) = encode_pending_subject(value.subject);
    nonzero(value.source.0, "graph.pending_discard_placement.source")?;
    let cards = value
        .cards
        .iter()
        .map(|handle| handle.0)
        .collect::<Vec<_>>();
    validate(&cards, value.prior.len(), value.random_count, value.origin)?;
    check_prior_placements(
        value.origin,
        value.random_count,
        value.prior_placements.len(),
    )?;
    Ok(proto::PendingDiscardPlacement {
        subject,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        source: value.source.0,
        cards,
        prior: value.prior.iter().map(encode_group).collect(),
        prior_placements: encode_prior(&value.prior_placements)?,
        random_count: value.random_count,
        evaluation_origin: match value.origin {
            SemanticDiscardPlacementOrigin::Legacy => 0,
            SemanticDiscardPlacementOrigin::EvaluatedDiscard => 1,
            SemanticDiscardPlacementOrigin::DrawObservation => 2,
        },
    })
}

pub(super) fn decode(
    value: proto::PendingDiscardPlacement,
) -> Wired<SemanticPendingDiscardPlacement> {
    let subject = semantic_pending_subject(
        value.subject,
        value.subject_kind,
        None,
        "graph.pending_discard_placement.subject",
    )?;
    let origin = match value.evaluation_origin {
        0 => SemanticDiscardPlacementOrigin::Legacy,
        1 => SemanticDiscardPlacementOrigin::EvaluatedDiscard,
        2 => SemanticDiscardPlacementOrigin::DrawObservation,
        _ => return Err(invalid("graph.pending_discard_placement.evaluation_origin")),
    };
    validate_subject(subject, value.random_count)?;
    nonzero(value.source, "graph.pending_discard_placement.source")?;
    validate(&value.cards, value.prior.len(), value.random_count, origin)?;
    check_prior_placements(origin, value.random_count, value.prior_placements.len())?;
    Ok(SemanticPendingDiscardPlacement {
        subject,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        source: AnalysisHandle(value.source),
        cards: value.cards.into_iter().map(AnalysisHandle).collect(),
        prior: value
            .prior
            .into_iter()
            .map(|prior| decode_group(prior, "graph.pending_discard_placement.prior"))
            .collect::<Wired<_>>()?,
        prior_placements: decode_prior(value.prior_placements)?,
        random_count: value.random_count,
        origin,
    })
}

fn check_prior_placements(
    origin: SemanticDiscardPlacementOrigin,
    random_count: u32,
    count: usize,
) -> Wired<()> {
    if count > 64
        || (count != 0 && (origin != SemanticDiscardPlacementOrigin::Legacy || random_count != 0))
    {
        return Err(invalid("graph.pending_discard_placement.prior_placements"));
    }
    Ok(())
}

pub(super) fn encode_prior(
    values: &[SemanticPriorDiscardPlacement],
) -> Wired<Vec<proto::PriorDiscardPlacement>> {
    if values.len() > 64 {
        return Err(invalid("graph.prior_discard_placements"));
    }
    values
        .iter()
        .map(|prior| {
            let message = proto::PriorDiscardPlacement {
                decision_player: prior.decision_player.0,
                source: prior.source.0,
                cards: prior.cards.iter().map(|card| card.0).collect(),
                library_top: prior.library_top.iter().map(|card| card.0).collect(),
            };
            validate_prior(&message)?;
            Ok(message)
        })
        .collect()
}

pub(super) fn decode_prior(
    values: Vec<proto::PriorDiscardPlacement>,
) -> Wired<Vec<SemanticPriorDiscardPlacement>> {
    if values.len() > 64 {
        return Err(invalid("graph.prior_discard_placements"));
    }
    values
        .into_iter()
        .map(|prior| {
            validate_prior(&prior)?;
            Ok(SemanticPriorDiscardPlacement {
                decision_player: PlayerId(prior.decision_player),
                source: AnalysisHandle(prior.source),
                cards: prior.cards.into_iter().map(AnalysisHandle).collect(),
                library_top: prior.library_top.into_iter().map(AnalysisHandle).collect(),
            })
        })
        .collect()
}

fn validate_prior(prior: &proto::PriorDiscardPlacement) -> Wired<()> {
    let field = "graph.prior_discard_placements";
    nonzero(u64::from(prior.decision_player), field)?;
    nonzero(prior.source, field)?;
    if prior.cards.is_empty() || prior.cards.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(invalid(field));
    }
    let cards = prior.cards.iter().copied().collect::<BTreeSet<_>>();
    let top = prior.library_top.iter().copied().collect::<BTreeSet<_>>();
    if cards.len() != prior.cards.len()
        || cards.contains(&0)
        || top.len() != prior.library_top.len()
        || !top.is_subset(&cards)
    {
        return Err(invalid(field));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_placements_preserve_order_and_reject_malformed_wire() {
        let value = SemanticPriorDiscardPlacement {
            decision_player: PlayerId(1),
            source: AnalysisHandle(9),
            cards: vec![AnalysisHandle(3), AnalysisHandle(1), AnalysisHandle(2)],
            library_top: vec![AnalysisHandle(2), AnalysisHandle(3)],
        };
        let encoded = encode_prior(std::slice::from_ref(&value)).unwrap();
        assert_eq!(
            decode_prior(encoded.clone()).unwrap().as_slice(),
            std::slice::from_ref(&value)
        );
        let invalid: [fn(&mut proto::PriorDiscardPlacement); 7] = [
            |p| p.decision_player = 0,
            |p| p.source = 0,
            |p| p.cards.clear(),
            |p| p.cards.push(0),
            |p| p.cards.push(p.cards[0]),
            |p| p.library_top.push(99),
            |p| p.library_top.push(p.library_top[0]),
        ];
        for mutate in invalid {
            let mut malformed = encoded.clone();
            mutate(&mut malformed[0]);
            assert!(decode_prior(malformed).is_err());
        }
        assert!(encode_prior(&vec![value; 65]).is_err());
        assert!(decode_prior(vec![encoded[0].clone(); 65]).is_err());
    }
}
