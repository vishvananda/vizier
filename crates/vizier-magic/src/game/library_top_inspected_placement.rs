//! Resume either destination offer for the same privately inspected top card.

use vizier_content_magic::{PermanentType, inspected_top_placement::Fallback};
use vizier_core::{ObjectId, PlayerId};

use super::super::in_flight::{InFlightAction, InFlightStage};
use super::super::query::{RulesQuery, object_card_has_type};
use super::super::resolve::InstantResolutionEffects;
use super::super::zone_move;
use super::{
    Choice, ChoiceMode, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, continue_choice,
    faulted, record_inspection, reorder_event,
};
use crate::state::{ObjectRole, TargetRef, ZoneKind};

pub(super) fn choice(
    query: RulesQuery<'_>,
    player: PlayerId,
    card_type: PermanentType,
    tapped: bool,
    fallback: Fallback,
) -> Option<Choice> {
    let library = query.location(ZoneKind::Library, Some(player));
    let card = query
        .active_game()
        .regions
        .get(library.region)?
        .loose_objects
        .last()
        .copied();
    let required = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for(card_type.oracle_name());
    let can_enter = match card {
        Some(card) if object_card_has_type(query, card, required) => !query
            .battlefield_entry_prohibited(card, player, None, None)
            .ok()?,
        Some(_) | None => false,
    };
    Some(Choice {
        controller: player,
        target: player,
        region: library.region,
        count: 1,
        top: card.into_iter().collect(),
        mode: ChoiceMode::InspectedPlacement {
            can_enter,
            tapped,
            fallback,
        },
        schedule: None,
    })
}

#[derive(Clone, Copy)]
pub(super) enum Stage {
    Battlefield { card: ObjectId, tapped: bool },
    Bottom { card: ObjectId },
}

impl Stage {
    pub(super) fn card(self) -> ObjectId {
        match self {
            Self::Battlefield { card, .. } | Self::Bottom { card } => card,
        }
    }

    pub(super) const fn prompt(self) -> &'static str {
        match self {
            Self::Battlefield { .. } => "Put the inspected card onto the battlefield?",
            Self::Bottom { .. } => "Put the inspected card on the bottom of your library?",
        }
    }
}

pub(super) fn stage(choice: &Choice, stack_object: ObjectId, chosen: &[ObjectId]) -> Option<Stage> {
    let [card] = choice.top.as_slice() else {
        return None;
    };
    let ChoiceMode::InspectedPlacement {
        can_enter,
        tapped,
        fallback,
    } = choice.mode
    else {
        return None;
    };
    match (chosen, can_enter, fallback) {
        ([], true, Fallback::Keep | Fallback::MayBottom) => Some(Stage::Battlefield {
            card: *card,
            tapped,
        }),
        ([], false, Fallback::MayBottom) => Some(Stage::Bottom { card: *card }),
        // The public stack object records declining the first offer.
        ([marker], true, Fallback::MayBottom) if *marker == stack_object => {
            Some(Stage::Bottom { card: *card })
        }
        ([], false, Fallback::Keep)
        | ([_] | [_, _, ..], _, Fallback::Keep | Fallback::MayBottom) => None,
    }
}

pub(super) fn answer(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    let InFlightStage::ObjectChoice { candidates, chosen } = &in_flight.stage else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(stage) = stage(choice, stack_object, chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let card = stage.card();
    if candidates.as_slice() != [card] || selected.is_some_and(|selected| selected != card) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    if selected.is_none()
        && matches!(stage, Stage::Battlefield { .. })
        && matches!(
            choice.mode,
            ChoiceMode::InspectedPlacement {
                fallback: Fallback::MayBottom,
                ..
            }
        )
    {
        return continue_choice(
            engine,
            stack_object,
            choice.controller,
            vec![card],
            vec![stack_object],
            in_flight,
        );
    }
    finish(engine, meta, stack_object, choice, selected.map(|_| stage))
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    placement: Option<Stage>,
) -> MagicOutcome {
    let query = engine.rules_query();
    let (mutations, requests) = match effects(query, stack_object, choice, placement) {
        Ok(effects) => effects,
        Err(error) => return faulted(error),
    };
    match query.object(stack_object).map(|object| &object.role) {
        Some(ObjectRole::StackAbility(_)) => engine.finish_stack_ability_reorder(
            meta,
            stack_object,
            mutations,
            Vec::new(),
            requests,
            Vec::new(),
        ),
        Some(ObjectRole::Spell(_)) => engine.finish_instant(
            meta,
            stack_object,
            InstantResolutionEffects {
                mutations,
                before_zone_change_batches: (!requests.is_empty())
                    .then_some(requests)
                    .into_iter()
                    .collect(),
                ..InstantResolutionEffects::default()
            },
        ),
        _ => faulted(EngineFault::StackObject),
    }
}

fn effects(
    query: RulesQuery<'_>,
    stack_object: ObjectId,
    choice: &Choice,
    placement: Option<Stage>,
) -> Result<
    (
        Vec<crate::state::MagicEventKind>,
        Vec<crate::state::ZoneChangeRequest>,
    ),
    EngineFault,
> {
    let mut mutations = Vec::new();
    let mut requests = Vec::new();
    match placement {
        Some(Stage::Bottom { card }) => {
            let library = query.location(ZoneKind::Library, Some(choice.controller));
            if query.objects_in(library).len() > 1 {
                mutations.extend(reorder_event(query, choice, &[card], 1)?);
            }
        }
        Some(Stage::Battlefield { card, tapped }) => {
            let battlefield = query.location(ZoneKind::Battlefield, None);
            // Owner-scoped libraries contain their player's cards. Put the
            // inspected card under the procedure player's control.
            requests.extend(zone_move::plan_with_tapped(
                query,
                &TargetRef::Object(card),
                battlefield,
                choice.controller,
                tapped,
            )?);
        }
        None => {}
    }
    record_inspection(query, stack_object, choice, &mut mutations)?;
    Ok((mutations, requests))
}
