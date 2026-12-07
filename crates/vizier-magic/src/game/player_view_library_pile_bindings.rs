//! Authenticate the revealed window, chooser and candidates for public library piles.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::state::{DecisionValue, PublicLibraryPilePhase as Phase};
use crate::{
    AnalysisHandle, CardPack, MagicView, ObjectGroupChoiceKind, PlayerViewError,
    SemanticObjectReference, SemanticParticipation, SemanticPendingPublicLibraryPiles,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticResolvingReference, VisibleTarget,
};
use vizier_core::PlayerId;

use PlayerViewError::InconsistentFact as Wrong;

pub(super) fn validate_pinned(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    let Some(choice) = &graph.pending_public_library_piles else {
        return Ok(());
    };
    let wrong = Wrong("decision.library_piles.program");
    let (SemanticPendingSubject::ResolutionSpell(handle)
    | SemanticPendingSubject::ResolutionAbility(handle)) = choice.subject
    else {
        return Err(wrong);
    };
    if graph.resolving
        != Some(SemanticResolvingReference::Object(
            SemanticObjectReference::Present(handle),
        ))
    {
        return Err(wrong);
    }
    let entry = graph
        .stack
        .iter()
        .find(|entry| entry.object == handle)
        .ok_or(wrong)?;
    let catalog = pack.catalog();
    let ability = if matches!(choice.subject, SemanticPendingSubject::ResolutionSpell(_)) {
        let row = entry.spell.as_ref().ok_or(wrong)?;
        if row.characteristics.controller != Some(choice.controller) {
            return Err(wrong);
        }
        let face = row
            .representation
            .known()
            .and_then(|representation| catalog.face(representation.face.face))
            .ok_or(wrong)?;
        face.abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
            .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Spell)
            .ok_or(wrong)?
    } else {
        let trigger = entry
            .references
            .triggered
            .as_ref()
            .filter(|trigger| trigger.controller == choice.controller)
            .ok_or(wrong)?;
        catalog.ability(trigger.definition).ok_or(wrong)?
    };
    let (count, opponent_separates) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(vizier_content_magic::public_library_piles::decode)
        .ok_or(wrong)?;
    let library_size = view
        .players
        .iter()
        .find(|player| player.id == choice.controller)
        .ok_or(wrong)?
        .library_size;
    if choice.opponent_separates != opponent_separates
        || u32::try_from(choice.window.len()) != Ok(library_size.min(u32::from(count)))
    {
        return Err(wrong);
    }
    Ok(())
}

pub(super) fn validate(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    let Some(choice) = &graph.pending_public_library_piles else {
        return Ok(());
    };
    let wrong = Wrong("decision.library_piles.window");
    if choice.window.is_empty()
        || choice.window.len() > usize::from(vizier_rules::library_pile_action::MAX_CARDS)
        || choice.window.iter().enumerate().any(|(depth, handle)| {
            !graph.visible_library.iter().any(|row| {
                row.handle == *handle
                    && row.owner == choice.controller
                    && usize::try_from(row.depth) == Ok(depth)
            })
        })
    {
        return Err(wrong);
    }
    let playing = |player: PlayerId| {
        graph
            .players
            .iter()
            .any(|row| row.id == player && row.participation == SemanticParticipation::Playing)
    };
    let check_opponent = |opponent: PlayerId| {
        opponent != choice.controller && graph.players.iter().any(|row| row.id == opponent)
    };
    let valid_mask = |first| first < (1 << choice.window.len());
    let wrong = Wrong("decision.library_piles.chooser");
    if !playing(choice.controller) || !playing(choice.decision_player) {
        return Err(wrong);
    }
    match choice.phase {
        Phase::Nominate { first }
            if choice.decision_player == choice.controller
                && first.is_none() == choice.opponent_separates
                && first.is_none_or(valid_mask) =>
        {
            let opponents = graph
                .topology
                .player_ring
                .iter()
                .copied()
                .filter(|&player| player != choice.controller && playing(player))
                .map(VisibleTarget::Player)
                .collect::<Vec<_>>();
            validate_nomination(view, choice, &opponents)
        }
        Phase::Partition { opponent }
            if opponent.is_some() == choice.opponent_separates
                && opponent
                    .is_none_or(|opponent| check_opponent(opponent) && playing(opponent))
                && choice.decision_player == opponent.unwrap_or(choice.controller) =>
        {
            validate_group(view, choice, &choice.window, false)
        }
        Phase::Choose { opponent, first }
            if check_opponent(opponent)
                && valid_mask(first)
                && choice.decision_player
                    == if choice.opponent_separates {
                        choice.controller
                    } else {
                        opponent
                    } =>
        {
            let visible = view.value_choice.as_ref().ok_or(wrong)?;
            if visible.subject != choice.decision_player
                || visible.authority != view.viewer
                || visible.candidates != [DecisionValue::Bool(false), DecisionValue::Bool(true)]
            {
                return Err(wrong);
            }
            Ok(())
        }
        Phase::OrderGraveyard {
            opponent,
            first,
            choose_second,
        } if check_opponent(opponent)
            && choice.decision_player == choice.controller
            && valid_mask(first) =>
        {
            let unchosen = choice
                .window
                .iter()
                .enumerate()
                .filter_map(|(index, card)| {
                    (((first & (1 << index)) != 0) == choose_second).then_some(*card)
                })
                .collect::<Vec<_>>();
            validate_group(view, choice, &unchosen, true)
        }
        Phase::Reveal
        | Phase::Nominate { .. }
        | Phase::Partition { .. }
        | Phase::Choose { .. }
        | Phase::OrderGraveyard { .. } => Err(wrong),
    }
}

fn validate_nomination(
    view: &MagicView,
    choice: &SemanticPendingPublicLibraryPiles,
    opponents: &[VisibleTarget],
) -> Result<(), PlayerViewError> {
    let wrong = Wrong("decision.library_piles.opponents");
    let visible = view.decision.as_ref().ok_or(wrong)?;
    let [group] = visible.groups.as_slice() else {
        return Err(wrong);
    };
    if opponents.len() < 2
        || visible.subject != choice.decision_player
        || visible.authority != view.viewer
        || visible.cancelable
        || visible.options != opponents
        || group.minimum != 1
        || group.maximum != 1
        || group.ordered
        || group.allow_repeated
        || group.division_total.is_some()
        || group.candidates != opponents
    {
        return Err(wrong);
    }
    Ok(())
}

fn validate_group(
    view: &MagicView,
    choice: &SemanticPendingPublicLibraryPiles,
    cards: &[AnalysisHandle],
    ordered: bool,
) -> Result<(), PlayerViewError> {
    let wrong = Wrong("decision.library_piles.group");
    let visible = view.object_group.as_ref().ok_or(wrong)?;
    let maximum = u32::try_from(cards.len()).map_err(|_| wrong)?;
    if visible.subject != choice.decision_player
        || visible.authority != view.viewer
        || visible.kind != ObjectGroupChoiceKind::LibrarySelection
        || visible.ordered != ordered
        || visible.cancelable
        || visible.mulligan_again_available.is_some()
        || !visible.prior_selections.is_empty()
        || visible.minimum != if ordered { maximum } else { 0 }
        || visible.maximum != maximum
        || (ordered && maximum < 2)
        || !visible
            .candidates
            .iter()
            .copied()
            .eq(cards.iter().map(|handle| handle.0))
    {
        return Err(wrong);
    }
    Ok(())
}
