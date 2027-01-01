//! The shared manifest action. It changes the card's face before its zone move
//! so entry and trigger evaluation observe only the face-down 2/2 creature.
use std::collections::BTreeMap;

use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::core_action_plan::CoreActionSink;
use super::entry_restriction::Entrant;
use super::mana::spend_mana;
use super::query::RulesQuery;
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    MagicEventKind, ObjectReference, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest,
    ZoneKind,
};

pub(super) use vizier_magic_evaluator::payloads::{
    CYBERMAN_FACE_DOWN, FIVE_FIVE_ARTIFACT_FACE_DOWN, FOREST_LAND_FACE_DOWN, MANIFEST_FACE_DOWN,
};

fn is_entry_profile(rule: RuleTag) -> bool {
    [
        super::turn_face_down::TURNED_FACE_DOWN,
        CYBERMAN_FACE_DOWN,
        FOREST_LAND_FACE_DOWN,
        FIVE_FIVE_ARTIFACT_FACE_DOWN,
    ]
    .contains(&rule)
}

fn is_mana_cost_turn_up_profile(rule: RuleTag) -> bool {
    rule == MANIFEST_FACE_DOWN || rule == super::cloak::CLOAK_FACE_DOWN
}

/// The characteristics of the profiles that only an effect names. A pack
/// that names no such type has no card that uses the profile.
pub(super) fn register_entry_profiles(
    pack: &crate::CardPack,
    rules: &mut crate::state::CharacteristicRules,
    two_two: &crate::state::CopiableValues,
) {
    let registries = &pack.catalog().registries;
    let artifact = registries.card_types.id_for("Artifact");
    let creature = registries.card_types.id_for("Creature");
    let land = registries.card_types.id_for("Land");
    if let (Some(artifact), Some(creature)) = (artifact, creature) {
        if let Some(cyberman) = registries.subtypes.id_for("Cyberman") {
            let mut values = two_two.clone();
            values.type_line.card_types = [artifact, creature].into();
            values.type_line.subtypes = [cyberman].into();
            rules
                .register_face_down_values(CYBERMAN_FACE_DOWN, values)
                .expect("unique Cyberman face-down profile");
        }
        let mut values = two_two.clone();
        values.type_line.card_types = [artifact, creature].into();
        values.power = Some(CheckedI64::new(5));
        values.toughness = Some(CheckedI64::new(5));
        rules
            .register_face_down_values(FIVE_FIVE_ARTIFACT_FACE_DOWN, values)
            .expect("unique artifact face-down profile");
    }
    if let (Some(land), Some(forest)) = (land, registries.subtypes.id_for("Forest")) {
        let mut values = two_two.clone();
        values.type_line.card_types = [land].into();
        values.type_line.subtypes = [forest].into();
        values.power = None;
        values.toughness = None;
        rules
            .register_face_down_values(FOREST_LAND_FACE_DOWN, values)
            .expect("unique Forest land face-down profile");
    }
}

pub(super) fn plan(
    engine: RulesQuery<'_>,
    objects: &[ObjectReference],
    entry: Entry,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    plan_entry(engine, objects, entry, sink.mutations, sink.requests)
}

/// Both paths stage the same completion after the zone changes. The
/// private plan names the two original objects only for watched actions.
/// Staging replaces both slots with public graveyard arrivals before commit.
pub(super) fn dread_completion(
    query: RulesQuery<'_>,
    player: PlayerId,
    top: &[ObjectId],
) -> MagicEventKind {
    let watched = query
        .pack
        .watches_player_action(vizier_content_magic::PlayerAction::ManifestDread);
    let cards = if watched { top } else { &[] };
    MagicEventKind::KeywordActionPerformed {
        game: query.address().game,
        player,
        action: crate::state::PerformedKeywordAction::ManifestDread,
        amount: 0,
        object: cards.first().copied(),
        other: cards.get(1).copied(),
    }
}

/// Rule 701.62. All private choices precede the entry batch. A participant
/// with an empty library still performs the keyword action. Resolve from the
/// same library tops the choices used and reject extra or missing picks.
/// Work is two library reads per player and a bounded set of selected IDs.
pub(super) fn complete_dread(
    query: RulesQuery<'_>,
    players: &[PlayerId],
    chosen: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    use crate::state::ObjectRole;
    use std::collections::BTreeSet;

    let mut picks = BTreeSet::new();
    for card in chosen {
        let ObjectReference::Live(id) = card else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if !picks.insert(*id) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
    }
    let mut visited = BTreeSet::new();
    let mut manifested = Vec::new();
    let game = query.address().game;
    let after = sink
        .after
        .as_deref_mut()
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    for &player in players {
        if !query.player_is_playing(player) || !visited.insert(player) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        let library = query.objects_in(query.location(ZoneKind::Library, Some(player)));
        let top = &library[library.len().saturating_sub(2)..];
        let mut selected = false;
        for &card in top.iter().rev() {
            if picks.remove(&card) {
                if selected {
                    return Err(EngineFault::InvalidResolutionEffect);
                }
                selected = true;
                plan_cards(
                    query,
                    &[ObjectReference::Live(card)],
                    player,
                    sink.mutations,
                    &mut manifested,
                )?;
            } else {
                sink.requests.push(ZoneChangeRequest::move_to(
                    card,
                    game,
                    query.location(ZoneKind::Graveyard, Some(player)),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                ));
            }
        }
        if !selected && !top.is_empty() {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        after.push(dread_completion(query, player, top));
    }
    if !picks.is_empty() {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    if !manifested.is_empty() {
        sink.before_requests
            .as_deref_mut()
            .ok_or(EngineFault::InvalidResolutionEffect)?
            .push(manifested);
    }
    Ok(())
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
            under_owner: false,
        },
        mutations,
        requests,
    )
}

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub(super) controller: PlayerId,
    pub(super) rule: RuleTag,
    pub(super) tapped: bool,
    pub(super) exile: bool,
    /// Each card enters under the control of its owner instead.
    pub(super) under_owner: bool,
}

pub(super) fn plan_exiled_cards(
    engine: RulesQuery<'_>,
    objects: &[ObjectReference],
    controller: PlayerId,
    rule: RuleTag,
    tapped: bool,
    mutations: &mut Vec<MagicEventKind>,
    requests: &mut Vec<ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    plan_entry(
        engine,
        objects,
        Entry {
            controller,
            rule,
            tapped,
            exile: true,
            under_owner: false,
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
        controller: mover,
        rule,
        tapped,
        exile,
        under_owner,
    } = entry;
    let put = is_entry_profile(rule);
    if !put && !is_mana_cost_turn_up_profile(rule) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    for reference in objects {
        // An effect can name cards that have left their zone, and it then
        // moves the others (rule 609.3).
        let object = match reference {
            ObjectReference::Live(object) => *object,
            ObjectReference::LastKnown(_) if put => match engine.reference_object(reference) {
                Some(current) => current.id,
                None => continue,
            },
            ObjectReference::LastKnown(_) => return Err(EngineFault::InvalidResolutionEffect),
        };
        let in_source = if put {
            is_card_outside_battlefield(engine, object)
        } else if exile {
            engine
                .object(object)
                .is_some_and(|state| state.location == engine.location(ZoneKind::Exile, None))
        } else {
            is_card_in_hand_or_library(engine, object, mover)
        };
        if !in_source && put {
            continue;
        }
        if !in_source {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        let controller = if under_owner {
            engine
                .owner(object)
                .ok_or(EngineFault::InvalidResolutionEffect)?
        } else {
            mover
        };
        let card = engine
            .object(object)
            .and_then(|state| state.representation.card_like())
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let before = card.face.clone();
        let mut after = before.clone();
        after.face_down = Some(rule);
        after.cast_method = None;
        mutations.push(MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        });
        // A card that leaves exile turns face up unless its move says how it
        // arrives.
        let entering = |tapped| {
            ZoneChangeRequest::move_to(
                object,
                engine.address().game,
                battlefield,
                RegionPlacement::Top,
                super::actions::permanent(controller, engine.next_timestamp(), tapped),
            )
            .with_face_down(Some(rule))
        };
        // A rule about entering tapped reads the face-down permanent (rules
        // 614.12 and 708.2a).
        let request = entering(tapped);
        let tap = engine.entry_tap_by_rule(controller, Entrant::Planned(&request))?;
        // It has no abilities of its own as it enters (rule 708.2a), but it
        // can be given some.
        let abilities = engine.entering_abilities_of_move(&request, Vec::new())?;
        let counters = engine.entry_counters_for_abilities(
            &abilities,
            None,
            None,
            controller,
            Some(object),
        )?;
        requests.push(entering(tap.apply(tapped)).with_counters(counters));
    }
    Ok(())
}

/// Whether the object is a card that an effect can put onto the battlefield.
fn is_card_outside_battlefield(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    let Some(state) = engine.object(object) else {
        return false;
    };
    state.representation.card_like().is_some()
        && (state.location == engine.location(ZoneKind::Exile, None)
            || engine.owner(object).is_some_and(|owner| {
                [ZoneKind::Hand, ZoneKind::Library, ZoneKind::Graveyard]
                    .into_iter()
                    .any(|kind| state.location == engine.location(kind, Some(owner)))
            }))
}

/// Whether a manifest can take the card: from the hand of the player who
/// manifests it, or from its owner's library (rule 701.40a).
fn is_card_in_hand_or_library(
    engine: RulesQuery<'_>,
    object: ObjectId,
    controller: PlayerId,
) -> bool {
    let hand = engine.location(ZoneKind::Hand, Some(controller));
    engine.objects_in(hand).contains(&object)
        || engine.owner(object).is_some_and(|owner| {
            let library = engine.location(ZoneKind::Library, Some(owner));
            engine.objects_in(library).contains(&object)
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
    if let Err(error) =
        super::core_action_face_up::as_turned_face_up(engine, meta.player, object, 0, &mut before)
    {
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
