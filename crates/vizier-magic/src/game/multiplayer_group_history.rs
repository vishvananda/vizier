//! Shared provenance ports for direct, staged multiplayer group procedures.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use super::in_flight::ObjectGroupChoiceSpec;
use vizier_core::{ObjectId, PlayerId};

#[derive(Clone, Copy)]
enum Family {
    AllocatedLife,
    ChosenHand,
    Equalize,
    Fractional,
    OptionalDiscard,
    PutPermanent,
}
fn family(engine: &MagicEngine, spell: ObjectId) -> Option<Family> {
    if super::destruction_life_payment::allocation::is_spell(engine, spell) {
        Some(Family::AllocatedLife)
    } else if super::chosen_hand_discard::group::supports_history(engine, spell) {
        Some(Family::ChosenHand)
    } else if super::resource_equalization::is_spell(engine, spell) {
        Some(Family::Equalize)
    } else if super::fractional_resource_sequence::is_spell(engine, spell) {
        Some(Family::Fractional)
    } else if super::each_player_discard_up_to_damage::is_spell(engine, spell) {
        Some(Family::OptionalDiscard)
    } else if super::each_player_put_permanent::is_spell(engine, spell) {
        Some(Family::PutPermanent)
    } else {
        None
    }
}
pub(super) fn supports(engine: &MagicEngine, spell: ObjectId) -> bool {
    family(engine, spell).is_some()
}
pub(super) fn prior_players(engine: &MagicEngine, spell: ObjectId) -> Option<Vec<PlayerId>> {
    match family(engine, spell)? {
        Family::AllocatedLife => {
            super::destruction_life_payment::allocation::prior_players(engine, spell)
        }
        Family::ChosenHand => super::chosen_hand_discard::group::prior_players(engine, spell),
        Family::Equalize => super::resource_equalization::prior_choice_players(engine, spell),
        Family::Fractional => {
            super::fractional_resource_sequence::prior_choice_players(engine, spell)
        }
        Family::OptionalDiscard => {
            super::each_player_discard_up_to_damage::prior_choice_players(engine, spell)
        }
        Family::PutPermanent => {
            super::each_player_put_permanent::prior_choice_players(engine, spell)
        }
    }
}
pub(super) fn prior_placement_players(
    engine: &MagicEngine,
    spell: ObjectId,
) -> Option<Vec<PlayerId>> {
    match family(engine, spell)? {
        Family::ChosenHand => {
            super::chosen_hand_discard::group::prior_placement_players(engine, spell)
        }
        Family::Equalize => super::resource_equalization::prior_placement_players(engine, spell),
        Family::Fractional => {
            super::fractional_resource_sequence::prior_placement_players(engine, spell)
        }
        Family::OptionalDiscard => {
            super::each_player_discard_up_to_damage::prior_placement_players(engine, spell)
        }
        Family::AllocatedLife | Family::PutPermanent => Some(Vec::new()),
    }
}
pub(super) fn current_choice(
    engine: &MagicEngine,
    spell: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    match family(engine, spell)? {
        Family::AllocatedLife => {
            super::destruction_life_payment::allocation::current_choice(engine, spell)
        }
        Family::ChosenHand => super::chosen_hand_discard::current_choice(engine, spell),
        Family::Equalize => super::resource_equalization::current_choice(engine, spell),
        Family::Fractional => super::fractional_resource_sequence::current_choice(engine, spell),
        Family::OptionalDiscard => {
            super::each_player_discard_up_to_damage::current_choice(engine, spell)
        }
        Family::PutPermanent => super::each_player_put_permanent::current_choice(engine, spell),
    }
}
pub(super) fn current_discard_placement(
    engine: &MagicEngine,
    spell: ObjectId,
) -> Option<(PlayerId, ObjectId, Vec<ObjectId>)> {
    match family(engine, spell)? {
        Family::ChosenHand => super::chosen_hand_discard::group::current_placement(engine, spell),
        Family::Equalize => super::resource_equalization::current_discard_placement(engine, spell),
        Family::Fractional => {
            super::fractional_resource_sequence::current_discard_placement(engine, spell)
        }
        Family::OptionalDiscard => {
            super::each_player_discard_up_to_damage::current_discard_placement(engine, spell)
        }
        Family::AllocatedLife | Family::PutPermanent => None,
    }
}

/// Knowing a foreign hand does not disclose its buffered selection. Only the
/// answer's authority knows that hand answer before the move commits.
pub(super) fn concealed_hand_choice(
    engine: &MagicEngine,
    viewer: PlayerId,
    player: PlayerId,
    choice: &ObjectGroupChoiceSpec,
) -> bool {
    engine.decision_authority(player) != Some(viewer)
        && matches!(
            choice.kind,
            super::ObjectGroupChoiceKind::CleanupDiscard
                | super::ObjectGroupChoiceKind::PutPermanentFromHand
        )
        && !choice.candidates.is_empty()
        && choice.candidates.iter().all(|object| {
            let query = engine.rules_query();
            query
                .object(*object)
                .and_then(|state| query.active_game().regions.get(state.location.region))
                .is_some_and(|region| {
                    region.kind == crate::state::ZoneKind::Hand
                        && region.scope == crate::state::RegionScope::Player(player)
                })
        })
}
