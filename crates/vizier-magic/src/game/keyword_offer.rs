//! Owner of the offers of {0} rather than a keyword cost of an activated
//! ability (rules 118.9 and 602.2b). The player elects as they activate. The
//! alternative cost replaces the keyword cost alone: the parts that the
//! keyword itself states, such as the discard of a cycled card, are still
//! paid (rule 702.29a), and cost changes still apply (rule 118.9d).
//!
//! Work: one visit of each ability of the player's permanents, and one pass
//! over the player's facts of this turn for each offer with a turn limit.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, ActivationClass, OfferedActivations, decode_keyword_cost_offer,
};
use vizier_core::{ObjectId, PlayerId};

use super::in_flight::{InFlightStage, InFlightSubject};
use super::{AbilityActivation, MagicEngine};
use crate::state::{HistoryFactKind, PlayerTally, StackChoices};

/// One offer: the permanent and its ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Offer {
    pub source: ObjectId,
    pub ability: AbilityDefId,
}

fn stated(
    engine: &MagicEngine,
    ability: AbilityDefId,
) -> Option<(ActivationClass, OfferedActivations)> {
    let catalog = engine.pack.catalog();
    catalog
        .ability(ability)?
        .programs
        .continuous
        .iter()
        .filter_map(|id| catalog.program(*id))
        .find_map(decode_keyword_cost_offer)
}

/// The activations that a turn limit counts. A class without a count has no
/// limited offer.
fn counted(class: ActivationClass) -> Option<PlayerTally> {
    match class {
        ActivationClass::Equip => Some(PlayerTally::EquipActivated),
        ActivationClass::Cycling => Some(PlayerTally::Cycled),
        ActivationClass::PowerUp => Some(PlayerTally::PowerUpActivated),
        ActivationClass::Any
        | ActivationClass::Nonmana
        | ActivationClass::Boast
        | ActivationClass::Exhaust
        | ActivationClass::Loyalty
        | ActivationClass::Ninjutsu
        | ActivationClass::Unlock
        | ActivationClass::Plot => None,
    }
}

fn open(
    engine: &MagicEngine,
    player: PlayerId,
    class: ActivationClass,
    activations: OfferedActivations,
) -> bool {
    match activations {
        OfferedActivations::Each => true,
        OfferedActivations::First => counted(class).is_some_and(|tally| {
            !super::turn_history::this_turn(engine.rules_query()).any(|fact| {
                matches!(fact, HistoryFactKind::Tallied { player: tallied, tally: recorded, .. }
                    if *tallied == player && *recorded == tally)
            })
        }),
    }
}

/// The offer that `player` can take as they activate this ability, from the
/// first permanent of theirs that makes one. Every offer is of the same cost,
/// so a player never chooses between two.
pub(super) fn offer(
    engine: &MagicEngine,
    player: PlayerId,
    activation: AbilityActivation,
) -> Option<Offer> {
    if engine.rules_query().has_static_free_battlefield() {
        return None;
    }
    let catalog = engine.pack.catalog();
    let candidates =
        engine.static_ability_source_candidates(|ability| stated(engine, ability.id).is_some());
    let mut sources = candidates.sources;
    sources.sort_unstable();
    for source in sources {
        let Ok(current) = engine.current_characteristics_shared(source) else {
            continue;
        };
        if current.controller != Some(player) {
            continue;
        }
        for ability in current
            .abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
        {
            let Some((class, activations)) = stated(engine, ability.id) else {
                continue;
            };
            if super::cost_activation_filter::class_holds(engine, activation, class)
                && open(engine, player, class, activations)
                && engine
                    .rules_query()
                    .static_guard_holds(source, ability.programs.condition)
                    .is_ok_and(|holds| holds)
            {
                return Some(Offer {
                    source,
                    ability: ability.id,
                });
            }
        }
    }
    None
}

/// Whether the announced activation took an offer.
pub(super) fn taken(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject)
        .is_some_and(|cursor| {
            let choices = if let InFlightStage::Payment(choices)
            | InFlightStage::Variables { choices, .. }
            | InFlightStage::Targets { choices, .. } = &cursor.stage
            {
                choices
            } else {
                &cursor.cast_choices
            };
            replaces(subject, choices)
        })
}

/// Whether `choices` replace the keyword cost of an activation.
pub(super) fn replaces(subject: InFlightSubject, choices: &StackChoices) -> bool {
    matches!(subject, InFlightSubject::ActivatedAbility(_)) && choices.offered.is_some()
}
