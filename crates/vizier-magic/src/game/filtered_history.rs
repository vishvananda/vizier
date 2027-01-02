//! The moves of objects and the declared attackers of this turn, with their
//! public characteristics: what a count "that entered", "that died", "you've
//! cast" or "you attacked with" reads.
//!
//! A fact is recorded from its committed event, only for a pack with a program
//! that counts moves. A read is one pass over the facts of the turn.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use smallvec::SmallVec;

use vizier_content_magic::{
    BasicLandType, ColorSet, GrantedKeyword, RegionCardType, SubtypeId, Supertype,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    DamageSourceRole, DamagedRole, HistoryEvent, HistoryMoveQuery, HistoryReduction, HistoryZone,
    ObjectNumber, ObjectPredicate, ObjectQuality, ObjectStateFact, PairAct, PairRole, RegionKind,
    SharedQuality,
};

use super::EngineFault;
use super::evaluator::{PredicateInput, QualityValue, RuntimeQueries, predicate_holds};
use super::query::RulesQuery;
use crate::state::{
    CharacteristicRules, DamageEvent, DamageRecipient, GameInstanceId, GameInt, Happening,
    HistoryDamage, HistoryFactKind, HistoryMove, HistoryObservation, HistoryObservationKind,
    HistoryRecipient, MagicEventKind, MagicState, ObjectLocation, ObjectReference, ObjectRole,
    ObjectState, PermanentState, TargetRef, TextWordSubstitution, ZoneChangeBatch, ZoneKind,
    ZoneMoveReason, ZoneTransition,
};

type Observations = super::turn_history::GameObservations;

/// Whether this change records the first declaration of a permanent as an
/// attacker this turn (rule 508.1a). A creature put onto the battlefield
/// attacking records none (rule 508.4).
pub(super) fn declares_attacker(before: &PermanentState, after: &PermanentState) -> bool {
    after.last_declared_attacker_turn.is_some()
        && before.last_declared_attacker_turn != after.last_declared_attacker_turn
}

/// The facts `event` makes: zone changes, spells cast, tokens created and
/// attackers declared.
pub(super) fn observe(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    event: &MagicEventKind,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    if !pack.tracks_moves() {
        return Ok(());
    }
    if let MagicEventKind::ZoneChanged(changes) = event {
        zone_changes(state, pack, rules, changes, facts)?;
    } else if let MagicEventKind::ObjectCreated { object, .. } = event {
        created(state, pack, rules, object, facts)?;
    } else if let MagicEventKind::PermanentChanged {
        object,
        before,
        after,
        ..
    } = event
        && declares_attacker(before, after)
    {
        attacked(state, pack, rules, *object, facts)?;
    } else if let MagicEventKind::DamageDealt(damage) = event {
        dealt_damage(state, pack, rules, damage, facts)?;
    }
    Ok(())
}

const fn history_zone(kind: ZoneKind) -> HistoryZone {
    match kind {
        ZoneKind::Library => HistoryZone::Library,
        ZoneKind::Hand => HistoryZone::Hand,
        ZoneKind::Graveyard => HistoryZone::Graveyard,
        ZoneKind::Battlefield => HistoryZone::Battlefield,
        ZoneKind::Stack => HistoryZone::Stack,
        ZoneKind::Exile => HistoryZone::Exile,
        ZoneKind::Command => HistoryZone::Command,
        ZoneKind::Ante => HistoryZone::Ante,
    }
}

fn zone_of(query: RulesQuery<'_>, location: ObjectLocation) -> Option<HistoryZone> {
    query
        .active_game()
        .regions
        .get(location.region)
        .map(|region| history_zone(region.kind))
}

fn push(
    query: RulesQuery<'_>,
    game: GameInstanceId,
    object: ObjectReference,
    change: HistoryMove,
    facts: &mut Observations,
) {
    facts.push(
        game,
        HistoryObservation {
            flow: query.address().flow,
            turn: query.active_flow().turn.turn,
            kind: HistoryObservationKind::Moved {
                object: Some(object),
                change: Arc::new(change),
            },
        },
    );
}

/// Copies made on the stack were never cast (rule 707.10). A copy of a
/// card that is actually cast uses a casting method like any other spell.
fn cast_spell(role: &ObjectRole) -> Option<&crate::state::SpellState> {
    let ObjectRole::Spell(spell) = role else {
        return None;
    };
    (spell.cast_via != crate::state::CastMethod::Copy).then_some(spell)
}

fn zone_changes(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    changes: &ZoneChangeBatch,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    let game = changes.game;
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    // Melded cards arrive as one object. Single-successor batches cannot
    // duplicate an arrival, so avoid allocating a tracking set for them.
    let single_successor =
        changes.transitions.len() == 1 && changes.transitions[0].successors.len() <= 1;
    let mut arrived = BTreeSet::new();
    for transition in &changes.transitions {
        let from = zone_of(query, transition.from.location);
        if matches!(
            from,
            Some(HistoryZone::Battlefield | HistoryZone::Graveyard)
        ) {
            departed(query, game, from, transition, facts)?;
        }
        for successor in &transition.successors {
            if successor.object.game != game
                || successor.to.location == transition.from.location
                || query.object(successor.object.id).is_none()
                || (!single_successor && !arrived.insert(successor.object.id))
            {
                continue;
            }
            let object = ObjectReference::Live(successor.object.id);
            let Some(to) = zone_of(query, successor.to.location) else {
                continue;
            };
            let (from, controlled) = match to {
                HistoryZone::Battlefield => (from, true),
                HistoryZone::Stack => {
                    let Some(spell) = cast_spell(&successor.object.role) else {
                        continue;
                    };
                    let another_hand = from == Some(HistoryZone::Hand)
                        && super::cast_origin::outside_hand(
                            query,
                            spell.controller,
                            transition.from.location,
                        );
                    (from.filter(|_| !another_hand), true)
                }
                // A token outside the battlefield is not a card, and ceases
                // to exist (rule 111.7).
                HistoryZone::Graveyard | HistoryZone::Exile => {
                    if successor.object.is_token() {
                        continue;
                    }
                    (from, false)
                }
                // Nothing public arrives in a hidden or a command zone.
                HistoryZone::Library
                | HistoryZone::Hand
                | HistoryZone::Command
                | HistoryZone::Ante => continue,
            };
            let hidden = !controlled && face_down(&successor.object);
            let mut change = if hidden {
                unseen(query, &object)?
            } else {
                characteristics(query, &object)?
            };
            if to == HistoryZone::Stack {
                cast_facts(query, &successor.object, &mut change)?;
            } else if to == HistoryZone::Battlefield {
                change.face_down = face_down(&successor.object);
                moved_traits(query, &object, &mut change)?;
            }
            change.from = from;
            change.to = Some(to);
            if !controlled {
                change.controller = None;
            }
            push(query, game, object, change, facts);
        }
    }
    Ok(())
}

/// One permanent or graveyard card left, however many objects it became. The
/// fact reads it as it last was (rule 603.10a).
fn departed(
    query: RulesQuery<'_>,
    game: GameInstanceId,
    from: Option<HistoryZone>,
    transition: &ZoneTransition,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    // A token is not a card, so none leaves a graveyard (rule 111.7).
    if from == Some(HistoryZone::Graveyard) && transition.last_known.object.is_token() {
        return Ok(());
    }
    let zones = || {
        transition
            .successors
            .iter()
            .filter(|successor| successor.to.location != transition.from.location)
            .filter_map(|successor| zone_of(query, successor.to.location))
    };
    // A move within one zone is not a departure.
    if !transition.successors.is_empty() && zones().next().is_none() {
        return Ok(());
    }
    let to = zones()
        .find(|zone| *zone == HistoryZone::Graveyard)
        .or_else(|| zones().next());
    let object = ObjectReference::LastKnown(transition.last_known.id);
    let mut change = characteristics(query, &object)?;
    change.from = from;
    change.to = to;
    change.departed = true;
    // Only a departure from the battlefield is asked its name.
    if from == Some(HistoryZone::Battlefield) && query.pack.tracks_departed_names() {
        change.cast_names = query
            .object_card_names(&object)
            .ok_or(EngineFault::Characteristics)?;
    }
    change.sacrificed = from == Some(HistoryZone::Battlefield)
        && matches!(
            transition.reason,
            ZoneMoveReason::Sacrifice | ZoneMoveReason::Exploit(_)
        );
    if from == Some(HistoryZone::Graveyard) {
        change.controller = None;
    } else {
        moved_traits(query, &object, &mut change)?;
    }
    push(query, game, object, change, facts);
    Ok(())
}

fn created(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    object: &ObjectState,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    if !matches!(object.role, ObjectRole::Permanent(_)) {
        return Ok(());
    }
    let Some(context) = state.active_or_enclosing_flow(object.game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    if object.location != query.location(ZoneKind::Battlefield, None) {
        return Ok(());
    }
    let reference = ObjectReference::Live(object.id);
    let mut change = characteristics(query, &reference)?;
    change.to = Some(HistoryZone::Battlefield);
    moved_traits(query, &reference, &mut change)?;
    push(query, object.game, reference, change, facts);
    Ok(())
}

/// One declared attacker, as it was declared.
fn attacked(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    attacker: ObjectId,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    let Some(game) = state.objects().get(attacker).map(|object| object.game) else {
        return Ok(());
    };
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let reference = ObjectReference::Live(attacker);
    let mut change = characteristics(query, &reference)?;
    change.attacked = true;
    push(query, game, reference, change, facts);
    Ok(())
}

/// Each damage of one event, with its source as it was.
fn dealt_damage(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    damage: &DamageEvent,
    facts: &mut Observations,
) -> Result<(), EngineFault> {
    for assignment in &damage.assignments {
        for recipient in &assignment.recipients {
            let (game, player, amount) = match *recipient {
                DamageRecipient::Player {
                    game,
                    player,
                    amount,
                } => (game, Some(player), amount),
                DamageRecipient::Object { object, amount } => {
                    let Some(object) = state.objects().get(object) else {
                        continue;
                    };
                    (object.game, None, amount)
                }
            };
            if amount <= GameInt::ZERO {
                continue;
            }
            let Some(context) = state.active_or_enclosing_flow(game) else {
                continue;
            };
            let query = RulesQuery::for_flow(state, context.address(), pack, rules)
                .map_err(|_| EngineFault::ZoneTriggerRegion)?;
            let source = assignment.source.clone();
            let role = &query
                .reference_object(&source)
                .ok_or(EngineFault::Characteristics)?
                .role;
            let permanent = matches!(role, ObjectRole::Permanent(_));
            let spell = matches!(role, ObjectRole::Spell(_));
            // An emblem has no characteristics but its abilities (rule 114.3).
            let mut change = if matches!(role, ObjectRole::Emblem { .. }) {
                unseen(query, &source)?
            } else {
                characteristics(query, &source)?
            };
            change.damage = Some(HistoryDamage {
                combat: assignment.combat,
                amount: amount.get(),
                player,
                permanent,
                spell,
                // The history gives the source its place.
                source: 1,
            });
            push(query, game, source, change, facts);
        }
    }
    Ok(())
}

fn face_down(object: &ObjectState) -> bool {
    object
        .representation
        .card_like()
        .is_some_and(|card| card.face.face_down.is_some())
}

/// An object with no characteristics to read, such as a face-down card
/// outside the battlefield and the stack (rule 406.3).
fn unseen(query: RulesQuery<'_>, object: &ObjectReference) -> Result<HistoryMove, EngineFault> {
    Ok(HistoryMove {
        from: None,
        to: None,
        departed: false,
        card_types: 0,
        supertypes: 0,
        subtypes: SmallVec::new(),
        colors: 0,
        mana_value: 0,
        power: 0,
        toughness: 0,
        token: false,
        attacked: false,
        kindred: false,
        sacrificed: false,
        kicked: false,
        treasure_mana: false,
        face_down: false,
        modified: false,
        keywords: SmallVec::new(),
        cast_names: [None, None],
        damage: None,
        controller: None,
        owner: RuntimeQueries::object_owner(&query, object).ok_or(EngineFault::Characteristics)?,
    })
}

/// Read each positive payment once, irrespective of how many mana its
/// source made. A sacrificed source is read as it last existed (608.2h).
fn spent_from_subtype(
    query: RulesQuery<'_>,
    object: &ObjectState,
    subtype: SubtypeId,
) -> Option<bool> {
    let spell = cast_spell(&object.role)?;
    for paid in &spell.payment.payments {
        if paid.amount <= GameInt::ZERO {
            continue;
        }
        if let crate::state::RulesSource::Object(source) = &paid.source {
            let source = query.as_it_last_was(source)?;
            if query.object_has_subtype_id(&source, subtype)? {
                return Some(true);
            }
        }
    }
    Some(false)
}

/// The first qualifying receipt decides, even if the spell has long since
/// resolved or the granting permanent only recently entered. During a cast
/// inside a resolution the current receipt may still be in flight.
pub(super) fn first_treasure_cast(
    query: RulesQuery<'_>,
    caster: PlayerId,
    spell: ObjectId,
) -> bool {
    for kind in super::turn_history::this_turn(query) {
        let HistoryFactKind::Moved { object, change } = kind else {
            continue;
        };
        if change.to != Some(HistoryZone::Stack)
            || change.departed
            || change.controller != Some(caster)
        {
            continue;
        }
        if object.as_ref() == Some(&ObjectReference::Live(spell)) {
            return change.treasure_mana;
        }
        if change.treasure_mana {
            return false;
        }
    }
    query.pack.treasure_payment.is_some_and(|subtype| {
        query
            .object(spell)
            .and_then(|row| spent_from_subtype(query, row, subtype))
            == Some(true)
    })
}

/// The keywords of a permanent that arrived or left, and whether the one that
/// left was modified. They are kept only for a release that asks for them. The
/// work is linear in the keywords and the attachments of the permanent.
fn moved_traits(
    query: RulesQuery<'_>,
    object: &ObjectReference,
    change: &mut HistoryMove,
) -> Result<(), EngineFault> {
    if !query.pack.keeps_moved_traits() {
        return Ok(());
    }
    let missing = EngineFault::Characteristics;
    change.keywords = match object {
        ObjectReference::Live(id) => query
            .current_characteristics_shared(*id)
            .map_err(|_| missing)?
            .keywords
            .iter()
            .copied()
            .collect(),
        ObjectReference::LastKnown(id) => {
            change.modified = query.object_is_modified(object).ok_or(missing)?;
            let known = query.last_known(*id).ok_or(missing)?;
            known.characteristics.keywords.iter().copied().collect()
        }
    };
    change.keywords.sort_unstable();
    change.keywords.dedup();
    Ok(())
}

/// What only a cast records of its spell (rule 601.2i).
fn cast_facts(
    query: RulesQuery<'_>,
    spell: &ObjectState,
    change: &mut HistoryMove,
) -> Result<(), EngineFault> {
    change.kicked = super::kicker_record::times_kicked(spell) > 0;
    if let Some(treasure) = query.pack.treasure_payment {
        change.treasure_mana =
            spent_from_subtype(query, spell, treasure).ok_or(EngineFault::Characteristics)?;
    }
    change.face_down = face_down(spell);
    if let Some((face, _)) = query.plain_static_free_face(spell.id) {
        change.cast_names = [Some(face.name), None];
        let mut keywords: SmallVec<[_; 4]> = face.keywords.iter().copied().collect();
        keywords.sort_unstable();
        keywords.dedup();
        if crate::state::verifying_memos() {
            let current = query
                .current_characteristics_shared(spell.id)
                .map_err(|_| EngineFault::Characteristics)?;
            let mut slow: SmallVec<[_; 4]> = current.keywords.iter().copied().collect();
            slow.sort_unstable();
            slow.dedup();
            assert_eq!(keywords, slow, "fast static-free cast_facts disagreed");
            assert_eq!(
                Some(change.cast_names),
                query.object_card_names(&ObjectReference::Live(spell.id))
            );
        }
        change.keywords = keywords;
        return Ok(());
    }
    let current = query
        .current_characteristics_shared(spell.id)
        .map_err(|_| EngineFault::Characteristics)?;
    change.cast_names = query
        .object_card_names(&ObjectReference::Live(spell.id))
        .ok_or(EngineFault::Characteristics)?;
    change.keywords = current.keywords.iter().copied().collect();
    change.keywords.sort_unstable();
    change.keywords.dedup();
    Ok(())
}

fn try_fast_static_free_characteristics(
    query: RulesQuery<'_>,
    id: ObjectId,
    object: &ObjectReference,
) -> Option<HistoryMove> {
    use vizier_content_magic::NumberExpr;
    let (face, row) = query.plain_static_free_face(id)?;
    let (controller, is_permanent) = match &row.role {
        ObjectRole::Permanent(perm) => (Some(perm.base_controller), true),
        ObjectRole::Spell(spell) => (Some(spell.controller), false),
        ObjectRole::ZoneCard => (None, false),
        ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return None,
    };
    let (power, toughness) = match (&face.power, &face.toughness) {
        (None, None) => (0, 0),
        (Some(NumberExpr::Constant(p)), Some(NumberExpr::Constant(t))) => {
            if is_permanent {
                let game = query.address().game;
                let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
                    query.magic_state(),
                    game,
                    query.characteristic_rules,
                )?;
                let mut power = *p;
                let mut toughness = *t;
                let ctrl = controller?;
                query.magic_state().with_layer7_anthems(
                    game,
                    query.pack.catalog(),
                    query.characteristic_rules,
                    |anthems| {
                        for anthem in anthems {
                            if anthem.matches(id, ctrl, &face.type_line, face.colors) {
                                power = power.checked_add(anthem.dp)?;
                                toughness = toughness.checked_add(anthem.dt)?;
                            }
                        }
                        Some(())
                    },
                )??;
                for eff in &pt_effects {
                    if eff.target == id {
                        power = power.checked_add(eff.dp)?;
                        toughness = toughness.checked_add(eff.dt)?;
                    }
                }
                (power, toughness)
            } else {
                (*p, *t)
            }
        }
        _ => return None,
    };
    let type_line = &face.type_line;
    let kindred = query
        .pack
        .kindred_type()
        .is_some_and(|kind| type_line.card_types.contains(&kind));
    let mut subtypes = type_line
        .subtypes
        .iter()
        .copied()
        .collect::<SmallVec<[_; 4]>>();
    if subtypes.len() > 1 {
        subtypes.sort_unstable();
        subtypes.dedup();
    }
    let card_types = type_line_region_card_types(query.pack, type_line);
    let mut supertypes = 0;
    if !type_line.supertypes.is_empty() {
        for supertype in Supertype::ALL {
            if query
                .pack
                .supertype_id(supertype)
                .is_some_and(|sup_id| type_line.supertypes.contains(&sup_id))
            {
                supertypes |= supertype_bit(supertype);
            }
        }
    }
    let owner = query.owner(id)?;
    let mana_value = if let Some(info) = query.pack.face_spell_info(face.id)
        && let Some(mv) = info.plain_mana_value
        && match &row.role {
            ObjectRole::Spell(spell) => {
                info.has_fixed_mana_cost && spell.choices.variables.is_empty()
            }
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => true,
        } {
        mv
    } else {
        query
            .object_reference_mana_value(object)
            .map_or(0, crate::state::GameInt::get)
    };
    Some(HistoryMove {
        from: None,
        to: None,
        departed: false,
        card_types,
        supertypes,
        subtypes,
        colors: face.colors.bits(),
        mana_value,
        power,
        toughness,
        token: row.is_token(),
        attacked: false,
        kindred,
        sacrificed: false,
        kicked: false,
        treasure_mana: false,
        face_down: false,
        modified: false,
        keywords: SmallVec::new(),
        cast_names: [None, None],
        damage: None,
        controller,
        owner,
    })
}

/// The public characteristics of `object` now, or as its snapshot keeps them.
/// The caller sets the zones.
pub(super) fn characteristics(
    query: RulesQuery<'_>,
    object: &ObjectReference,
) -> Result<HistoryMove, EngineFault> {
    if let ObjectReference::Live(id) = object
        && let Some(fast) = try_fast_static_free_characteristics(query, *id, object)
    {
        if crate::state::verifying_memos() {
            let slow = characteristics_slow(query, object)?;
            assert_eq!(fast, slow, "fast static-free HistoryMove disagreed");
        }
        return Ok(fast);
    }
    characteristics_slow(query, object)
}

fn characteristics_slow(
    query: RulesQuery<'_>,
    object: &ObjectReference,
) -> Result<HistoryMove, EngineFault> {
    let missing = EngineFault::Characteristics;
    let row = query.reference_object(object).ok_or(missing)?;
    let live_current;
    let current = match object {
        ObjectReference::Live(id) => {
            live_current = query
                .current_characteristics_shared(*id)
                .map_err(|_| missing)?;
            &*live_current
        }
        ObjectReference::LastKnown(id) => &query.last_known(*id).ok_or(missing)?.characteristics,
    };
    let type_line = &current.type_line;
    let kindred = query
        .pack
        .kindred_type()
        .is_some_and(|kind| type_line.card_types.contains(&kind));
    let mut subtypes = type_line
        .subtypes
        .iter()
        .copied()
        .collect::<SmallVec<[_; 4]>>();
    if subtypes.len() > 1 {
        subtypes.sort_unstable();
        subtypes.dedup();
    }
    let card_types = if matches!(row.role, ObjectRole::ZoneCard)
        && let Some(card) = row.representation.card_like()
        && card.copy.is_none()
        && card.face.face_down.is_none()
        && let Some(halves) = card
            .card_definition()
            .and_then(|definition| query.pack.split_halves(definition))
    {
        halves.into_iter().fold(0, |bits, face| {
            query.pack.catalog().face(face).map_or(bits, |face| {
                bits | type_line_region_card_types(query.pack, &face.type_line)
            })
        })
    } else {
        type_line_region_card_types(query.pack, type_line)
    };
    let mut supertypes = 0;
    if !type_line.supertypes.is_empty() {
        for supertype in Supertype::ALL {
            if query
                .pack
                .supertype_id(supertype)
                .is_some_and(|id| type_line.supertypes.contains(&id))
            {
                supertypes |= supertype_bit(supertype);
            }
        }
    }
    Ok(HistoryMove {
        from: None,
        to: None,
        departed: false,
        card_types,
        supertypes,
        subtypes,
        colors: current.colors.bits(),
        mana_value: query
            .object_reference_mana_value(object)
            .map_or(0, crate::state::GameInt::get),
        power: current.power.map_or(0, crate::state::GameInt::get),
        toughness: current.toughness.map_or(0, crate::state::GameInt::get),
        token: row.is_token(),
        attacked: false,
        kindred,
        sacrificed: false,
        kicked: false,
        treasure_mana: false,
        face_down: false,
        modified: false,
        keywords: SmallVec::new(),
        cast_names: [None, None],
        damage: None,
        controller: current.controller,
        owner: RuntimeQueries::object_owner(&query, object).ok_or(missing)?,
    })
}

fn type_line_region_card_types(
    pack: &crate::CardPack,
    line: &vizier_content_magic::TypeLine,
) -> u8 {
    let mut card_types = 0;
    for kind in RegionCardType::ALL {
        if pack
            .region_card_type_id(kind)
            .is_some_and(|id| line.card_types.contains(&id))
        {
            card_types |= kind.runtime_bit();
        }
    }
    card_types
}

fn supertype_bit(supertype: Supertype) -> u8 {
    u8::try_from(supertype.runtime_tag() - 1)
        .ok()
        .and_then(|shift| 1_u8.checked_shl(u32::from(shift)))
        .unwrap_or(0)
}

/// The number `moves` makes from the facts of this turn that it selects and
/// that satisfy `predicate`. The bound is one pass over the facts of the turn.
pub(super) fn count(
    query: RulesQuery<'_>,
    moves: HistoryMoveQuery,
    predicate: Option<&ObjectPredicate>,
    inputs: &[PredicateInput<'_>],
    substitutions: &[TextWordSubstitution],
) -> Option<i64> {
    if moves.event == HistoryEvent::DamageTaken {
        return damage_taken(query, predicate, inputs);
    }
    // The last input of damage to one player is that player.
    let (inputs, damaged) = if let HistoryEvent::DamageDealt { to, .. } = moves.event {
        match to {
            DamagedRole::Anything => (inputs, None),
            DamagedRole::AnyPlayer => (inputs, Some(None)),
            DamagedRole::ThePlayer => {
                let (PredicateInput::Player(player), rest) = inputs.split_last()? else {
                    return None;
                };
                (rest, Some(Some(*player)))
            }
        }
    } else {
        (inputs, None)
    };
    // The last input of an attack on a player is that player.
    let (inputs, attackers) = if moves.event == HistoryEvent::AttackOnPlayer {
        let (PredicateInput::Player(player), rest) = inputs.split_last()? else {
            return None;
        };
        (rest, Some(attackers_of(query, *player)))
    } else {
        (inputs, None)
    };
    // Each selected source and its total.
    let mut sources = BTreeMap::<u32, i64>::new();
    // The last input of a position is its spell, which no predicate reads.
    let (inputs, spell) = if moves.reduction == HistoryReduction::Position {
        let (PredicateInput::Object(spell), rest) = inputs.split_last()? else {
            return None;
        };
        let id = if let ObjectReference::Live(id) = spell {
            *id
        } else {
            query.reference_object(spell)?.id
        };
        (rest, Some(id))
    } else {
        (inputs, None)
    };
    let looks_back = moves.looks_back();
    let mut total = 0_i64;
    let mut greatest = None::<i64>;
    let mut card_types = 0_u8;
    let mut kindred = false;
    let mut facts = super::turn_history::this_turn(query);
    while let Some(kind) = facts.next() {
        let Some((object, change)) = counted_record(moves.event, kind) else {
            continue;
        };
        if !selects(moves.event, looks_back, change) {
            continue;
        }
        if let Some(to) = damaged
            && !change.damage.is_some_and(|damage| {
                damage
                    .player
                    .is_some_and(|player| to.is_none_or(|to| to == player))
            })
        {
            continue;
        }
        if let Some(attackers) = &attackers
            && !object
                .and_then(|object| query.reference_object(object))
                .is_some_and(|row| attackers.contains(&row.id))
        {
            continue;
        }
        // A permanent spell is also named by the permanent it became. The
        // successor test keeps the scan of later facts to that one spell.
        let named = spell.is_some_and(|spell| {
            object.is_some_and(|object| {
                let id = if let ObjectReference::Live(id) = object {
                    Some(*id)
                } else {
                    query.reference_object(object).map(|row| row.id)
                };
                id == Some(spell)
                    || id.and_then(|id| vizier_engine::transition::successor_id(id).ok())
                        == Some(spell)
                        && resolved_permanent(query, object, facts.clone()) == Some(spell)
            })
        });
        if let Some(predicate) = predicate {
            let subject = subject(query, object, change, inputs, &facts);
            let recorded = Recorded {
                query,
                change,
                subject: &subject,
            };
            if !predicate_holds(&recorded, &subject, predicate, inputs, substitutions).ok()? {
                if named {
                    return Some(0);
                }
                continue;
            }
        }
        match moves.reduction {
            HistoryReduction::Count => total = total.checked_add(1)?,
            HistoryReduction::Total(number) => {
                total = total.checked_add(recorded_number(change, number)?)?;
            }
            HistoryReduction::Greatest(number) => {
                let value = recorded_number(change, number)?;
                greatest = Some(greatest.map_or(value, |held| held.max(value)));
            }
            HistoryReduction::CardTypes => {
                card_types |= change.card_types;
                kindred |= change.kindred;
            }
            HistoryReduction::Amount => {
                total = total.checked_add(change.damage?.amount)?;
            }
            HistoryReduction::DistinctSources | HistoryReduction::MostFromOneSource => {
                let damage = change.damage?;
                let dealt = sources.entry(damage.source).or_insert(0);
                *dealt = dealt.checked_add(damage.amount)?;
            }
            HistoryReduction::Position => {
                total = total.checked_add(1)?;
                if named {
                    return Some(total);
                }
            }
        }
    }
    Some(match moves.reduction {
        HistoryReduction::Position => 0,
        HistoryReduction::Count | HistoryReduction::Total(_) | HistoryReduction::Amount => total,
        HistoryReduction::Greatest(_) => greatest.unwrap_or(0),
        HistoryReduction::CardTypes => i64::from(card_types.count_ones()) + i64::from(kindred),
        HistoryReduction::DistinctSources => i64::try_from(sources.len()).ok()?,
        HistoryReduction::MostFromOneSource => sources.values().copied().max().unwrap_or(0),
    })
}

/// The objects that were declared to attack `player` this turn. One pass
/// over the facts of the turn.
fn attackers_of(query: RulesQuery<'_>, player: PlayerId) -> BTreeSet<ObjectId> {
    super::turn_history::this_turn(query)
        .filter_map(|kind| {
            if let HistoryFactKind::Happened { object, happening } = kind
                && *happening == Happening::AttackedPlayer(player)
            {
                query.reference_object(object).map(|row| row.id)
            } else {
                None
            }
        })
        .collect()
}

/// The damage dealt this turn to the object the predicate names (rule 120.3).
/// Removing marked damage keeps the record, and a permanent that left and
/// returned is another object (rule 400.7). One pass over the facts of the turn.
fn damage_taken(
    query: RulesQuery<'_>,
    predicate: Option<&ObjectPredicate>,
    inputs: &[PredicateInput<'_>],
) -> Option<i64> {
    let Some(ObjectPredicate::SameObject(input)) = predicate else {
        return None;
    };
    let Some(PredicateInput::Object(named)) = inputs.get(usize::from(*input)) else {
        return None;
    };
    let named = query.reference_object(named)?.id;
    // The record names a recipient that was live when the damage was dealt.
    // Its identity stays when it leaves (rule 608.2h).
    let identity = |object: &ObjectReference| {
        if let ObjectReference::Live(id) = object {
            return Some(*id);
        }
        query.reference_object(object).map(|row| row.id)
    };
    super::turn_history::this_turn(query).try_fold(0_i64, |total, kind| {
        let HistoryFactKind::Damage {
            recipient: HistoryRecipient::Object(object),
            amount,
            ..
        } = kind
        else {
            return Some(total);
        };
        if identity(object) == Some(named) {
            total.checked_add(amount.get())
        } else {
            Some(total)
        }
    })
}

/// Does the proposed spell share a name with a cast this turn? Only the
/// public spell names survive here, even after a spell leaves the stack.
pub(super) fn name_cast_this_turn(
    query: RulesQuery<'_>,
    name: vizier_content_magic::CardNameId,
) -> bool {
    super::turn_history::this_turn(query).any(|fact| {
        matches!(fact, HistoryFactKind::Moved { change, .. }
            if change.to == Some(HistoryZone::Stack)
                && !change.departed
                && change.cast_names.contains(&Some(name)))
    })
}

/// Whether `caster` has cast, earlier this turn, a spell that the predicate
/// accepts. `own` is the spell that asks, whose fact is not an earlier cast.
/// `None` when a fact cannot answer it. One pass over the
/// facts of the turn.
pub(super) fn cast_earlier(
    query: RulesQuery<'_>,
    caster: PlayerId,
    predicate: Option<&ObjectPredicate>,
    inputs: &[PredicateInput<'_>],
    substitutions: &[TextWordSubstitution],
    own: Option<ObjectId>,
    origin: Option<vizier_rules::CastOrigin>,
) -> Option<bool> {
    use vizier_rules::CastOrigin;
    let mut facts = super::turn_history::this_turn(query);
    while let Some(kind) = facts.next() {
        let HistoryFactKind::Moved { object, change } = kind else {
            continue;
        };
        if change.to != Some(HistoryZone::Stack)
            || change.departed
            || change.attacked
            || change.controller != Some(caster)
            || match origin {
                None => false,
                Some(CastOrigin::Exile) => change.from != Some(HistoryZone::Exile),
                // Another player's hand is recorded as no named origin.
                Some(CastOrigin::OutsideHand) => change.from == Some(HistoryZone::Hand),
                Some(CastOrigin::Hand | CastOrigin::Graveyard) => return None,
            }
        {
            continue;
        }
        if let Some(predicate) = predicate {
            let subject = subject(query, object.as_ref(), change, inputs, &facts);
            let recorded = Recorded {
                query,
                change,
                subject: &subject,
            };
            if !predicate_holds(&recorded, &subject, predicate, inputs, substitutions).ok()? {
                continue;
            }
        }
        // The spell that asks is not an earlier one. A cast during a
        // resolution can have no fact yet, so identity decides, not a count.
        let asking = own.is_some()
            && object
                .as_ref()
                .and_then(|reference| query.reference_object(reference))
                .map(|row| row.id)
                == own;
        if !asking {
            return Some(true);
        }
    }
    Some(false)
}

/// The record that a count of `event` reads in this fact, with the object it
/// is about: a move, or a declaration as an attacker in this combat.
fn counted_record(
    event: HistoryEvent,
    kind: &HistoryFactKind,
) -> Option<(Option<&ObjectReference>, &HistoryMove)> {
    if event == HistoryEvent::CombatAttack {
        let HistoryFactKind::Paired {
            act: PairAct::AttacksThisCombat,
            actor,
            actor_face,
            ..
        } = kind
        else {
            return None;
        };
        return Some((Some(actor), actor_face.as_ref()));
    }
    let HistoryFactKind::Moved { object, change } = kind else {
        return None;
    };
    Some((object.as_ref(), change.as_ref()))
}

/// Whether the query reads this fact.
fn selects(event: HistoryEvent, looks_back: bool, change: &HistoryMove) -> bool {
    match event {
        HistoryEvent::Move { from, to, except } => {
            !change.attacked
                && change.damage.is_none()
                && change.departed == looks_back
                && from.is_none_or(|from| change.from == Some(from))
                && to.is_none_or(|to| change.to == Some(to))
                && except.is_none_or(|except| change.from != Some(except))
        }
        // A token cannot come back onto the battlefield (rule 111.8), so an
        // entry from no zone is its creation.
        HistoryEvent::Creation => {
            !change.attacked
                && !change.departed
                && change.token
                && change.from.is_none()
                && change.to == Some(HistoryZone::Battlefield)
        }
        HistoryEvent::Attack | HistoryEvent::AttackOnPlayer => change.attacked,
        // The record of a declaration in this combat is read by itself.
        HistoryEvent::CombatAttack => true,
        HistoryEvent::Sacrifice => change.sacrificed,
        HistoryEvent::DamageTaken => false,
        HistoryEvent::DamageDealt {
            combat,
            source,
            to: _,
        } => change.damage.is_some_and(|damage| {
            combat.is_none_or(|combat| combat == damage.combat)
                && match source {
                    DamageSourceRole::Any => true,
                    DamageSourceRole::Permanent => damage.permanent,
                    DamageSourceRole::Spell => damage.spell,
                }
        }),
    }
}

/// A record keeps no base numbers, and no catalog reduces them.
fn recorded_number(change: &HistoryMove, number: ObjectNumber) -> Option<i64> {
    Some(match number {
        ObjectNumber::Power => change.power,
        ObjectNumber::Toughness => change.toughness,
        ObjectNumber::PowerPlusToughness => change.power.saturating_add(change.toughness),
        ObjectNumber::ManaValue => change.mana_value,
        ObjectNumber::ColorCount => i64::from(change.colors.count_ones()),
        ObjectNumber::BasePower
        | ObjectNumber::BaseToughness
        | ObjectNumber::CommandZoneCasts
        | ObjectNumber::CastPositionThisTurn
        | ObjectNumber::ControllerGraveyardCardCount
        | ObjectNumber::ToxicValue => {
            return None;
        }
    })
}

/// The permanent that a cast spell became (rule 400.7), read from the facts
/// that follow its cast. Only the last cast before a permanent arrives from the
/// stack can be that spell. A rebuilt game links each older spell of the same
/// card to the permanent too, so the object identity alone is no proof.
pub(super) fn resolved_permanent<'a>(
    query: RulesQuery<'_>,
    spell: &ObjectReference,
    later: impl Iterator<Item = &'a HistoryFactKind>,
) -> Option<ObjectId> {
    let row = query.reference_object(spell)?;
    if matches!(row.role, ObjectRole::Permanent(_)) {
        return None;
    }
    let successor = |id| vizier_engine::transition::successor_id(id).ok();
    let permanent = successor(row.id)?;
    for kind in later {
        let HistoryFactKind::Moved {
            object: Some(object),
            change,
        } = kind
        else {
            continue;
        };
        let Some(moved) = query.reference_object(object).map(|row| row.id) else {
            continue;
        };
        if change.departed {
            continue;
        }
        if change.to == Some(HistoryZone::Stack)
            && (moved == permanent || successor(moved) == Some(permanent))
        {
            return None;
        }
        if change.to == Some(HistoryZone::Battlefield) && moved == permanent {
            return (change.from == Some(HistoryZone::Stack)).then_some(permanent);
        }
    }
    None
}

/// The reference the identity atoms compare. An object input that names the
/// fact's object stands for it: the same incarnation, or for a spell the
/// permanent it became, so "another spell" excludes the spell that became the
/// source.
fn subject<'a>(
    query: RulesQuery<'_>,
    object: Option<&ObjectReference>,
    change: &HistoryMove,
    inputs: &[PredicateInput<'_>],
    later: &(impl Iterator<Item = &'a HistoryFactKind> + Clone),
) -> ObjectReference {
    // An input can name an object that has left, by the identity it had then
    // (rule 608.2h).
    let id = |reference: &ObjectReference| {
        if let ObjectReference::Live(id) = reference {
            return Some(*id);
        }
        query.reference_object(reference).map(|row| row.id)
    };
    let recorded = object.and_then(id);
    let cast = change.to == Some(HistoryZone::Stack);
    let became = |object| resolved_permanent(query, object, later.clone());
    for input in inputs {
        let PredicateInput::Object(other) = input else {
            continue;
        };
        let (Some(recorded), Some(named)) = (recorded, id(other)) else {
            continue;
        };
        if recorded == named || (cast && object.and_then(became) == Some(named)) {
            return (*other).clone();
        }
    }
    // A fact that names no object is no input's object.
    object
        .cloned()
        .unwrap_or(ObjectReference::Live(ObjectId::from_parts(
            u32::MAX,
            u32::MAX,
        )))
}

/// Whether this turn `object` took one side of an act with a partner that the
/// test accepts. The partner is read from the face that the act recorded, and
/// an object input that names it stands for it. One pass over the facts of
/// the turn.
pub(super) fn acted_with(
    query: RulesQuery<'_>,
    object: &ObjectReference,
    (act, role): (PairAct, PairRole),
    inputs: &[PredicateInput<'_>],
    test: &mut super::evaluator::PartnerTest<'_>,
) -> Option<Result<bool, super::evaluator::EvaluationError>> {
    let id = query.reference_object(object)?.id;
    let facts = super::turn_history::this_turn(query);
    for kind in facts.clone() {
        let HistoryFactKind::Paired {
            act: recorded_act,
            actor,
            object: acted_on,
            actor_face,
            object_face,
        } = kind
        else {
            continue;
        };
        let (own, partner, face) = match role {
            PairRole::Actor => (actor, acted_on, object_face),
            PairRole::Object => (acted_on, actor, actor_face),
        };
        if !act.accepts(*recorded_act) || query.reference_object(own).map(|row| row.id) != Some(id)
        {
            continue;
        }
        let subject = subject(query, Some(partner), face, inputs, &facts);
        let recorded = Recorded {
            query,
            change: face,
            subject: &subject,
        };
        match test(&recorded, &subject) {
            Ok(false) => {}
            other => return Some(other),
        }
    }
    Some(Ok(false))
}

/// The characteristics of one recorded move. Every other query is unknown, so
/// a predicate cannot read past the fact.
struct Recorded<'a> {
    query: RulesQuery<'a>,
    change: &'a HistoryMove,
    /// The recorded object, as the predicate names it.
    subject: &'a ObjectReference,
}

impl RuntimeQueries for Recorded<'_> {
    fn object_has_any_region_card_type(
        &self,
        _: &ObjectReference,
        types: &[RegionCardType],
    ) -> Option<bool> {
        Some(
            types
                .iter()
                .any(|kind| self.change.card_types & kind.runtime_bit() != 0),
        )
    }
    fn object_has_supertype(&self, _: &ObjectReference, supertype: Supertype) -> Option<bool> {
        Some(self.change.supertypes & supertype_bit(supertype) != 0)
    }
    fn object_has_any_colors(&self, _: &ObjectReference, colors: ColorSet) -> Option<bool> {
        Some(if colors.bits() == 0 {
            self.change.colors == 0
        } else {
            self.change.colors & colors.bits() != 0
        })
    }
    // The names of the recorded spell, against those of an object that exists
    // or is known as it last was (rules 201.2a and 608.2h).
    fn object_shared_values(
        &self,
        object: &ObjectReference,
        quality: SharedQuality,
    ) -> Option<Vec<QualityValue>> {
        if object != self.subject {
            return self.query.object_shared_values(object, quality);
        }
        (quality == SharedQuality::Of(ObjectQuality::Name)).then(|| {
            let names = self.change.cast_names.iter().flatten();
            names.copied().map(QualityValue::Name).collect()
        })
    }
    fn object_is_modified(&self, _: &ObjectReference) -> Option<bool> {
        Some(self.change.modified)
    }
    // The record keeps these for a cast, and for a permanent that arrived or
    // left when a count of the release asks for them.
    fn object_has_keyword(&self, _: &ObjectReference, keyword: GrantedKeyword) -> Option<bool> {
        let id = self
            .query
            .pack
            .catalog()
            .registries
            .keywords
            .id_for(keyword.oracle_name());
        Some(id.is_some_and(|id| self.change.keywords.contains(&id)))
    }
    fn object_has_state(&self, _: &ObjectReference, fact: ObjectStateFact) -> Option<bool> {
        if fact == ObjectStateFact::Kicked {
            return Some(self.change.kicked);
        }
        (fact == ObjectStateFact::FaceDown).then_some(self.change.face_down)
    }
    fn object_has_subtype_id(&self, _: &ObjectReference, subtype: SubtypeId) -> Option<bool> {
        Some(self.change.subtypes.binary_search(&subtype).is_ok())
    }
    fn resolve_card_name(
        &self,
        hash: vizier_core::Hash256,
    ) -> Option<vizier_content_magic::CardNameId> {
        RuntimeQueries::resolve_card_name(&self.query, hash)
    }
    // The names of the spell as it was cast; a face-down spell had none
    // (rules 201.2a and 708.2a).
    fn object_has_card_name(
        &self,
        _: &ObjectReference,
        name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        Some(self.change.cast_names.contains(&Some(name)))
    }
    fn object_has_subtype(&self, object: &ObjectReference, subtype: &str) -> Option<bool> {
        self.query
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(subtype)
            .map_or(Some(false), |id| self.object_has_subtype_id(object, id))
    }
    fn object_mana_value(&self, _: &ObjectReference) -> Option<i64> {
        Some(self.change.mana_value)
    }
    fn object_power(&self, _: &ObjectReference) -> Option<i64> {
        Some(self.change.power)
    }
    fn object_toughness(&self, _: &ObjectReference) -> Option<i64> {
        Some(self.change.toughness)
    }
    fn object_is_token(&self, _: &ObjectReference) -> Option<bool> {
        Some(self.change.token)
    }
    fn object_controller(&self, _: &ObjectReference) -> Option<PlayerId> {
        self.change.controller
    }
    fn object_owner(&self, _: &ObjectReference) -> Option<PlayerId> {
        Some(self.change.owner)
    }
    fn players_are_opponents(&self, left: PlayerId, right: PlayerId) -> Option<bool> {
        Some(self.query.players_are_opponents(left, right))
    }
    fn region(&self, _: RegionKind, _: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }
    fn target_is_legal(&self, _: u32, _: &TargetRef) -> bool {
        false
    }
    fn target_owner(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        self.query.players_of_the_game()
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        Vec::new()
    }
    fn object_chosen_basic_land_type(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_characteristic_count(&self, _: &ObjectReference, _: i64) -> Option<i64> {
        None
    }
    fn player_life_total(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn controlled_basic_land_count(&self, _: PlayerId, _: BasicLandType) -> Option<i64> {
        None
    }
    fn player_damage_this_turn(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn object_counter_count(&self, _: &TargetRef, _: i64) -> Option<i64> {
        None
    }
    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }
    fn target_controller(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn target_power(&self, _: &TargetRef) -> Option<i64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{ObjectReference, PlayerId, ZoneKind, characteristics, characteristics_slow};
    use crate::game::{graveyard_spell_permission, play_permission, test_support};
    use crate::{MagicEngine, PuzzleCard, PuzzleSetup};
    use vizier_core::MatchId;

    #[test]
    fn cast_position_follows_the_stack_incarnation_across_recasts() {
        use super::{ObjectPredicate, ObjectRole, cast_spell, predicate_holds};
        use crate::MagicCommand;
        use crate::state::CastMethod;
        use vizier_rules::{IntegerComparison, ObjectNumber};

        let source = include_str!("../../tests/printed_recipient_roots/second_guess.jsonl");
        let oracle = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
        let vanilla = source.lines().find(|row| row.contains(oracle)).unwrap();
        assert!(!test_support::node_fixture_pack(vanilla).tracks_moves());
        let pack = test_support::node_fixture_pack(source);
        assert!(pack.tracks_moves());
        let player = PlayerId(1);
        let card = PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: player,
            zone: ZoneKind::Hand,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([137; 16]),
            [137; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![card],
            },
        )
        .unwrap();
        let mut driver = test_support::Driver::new();
        driver.enter_main(&mut engine);
        let second = ObjectPredicate::Compare {
            number: ObjectNumber::CastPositionThisTurn,
            comparison: IntegerComparison::Equal,
            value: 2,
        };
        let holds = |engine: &MagicEngine, id| {
            predicate_holds(
                &engine.rules_query(),
                &ObjectReference::Live(id),
                &second,
                &[],
                &[],
            )
            .unwrap()
        };
        let mut previous = None;
        for place in 1..=3 {
            let object = test_support::object_in(&engine, Some(player), ZoneKind::Hand, oracle);
            driver.commit(&mut engine, player, MagicCommand::CastSpell { object });
            let spell = test_support::object_in(&engine, None, ZoneKind::Stack, oracle);
            assert_eq!(holds(&engine, spell), place == 2);
            if let Some(old) = previous {
                assert_ne!(old, spell);
                assert!(!holds(&engine, old));
            }
            let mut role = engine.rules_query().object(spell).unwrap().role.clone();
            assert!(cast_spell(&role).is_some());
            let ObjectRole::Spell(copy) = &mut role else {
                panic!("expected spell");
            };
            copy.cast_via = CastMethod::Copy;
            assert!(cast_spell(&role).is_none());
            if place == 3 {
                driver.checkpoint(&engine);
                driver.resolve(&mut engine);
                break;
            }
            previous = Some(spell);
            driver.resolve(&mut engine);
            let permanent = test_support::object_in(&engine, None, ZoneKind::Battlefield, oracle);
            assert!(!holds(&engine, permanent));
            test_support::move_to_zone(
                &mut engine,
                permanent,
                ZoneKind::Hand,
                Some(player),
                ObjectRole::ZoneCard,
                driver.next_command,
            );
            driver.next_command += 1;
        }
    }

    #[test]
    fn graveyard_cards_keep_their_own_characteristics_and_permissions() {
        let pack = test_support::supported_playtest_pack();
        let player = PlayerId(1);
        let card = |name, zone| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: player,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let setup = PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card("Scathe Zombies", ZoneKind::Battlefield),
                card("Forest", ZoneKind::Battlefield),
                card("Sandman, Shifting Scoundrel", ZoneKind::Graveyard),
                card("Scathe Zombies", ZoneKind::Graveyard),
                card("Gravecrawler", ZoneKind::Graveyard),
                card("Clamorous Ironclad", ZoneKind::Graveyard),
                card("Changeling Outcast", ZoneKind::Graveyard),
            ],
        };
        let engine = MagicEngine::new_puzzle(MatchId([73; 16]), [73; 32], pack, &setup).unwrap();
        let query = engine.rules_query();
        assert!(query.has_static_free_battlefield());
        let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(player)));
        let find = |name| {
            let definition = engine.card_pack().id_for_name(name).unwrap();
            *graveyard
                .iter()
                .find(|&&id| engine.card_definition(id) == Some(definition))
                .unwrap()
        };
        for &id in graveyard {
            let object = ObjectReference::Live(id);
            assert_eq!(
                characteristics(query, &object).unwrap(),
                characteristics_slow(query, &object).unwrap()
            );
        }
        let sandman = ObjectReference::Live(find("Sandman, Shifting Scoundrel"));
        let history = characteristics(query, &sandman).unwrap();
        assert_eq!((history.power, history.toughness), (1, 1));
        let ordinary = find("Scathe Zombies");
        assert!(query.plain_static_free_face(ordinary).is_some());
        assert!(play_permission::no_graveyard_permission(&engine, ordinary));
        let crawler = find("Gravecrawler");
        assert!(!play_permission::no_graveyard_permission(&engine, crawler));
        assert!(graveyard_spell_permission::can_start(
            &engine,
            player,
            crawler,
            false,
            &crate::state::StackChoices::default()
        ));
    }
}
