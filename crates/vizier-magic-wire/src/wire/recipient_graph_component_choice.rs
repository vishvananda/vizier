//! Wire boundary for a chooser-only outside-card continuation.

#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, CardPack, SemanticComponentChoiceOrigin, SemanticEffectHandle,
    SemanticPendingComponentChoice, SemanticValueChoiceSubject,
};

use super::{WireError, WireErrorKind, Wired, nonzero, proto};

pub(super) fn encode(value: &SemanticPendingComponentChoice) -> proto::PendingComponentChoice {
    let (effect, learn_spell, learn_ability, evaluated_draw) = match value.origin {
        SemanticComponentChoiceOrigin::OutsideGame(effect) => (effect.0, None, None, None),
        SemanticComponentChoiceOrigin::Learn(SemanticValueChoiceSubject::Spell(handle)) => {
            (0, Some(handle.0), None, None)
        }
        SemanticComponentChoiceOrigin::Learn(SemanticValueChoiceSubject::Ability(handle)) => {
            (0, None, Some(handle.0), None)
        }
        SemanticComponentChoiceOrigin::EvaluatedDraw {
            effect,
            object,
            remaining_draws,
        } => (
            effect.0,
            None,
            None,
            Some(proto::EvaluatedComponentDraw {
                object: object.0,
                remaining_draws,
            }),
        ),
    };
    proto::PendingComponentChoice {
        effect,
        learn_spell,
        learn_ability,
        evaluated_draw,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        candidates: value.candidates.iter().map(|card| card.index()).collect(),
        requires_enclosing_game: value.requires_enclosing_game,
    }
}

pub(super) fn decode(
    value: proto::PendingComponentChoice,
    pack: &CardPack,
) -> Wired<SemanticPendingComponentChoice> {
    if value.candidates.is_empty()
        || value.candidates.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "graph.pending_component_choice.candidates",
        ));
    }
    let candidates = value
        .candidates
        .into_iter()
        .map(|index| {
            let card = CardDefId::from_index(index);
            pack.catalog().card(card).map(|_| card).ok_or_else(|| {
                WireError::new(
                    WireErrorKind::InvalidContentReference,
                    "graph.pending_component_choice.candidates",
                )
            })
        })
        .collect::<Wired<Vec<_>>>()?;
    if !candidates.is_sorted() {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.pending_component_choice.candidates",
        ));
    }
    let invalid = || {
        WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.pending_component_choice.origin",
        )
    };
    let origin = match (
        value.effect,
        value.learn_spell,
        value.learn_ability,
        value.evaluated_draw,
    ) {
        (0, Some(handle), None, None) => SemanticComponentChoiceOrigin::Learn(
            SemanticValueChoiceSubject::Spell(AnalysisHandle(nonzero(handle, "learn.spell")?)),
        ),
        (0, None, Some(handle), None) => SemanticComponentChoiceOrigin::Learn(
            SemanticValueChoiceSubject::Ability(AnalysisHandle(nonzero(handle, "learn.ability")?)),
        ),
        (effect, None, None, None) if effect != 0 && candidates.len() >= 2 => {
            SemanticComponentChoiceOrigin::OutsideGame(SemanticEffectHandle(effect))
        }
        (effect, None, None, Some(draw))
            if effect != 0 && draw.remaining_draws > 0 && candidates.len() >= 2 =>
        {
            SemanticComponentChoiceOrigin::EvaluatedDraw {
                effect: SemanticEffectHandle(effect),
                object: AnalysisHandle(nonzero(
                    draw.object,
                    "graph.pending_component_choice.evaluated_draw.object",
                )?),
                remaining_draws: draw.remaining_draws,
            }
        }
        (0, None, None, None) => {
            return Err(WireError::new(
                WireErrorKind::InvalidId,
                "graph.pending_component_choice.effect",
            ));
        }
        (_, Some(_) | None, Some(_) | None, Some(_) | None) => {
            return Err(invalid());
        }
    };
    Ok(SemanticPendingComponentChoice {
        origin,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        candidates,
        requires_enclosing_game: value.requires_enclosing_game,
    })
}
