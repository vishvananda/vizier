//! The shared manifest action. It changes the card's face before its zone move
//! so entry and trigger evaluation observe only the face-down 2/2 creature.
use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::core_action_plan::CoreActionSink;
use super::mana::spend_mana;
use super::query::RulesQuery;
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    MagicEventKind, ObjectReference, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest,
    ZoneKind,
};

pub(super) const MANIFEST_FACE_DOWN: RuleTag = RuleTag(60);

fn is_mana_cost_turn_up_profile(rule: RuleTag) -> bool {
    rule == MANIFEST_FACE_DOWN || rule == super::cloak::CLOAK_FACE_DOWN
}

pub(super) fn plan(
    engine: RulesQuery<'_>,
    objects: &[ObjectReference],
    controller: PlayerId,
    rule: RuleTag,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    plan_cards_with_profile(
        engine,
        objects,
        controller,
        rule,
        sink.mutations,
        sink.requests,
    )
}

pub(super) fn plan_cards(
    engine: RulesQuery<'_>,
    objects: &[ObjectReference],
    controller: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
    requests: &mut Vec<ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    plan_cards_with_profile(
        engine,
        objects,
        controller,
        MANIFEST_FACE_DOWN,
        mutations,
        requests,
    )
}

pub(super) fn plan_cards_with_profile(
    engine: RulesQuery<'_>,
    objects: &[ObjectReference],
    controller: PlayerId,
    rule: RuleTag,
    mutations: &mut Vec<MagicEventKind>,
    requests: &mut Vec<ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    plan_entry(
        engine,
        objects,
        Entry {
            controller,
            rule,
            tapped: false,
            exile: false,
        },
        mutations,
        requests,
    )
}

#[derive(Clone, Copy)]
struct Entry {
    controller: PlayerId,
    rule: RuleTag,
    tapped: bool,
    exile: bool,
}

pub(super) fn plan_exiled_cards(
    engine: RulesQuery<'_>,
    objects: &[ObjectReference],
    controller: PlayerId,
    tapped: bool,
    mutations: &mut Vec<MagicEventKind>,
    requests: &mut Vec<ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    plan_entry(
        engine,
        objects,
        Entry {
            controller,
            rule: super::cloak::CLOAK_FACE_DOWN,
            tapped,
            exile: true,
        },
        mutations,
        requests,
    )
}

fn plan_entry(
    engine: RulesQuery<'_>,
    objects: &[ObjectReference],
    entry: Entry,
    mutations: &mut Vec<MagicEventKind>,
    requests: &mut Vec<ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    let Entry {
        controller,
        rule,
        tapped,
        exile,
    } = entry;
    if !is_mana_cost_turn_up_profile(rule) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    for reference in objects {
        let ObjectReference::Live(object) = reference else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let in_source = if exile {
            engine
                .object(*object)
                .is_some_and(|state| state.location == engine.location(ZoneKind::Exile, None))
        } else {
            is_card_in_controller_hand_or_library(engine, *object, controller)
        };
        if !in_source {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        let card = engine
            .object(*object)
            .and_then(|state| state.representation.card_like())
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let before = card.face.clone();
        let mut after = before.clone();
        after.face_down = Some(rule);
        after.cast_method = None;
        mutations.push(MagicEventKind::FaceStateChanged {
            object: *object,
            before,
            after,
        });
        requests.push(ZoneChangeRequest::move_to(
            *object,
            engine.address().game,
            battlefield,
            RegionPlacement::Top,
            super::actions::permanent(controller, engine.next_timestamp(), tapped),
        ));
    }
    Ok(())
}

fn is_card_in_controller_hand_or_library(
    engine: RulesQuery<'_>,
    object: ObjectId,
    controller: PlayerId,
) -> bool {
    [ZoneKind::Hand, ZoneKind::Library].into_iter().any(|kind| {
        engine
            .objects_in(engine.location(kind, Some(controller)))
            .contains(&object)
    })
}

/// The face-down profile grants this special action, independent of printed
/// abilities. The reserved ordinal also allows a manifested morph card to
/// choose its mana cost independently of its printed morph cost.
pub(super) fn is_face_up_action(engine: &MagicEngine, activation: AbilityActivation) -> bool {
    (activation.ability_ordinal == u32::MAX
        || (activation.ability_ordinal == 0
            && super::morph::ability(engine, activation.source).is_none()))
        && engine
            .state
            .objects()
            .get(activation.source)
            .and_then(|state| state.representation.card_like())
            .is_some_and(|card| {
                card.face
                    .face_down
                    .is_some_and(is_mana_cost_turn_up_profile)
            })
}

pub(super) fn turn_face_up(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if engine.controller(object) != Some(meta.player)
        || !engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(&object)
    {
        return rejected(CommandRejection::UnknownAbility);
    }
    let Some(card) = engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
    else {
        return rejected(CommandRejection::NotCard);
    };
    if !card
        .face
        .face_down
        .is_some_and(is_mana_cost_turn_up_profile)
        || card.copy.is_some()
    {
        return rejected(CommandRejection::UnknownAbility);
    }
    let before_face = card.face.clone();
    let Some(definition) = card.card_definition() else {
        return rejected(CommandRejection::NotCard);
    };
    let Some(face) = engine.pack.default_face(definition) else {
        return faulted(EngineFault::SpellDefinition);
    };
    let Some(creature) = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
    else {
        return faulted(EngineFault::SpellDefinition);
    };
    if !face.type_line.card_types.contains(&creature) {
        return rejected(CommandRejection::UnknownAbility);
    }
    let before_mana = engine
        .player(meta.player)
        .expect("priority player")
        .mana
        .clone();
    let Some(payment) = face_up_payment(engine, meta.player, object) else {
        return rejected(CommandRejection::CannotPay);
    };
    let mut after_face = before_face.clone();
    after_face.face_down = None;
    let mut before = vec![
        MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: meta.player,
            before: before_mana,
            after: payment.remaining,
        },
        MagicEventKind::FaceStateChanged {
            object,
            before: before_face,
            after: after_face,
        },
    ];
    // A manifested card has its "as turned face up" abilities too (rule
    // 708.8).
    if let Err(error) = super::core_action_face_up::as_turned_face_up(engine, object, &mut before) {
        return faulted(error);
    }
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        BoundaryPlan {
            before,
            ..Default::default()
        },
        meta.player,
    )
}

/// The production payment predicate also owns the recipient's special-action offer.
pub(super) fn face_up_payment(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
) -> Option<super::mana::ManaPayment> {
    if engine.priority_holder() != Some(player)
        || engine.controller(object) != Some(player)
        || !engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(&object)
    {
        return None;
    }
    if super::object_change::prohibited(
        engine.rules_query(),
        object,
        vizier_rules::ObjectChange::TurnFaceUp,
    ) {
        return None;
    }
    let card = engine
        .state
        .objects()
        .get(object)?
        .representation
        .card_like()?;
    if !card
        .face
        .face_down
        .is_some_and(is_mana_cost_turn_up_profile)
        || card.copy.is_some()
    {
        return None;
    }
    let definition = card.card_definition()?;
    let face = engine.pack.default_face(definition)?;
    if !face
        .type_line
        .card_types
        .contains(&engine.pack.creature_type()?)
        || engine
            .pack
            .catalog()
            .cost(face.mana_cost)?
            .symbols
            .is_empty()
    {
        return None;
    }
    let options = engine.pack.locked_mana_cost_options_with_variables(
        definition,
        &BTreeMap::from([(crate::state::VariableId(0), 0_i64.into())]),
    )?;
    let permissions = engine.mana_spend_permissions(player);
    let mana = &engine.player(player)?.mana;
    options.iter().find_map(|requirements| {
        spend_mana(
            mana,
            requirements,
            // This path pays the mana cost, not a morph cost (701.34e).
            &engine.turn_face_up_spend_kind(object, false),
            &permissions,
            engine.unlimited_mana_for(player),
        )
    })
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
