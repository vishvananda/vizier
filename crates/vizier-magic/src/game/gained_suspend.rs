//! Suspend and the plotted designation that an effect gives a card which is
//! already in exile (CR 702.62 and 702.170c). Each grant of suspend is one effect
//! row bound to that exile incarnation; its upkeep ability is the hidden
//! definition of the card that gave it.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, ProgramId};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::EngineFault;
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource, TypedValue, ZoneKind,
};

/// The effect row of one instance of gained suspend.
pub(super) const GAINED_SUSPEND: RuleTag = RuleTag(702_062);
const MECHANIC: &str = "internal.gained_suspend";

fn current_exiled(query: RulesQuery<'_>, card: ObjectId) -> bool {
    query
        .object(card)
        .is_some_and(|object| object.location == query.location(ZoneKind::Exile, None))
}

fn time_counters(query: RulesQuery<'_>, card: ObjectId) -> bool {
    query.object(card).is_some_and(|object| {
        object
            .counters
            .get(&super::TIME_COUNTER)
            .is_some_and(|count| count.get() > 0)
    })
}

fn row(effect: &EffectState) -> Option<(ObjectId, AbilityDefId)> {
    let EffectKind::Query(rule) = &effect.kind else {
        return None;
    };
    if rule.query != GAINED_SUSPEND {
        return None;
    }
    let [
        TypedValue::Object(ObjectReference::Live(card)),
        TypedValue::AbilityDefinition(ability),
    ] = effect.captured.as_slice()
    else {
        return None;
    };
    Some((*card, *ability))
}

/// Every instance of gained suspend on a card that is still in exile. A pack
/// that no card gives suspend in has none, and pays no scan. Else the work is
/// linear in the effects.
fn instances(query: RulesQuery<'_>) -> impl Iterator<Item = (ObjectId, AbilityDefId)> {
    let held = query
        .pack
        .catalog()
        .registries
        .mechanics
        .id_for(MECHANIC)
        .is_some();
    held.then(|| query.effects())
        .into_iter()
        .flatten()
        .filter(move |(_, effect)| effect.game == query.address().game)
        .filter_map(|(_, effect)| row(effect))
        .filter(move |(card, _)| current_exiled(query, *card))
}

/// Whether the card has suspend that an effect gave it.
pub(super) fn gained(query: RulesQuery<'_>, card: ObjectId) -> bool {
    instances(query).any(|(held, _)| held == card)
}

fn printed(query: RulesQuery<'_>, card: ObjectId) -> bool {
    query
        .card_definition(card)
        .and_then(|definition| query.pack.default_face(definition))
        .is_some_and(|face| face.suspend.is_some())
}

/// The hidden upkeep ability of the card that gives suspend. A giver that has
/// no card, as a copied ability, takes the same definition from the catalog.
fn definition(query: RulesQuery<'_>, giver: &ObjectReference) -> Option<AbilityDefId> {
    let catalog = query.pack.catalog();
    let mechanic = catalog.registries.mechanics.id_for(MECHANIC)?;
    query
        .reference_object(giver)
        .and_then(|object| object.representation.card_like()?.card_definition())
        .and_then(|card| {
            query
                .pack
                .abilities(card)
                .into_iter()
                .find(|ability| ability.mechanic == mechanic)
        })
        .or_else(|| {
            catalog
                .abilities
                .iter()
                .find(|ability| ability.mechanic == mechanic)
        })
        .map(|ability| ability.id)
}

fn exiled_cards<'a>(
    query: RulesQuery<'a>,
    objects: &'a [ObjectReference],
) -> impl Iterator<Item = ObjectId> + 'a {
    objects.iter().filter_map(move |object| {
        let ObjectReference::Live(card) = object else {
            return None;
        };
        (current_exiled(query, *card) && query.card_definition(*card).is_some()).then_some(*card)
    })
}

fn permission(
    query: RulesQuery<'_>,
    program: ProgramId,
    card: ObjectId,
    id: EffectId,
    tag: RuleTag,
    captured: TypedValue,
) -> MagicEventKind {
    let reference = ObjectReference::Live(card);
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: query.address().game,
        flow: Some(query.address().flow),
        source: RulesSource::Object(reference.clone()),
        controller: query.owner(card),
        created_at: query.next_timestamp(),
        duration: Duration::Permanent,
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: tag,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::Object(reference), captured],
    }))
}

/// Each exiled card of the set gains one instance of suspend. With
/// `only_if_lacking`, a card that already has suspend gains none.
pub(super) fn grant(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    only_if_lacking: bool,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let ability = definition(query, &source.source).ok_or(EngineFault::AbilityDefinition)?;
    for card in exiled_cards(query, objects) {
        if only_if_lacking && (printed(query, card) || gained(query, card)) {
            continue;
        }
        let id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        sink.mutations.push(permission(
            query,
            source.program,
            card,
            id,
            GAINED_SUSPEND,
            TypedValue::AbilityDefinition(ability),
        ));
    }
    Ok(())
}

/// Each exiled card of the set becomes plotted: its owner can cast it on a
/// later turn (CR 702.170d), as after the hand action.
pub(super) fn plot(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    for card in exiled_cards(query, objects) {
        let id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        sink.mutations
            .push(plotted(query, source.program, card, id));
    }
    Ok(())
}

/// The record that makes this exiled card plotted.
pub(super) fn plotted(
    query: RulesQuery<'_>,
    program: ProgramId,
    card: ObjectId,
    id: EffectId,
) -> MagicEventKind {
    let turn = query.active_flow().turn.turn.0;
    let turn = TypedValue::Integer(CheckedI64::new(i64::try_from(turn).expect("bounded turn")));
    permission(query, program, card, id, super::plot::PLOT_CAST, turn)
}

/// The record that gives this exiled card suspend, or `None` for a card that
/// has it already.
pub(super) fn suspended(
    query: RulesQuery<'_>,
    program: ProgramId,
    card: ObjectId,
    id: EffectId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    if printed(query, card) || gained(query, card) {
        return Ok(None);
    }
    let giver = ObjectReference::Live(card);
    let ability = definition(query, &giver).ok_or(EngineFault::AbilityDefinition)?;
    Ok(Some(permission(
        query,
        program,
        card,
        id,
        GAINED_SUSPEND,
        TypedValue::AbilityDefinition(ability),
    )))
}

fn observed(
    query: RulesQuery<'_>,
    card: ObjectId,
    ability: AbilityDefId,
    caused_by: vizier_core::EventSeq,
    captured: TypedValue,
) -> Option<ObservedTrigger> {
    Some(ObservedTrigger {
        address: query.address(),
        ability: query.pack.catalog().ability(ability)?.clone(),
        source: ObjectReference::Live(card),
        controller: query.owner(card)?,
        caused_by,
        captured: vec![captured],
    })
}

/// At the beginning of the owner's upkeep, each instance of suspend on a
/// suspended card triggers once (CR 702.62a).
pub(super) fn collect_upkeep(
    query: RulesQuery<'_>,
    active: PlayerId,
    caused_by: vizier_core::EventSeq,
    output: &mut Vec<ObservedTrigger>,
) {
    output.extend(
        instances(query)
            .filter(|(card, _)| query.owner(*card) == Some(active))
            .filter(|(card, _)| time_counters(query, *card))
            .filter_map(|(card, ability)| {
                observed(query, card, ability, caused_by, TypedValue::Player(active))
            }),
    );
}

/// The last time counter left the card: each instance that was gained offers
/// its own cast.
pub(super) fn collect_last_removed(
    query: RulesQuery<'_>,
    card: ObjectId,
    caused_by: vizier_core::EventSeq,
    output: &mut Vec<ObservedTrigger>,
) {
    output.extend(
        instances(query)
            .filter(|(held, _)| *held == card)
            .filter_map(|(card, ability)| {
                observed(
                    query,
                    card,
                    ability,
                    caused_by,
                    TypedValue::Rule(super::suspend::LAST_REMOVED_RULE),
                )
            }),
    );
}
