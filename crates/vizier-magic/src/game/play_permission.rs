//! Static permissions to play a card from a zone that carry the shared
//! object predicate (rules 116.2a, 305.1 and 601.3).
//!
//! A permission changes only where a card can be played from. Its costs,
//! timing and land play count are those of any other play. A limited use
//! belongs to one ability of one object (rule 400.7) and takes the receipt of
//! `graveyard_spell_permission`.
//!
//! A predicate reads the current characteristics of the shown face or the
//! printed values of a different face. Each live grant can bind its own
//! source's entry choice (rules 601.3e and 607.2d).
//!
//! Work for one card of a graveyard or library: one pass over the
//! battlefield's permanents, one over the active effects and one over the
//! card's abilities, then one predicate per permission found. A card in exile takes one lookup in the
//! record holders, which are found once per state in one pass over the
//! permanents and the entries of their records. A card in no zone that a
//! permission can name takes neither.

#![forbid(clippy::wildcard_enum_match_arm)]

#[path = "play_permission_records.rs"]
pub(crate) mod records_view;
#[path = "play_permission_timed.rs"]
pub(in crate::game) mod timed;

use std::sync::Arc;

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityZone, AdditionalCostDefinition, CardDefId, FaceDefId,
    ProgramId, StaticPlayPermission, contributed_play_permissions, decode_static_play_permissions,
    has_static_play_permission,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    EntryTerm, GrantMana, PlayActions, PlayFrequency, PlayPermission, PlayPermissionCards,
    PlayTerms, PlayWindow, PlayZone, RecordOwner,
};

use super::MagicEngine;
use super::cost_spell_filter::PermissionFilter;
use super::evaluator::PredicateInput;
use super::graveyard_spell_permission::{GrantKey, recipient_spent, spent};
use super::payment_memo::{self, PermissionKind, RecordHolders};
use crate::state::{
    EffectId, EffectKind, ObjectReference, ObjectRole, RuleQueryKind, StackChoices,
    TextWordSubstitution, TypedValue, ZoneKind, exile_record,
};
use crate::{CardPack, SemanticReferenceGraph};

/// The permissions that allow one cast.
#[derive(Debug, Default)]
pub(super) struct Grants {
    /// Some permission without terms has no use limit, so the cast consumes
    /// nothing.
    pub unlimited: bool,
    /// The unused limited permissions without terms.
    pub once: Vec<GrantKey>,
    /// The effects of the limited permissions that a resolution gave. They
    /// are alike, so together they are one permission.
    pub timed: Vec<EffectId>,
    /// The permissions that state terms or add a cost.
    pub termed: Vec<Termed>,
}

/// One permission that changes the cast it allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Termed {
    pub key: GrantKey,
    pub terms: PlayTerms,
}

impl Grants {
    /// The permission whose terms the cast takes. A permission without terms
    /// is preferred, because it asks nothing more of the player.
    pub fn termed_only(&self) -> Option<Termed> {
        match self.termed.as_slice() {
            [only] if !self.unlimited && self.once.is_empty() && self.timed.is_empty() => {
                Some(*only)
            }
            _ => None,
        }
    }

    /// Whether the cast has one permission to use.
    pub fn allows_one(&self) -> bool {
        self.unlimited
            || self.once.len() + self.termed.len() + usize::from(!self.timed.is_empty()) == 1
    }

    /// Whether these permissions let the player announce the cast: one of
    /// them serves, or the player chooses between limited permissions of
    /// different abilities (rule 601.2b). The effects of resolutions have no
    /// ability to choose.
    pub fn keeps_the_mana_cost(&self, pack: &CardPack) -> bool {
        self.unlimited
            || !self.once.is_empty()
            || !self.timed.is_empty()
            || self.termed.iter().any(|termed| {
                !termed.terms.life
                    && !termed.terms.free
                    && priced(pack, termed.key.ability).is_none()
            })
    }

    pub fn allows_cast(&self) -> bool {
        self.allows_one() || self.timed.is_empty() && self.once.len() + self.termed.len() > 1
    }
}

/// The permission rows of one ability, each with its program.
fn rows<'a>(
    pack: &'a CardPack,
    ability: &'a AbilityDefinition,
) -> impl Iterator<Item = (ProgramId, StaticPlayPermission<'a>)> {
    ability
        .programs
        .continuous
        .iter()
        .filter_map(move |id| {
            let program = pack.catalog().program(*id)?;
            has_static_play_permission(program)
                .then(|| decode_static_play_permissions(program))
                .flatten()
                .map(|rows| (*id, rows))
        })
        .flat_map(|(id, rows)| rows.into_iter().map(move |row| (id, row)))
}

fn functions_in(ability: &AbilityDefinition, zone: AbilityZone) -> bool {
    ability
        .active_zones
        .zones
        .iter()
        .any(|active| *active == zone || *active == AbilityZone::Any)
}

/// A graveyard card may grant its own permission (rule 113.6). Exclude
/// grants from effects and command sources as well as battlefield sources.
pub(super) fn no_graveyard_permission(engine: &MagicEngine, card: ObjectId) -> bool {
    let query = engine.rules_query();
    !query.has_effects()
        && query.plain_static_free_face(card).is_some_and(|(face, _)| {
            engine
                .pack
                .face_spell_info(face.id)
                .is_some_and(|info| !info.has_play_permission)
        })
        && super::triggers::step_sources::command_zone(query)
            .next()
            .is_none()
}

/// The permissions of the emblems of `player`. An emblem's permission states
/// no condition and no use limit. Work: linear in the emblems and their
/// abilities.
fn emblem_rows(
    engine: &MagicEngine,
    player: PlayerId,
) -> impl Iterator<Item = (ObjectId, AbilityDefId, StaticPlayPermission<'_>)> {
    let query = engine.rules_query();
    let pack: &CardPack = &engine.pack;
    super::triggers::step_sources::command_zone(query)
        .filter_map(move |source| {
            let (controller, definition) = super::variant_deck::command_source(query, source)?;
            (controller == player).then_some((source, definition))
        })
        .flat_map(move |(emblem, definition)| {
            pack.default_face(definition)
                .into_iter()
                .flat_map(|face| face.abilities.iter())
                .filter_map(move |id| pack.catalog().ability(*id))
                .filter(|ability| emblem_permits(ability))
                .flat_map(move |ability| {
                    rows(pack, ability).map(move |(_, row)| (emblem, ability.id, row))
                })
        })
}

fn emblem_permits(ability: &AbilityDefinition) -> bool {
    functions_in(ability, AbilityZone::Command) && ability.programs.condition.is_none()
}

/// The program that a use of a limited permission of `ability` records.
pub(super) fn limited_program(pack: &CardPack, ability: AbilityDefId) -> Option<ProgramId> {
    let ability = pack.catalog().ability(ability)?;
    rows(pack, ability)
        .find(|(_, row)| row.permission.frequency == PlayFrequency::OnceEachTurn)
        .map(|(id, _)| id)
}

/// The zone of `card` that a permission of `player` can name.
fn zone_of(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> Option<PlayZone> {
    let query = engine.rules_query();
    let object = query.object(card)?;
    if !matches!(object.role, ObjectRole::ZoneCard) {
        return None;
    }
    if object.location == query.location(ZoneKind::Library, Some(player)) {
        return super::library_top_permission::is_top(engine, player, card)
            .then_some(PlayZone::LibraryTop);
    }
    if object.location == query.location(ZoneKind::Graveyard, Some(player)) {
        Some(PlayZone::Graveyard)
    } else if object.location == query.location(ZoneKind::Exile, None) {
        // A card's own permission is its owner's. A permission of another
        // object can name a card of any owner.
        Some(PlayZone::Exile)
    } else {
        None
    }
}

/// Whether a permission that casts `card` lets `player` cast this face of it
/// as though it had flash (rules 601.3b and 702.8a).
pub(super) fn flashes(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: FaceDefId,
) -> bool {
    let Some(zone) = zone_of(engine, player, card) else {
        return false;
    };
    live(engine, player, card, zone, |permission| {
        permission.actions == PlayActions::SpellsAsFlash
    })
    .iter()
    .any(|permission| {
        accepts(
            engine,
            card,
            face,
            &std::collections::BTreeMap::new(),
            permission,
        )
    })
}

/// The records accessible to `player`, indexed by exiled incarnation. A
/// shared permission applies only to the active player, including on turns
/// of opponents of the permanent's controller.
fn record_holders(engine: &MagicEngine, player: PlayerId) -> Arc<RecordHolders> {
    if let Some(found) = payment_memo::record_holders(&engine.state, player) {
        return found;
    }
    let pack: &CardPack = &engine.pack;
    let catalog = pack.catalog();
    let names_record = |ability: &AbilityDefinition| {
        rows(pack, ability)
            .any(|(_, row)| matches!(row.permission.cards, PlayPermissionCards::ExiledWith(_)))
    };
    let mut holders = RecordHolders::new();
    for source in engine
        .static_ability_source_candidates(names_record)
        .sources
    {
        let Ok(current) = engine.current_characteristics_shared(source) else {
            continue;
        };
        if !current
            .abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
            .any(|ability| {
                rows(pack, ability).any(|(_, row)| {
                    matches!(row.permission.cards, PlayPermissionCards::ExiledWith(_))
                        && if row.permission.window == PlayWindow::EachPlayersTurn {
                            engine.active_player() == Some(player)
                        } else {
                            current.controller == Some(player)
                        }
                })
            })
        {
            continue;
        }
        for card in exile_record::cards(&engine.state, &ObjectReference::Live(source)) {
            // A player may play a card that is face down in exile only if
            // they may look at it (rule 406.3b).
            let query = engine.rules_query();
            let hidden = query
                .object(card)
                .and_then(|row| row.representation.card_like())
                .is_none_or(|card| card.face.face_down.is_some());
            if !hidden || query.object_knowledge(player, card).0 != 0 {
                holders.entry(card).or_default().push(source);
            }
        }
    }
    let holders = Arc::new(holders);
    payment_memo::remember_record_holders(&engine.state, player, Arc::clone(&holders));
    holders
}

/// Whether a permission of another object names the exiled `card`: through an
/// exile record, or through a counter on the card.
pub(super) fn records(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> bool {
    record_holders(engine, player).contains_key(&card)
        || timed::records(engine, player, card)
        || marked::may_name(engine.rules_query(), card)
            && live(engine, player, card, PlayZone::Exile, |_| true)
                .iter()
                .any(|permission| marked::is_mark(permission.row.permission.cards))
}

/// How mana can be spent to cast `card` under the permissions for an exile
/// record that name it (rule 609.4b).
pub(super) fn record_mana(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> GrantMana {
    if zone_of(engine, player, card) != Some(PlayZone::Exile) {
        return GrantMana::Normal;
    }
    let Some(face) = announced_face(engine, card, false) else {
        return GrantMana::Normal;
    };
    live(
        engine,
        player,
        card,
        PlayZone::Exile,
        PlayPermission::spells,
    )
    .iter()
    .filter(|permission| {
        let cards = permission.row.permission.cards;
        (matches!(cards, PlayPermissionCards::ExiledWith(_)) || marked::is_mark(cards))
            && !used_up(engine, player, permission)
            && accepts(
                engine,
                card,
                face,
                &std::collections::BTreeMap::new(),
                permission,
            )
    })
    .map(|permission| permission.row.permission.terms.mana)
    .max()
    .unwrap_or(GrantMana::Normal)
}

struct Live<'a> {
    source: ObjectId,
    /// `None` is a permission that a resolution gave for a time. It has no
    /// terms of an ability.
    ability: Option<AbilityDefId>,
    /// The effect of such a permission with a use limit.
    limited: Option<EffectId>,
    row: StaticPlayPermission<'a>,
    /// Text changes to the source's color words (rule 612.2).
    substitutions: Vec<TextWordSubstitution>,
}

/// Every permission that now names `card`'s zone and its action, before its
/// predicate. A condition that cannot be read permits nothing.
fn live(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    zone: PlayZone,
    action: impl Fn(PlayPermission) -> bool,
) -> Vec<Live<'_>> {
    let query = engine.rules_query();
    let pack: &CardPack = &engine.pack;
    let catalog = pack.catalog();
    let own_turn = engine.active_player() == Some(player);
    let applies = |permission: PlayPermission, cards: PlayPermissionCards| {
        permission.cards == cards
            && permission.zone == zone
            && action(permission)
            && (permission.window == PlayWindow::AnyTurn || own_turn)
    };
    let mut found = Vec::new();
    // In exile a permission of another object names the cards of its record,
    // or the cards with a counter.
    let mut of_permanents = |sources: &[ObjectId], names: &dyn Fn(PlayPermissionCards) -> bool| {
        for &source in sources {
            let Ok(current) = engine.current_characteristics_shared(source) else {
                continue;
            };
            let controlled = current.controller == Some(player);
            if !controlled && (zone != PlayZone::Exile || !own_turn) {
                continue;
            }
            for ability in current
                .abilities
                .iter()
                .filter_map(|id| catalog.ability(*id))
                .filter(|ability| functions_in(ability, AbilityZone::Battlefield))
            {
                for (_, row) in rows(pack, ability) {
                    if (controlled || row.permission.window == PlayWindow::EachPlayersTurn)
                        && names(row.permission.cards)
                        && applies(row.permission, row.permission.cards)
                        && marked::names_card(query, player, card, &row)
                        && query
                            .static_guard_holds(source, ability.programs.condition)
                            .is_ok_and(|holds| holds)
                    {
                        found.push(Live {
                            source,
                            ability: Some(ability.id),
                            limited: None,
                            row,
                            substitutions: current.text_substitutions.clone(),
                        });
                    }
                }
            }
        }
    };
    let on_battlefield = || {
        payment_memo::permission_sources(engine, PermissionKind::Play, || {
            engine
                .static_ability_source_candidates(|ability| {
                    ability
                        .programs
                        .continuous
                        .iter()
                        .filter_map(|id| catalog.program(*id))
                        .any(has_static_play_permission)
                })
                .sources
        })
    };
    if zone == PlayZone::Exile {
        if let Some(holders) = record_holders(engine, player).get(&card) {
            of_permanents(holders, &|cards| {
                matches!(cards, PlayPermissionCards::ExiledWith(_))
            });
        }
        if marked::may_name(query, card) {
            of_permanents(&on_battlefield(), &marked::is_mark);
        }
    } else {
        of_permanents(&on_battlefield(), &|cards| {
            cards == PlayPermissionCards::ZoneCards
        });
    }
    let named = PlayPermissionCards::ZoneCards;
    // An emblem's permission functions in the command zone (rule 114.4).
    if zone != PlayZone::Exile {
        for (emblem, ability, row) in emblem_rows(engine, player) {
            if applies(row.permission, named) {
                found.push(Live {
                    source: emblem,
                    ability: Some(ability),
                    limited: None,
                    row,
                    substitutions: Vec::new(),
                });
            }
        }
    }
    found.extend(timed::rows(engine, player, card, zone, |row, cards| {
        applies(row.permission, cards)
    }));
    found.retain(|permission| {
        if let PlayPermissionCards::ExiledWith(owner) = permission.row.permission.cards
            && !owner_allows(owner, player, query.owner(card))
        {
            return false;
        }
        arrival::names_card(query, card, &permission.row)
    });
    // The card's own permission functions in the zone it names (rule 113.6).
    if query.owner(card) != Some(player) {
        return found;
    }
    let own_zone = match zone {
        PlayZone::Graveyard => AbilityZone::Graveyard,
        PlayZone::Exile => AbilityZone::Exile,
        PlayZone::LibraryTop | PlayZone::GraveyardOrExile => return found,
    };
    let Ok(current) = engine.current_characteristics_shared(card) else {
        return found;
    };
    for ability in current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .filter(|ability| functions_in(ability, own_zone))
    {
        for (_, row) in rows(pack, ability) {
            if applies(row.permission, PlayPermissionCards::OwnCard)
                && query
                    .static_zone_guard_holds(card, ability.programs.condition)
                    .is_ok_and(|holds| holds)
            {
                found.push(Live {
                    source: card,
                    ability: Some(ability.id),
                    limited: None,
                    row,
                    substitutions: Vec::new(),
                });
            }
        }
    }
    found
}

/// Ownership belongs to the card, independent of the controller of the
/// source and of the spell it becomes (rules 108.3 and 112.2).
fn owner_allows(owner: RecordOwner, player: PlayerId, card_owner: Option<PlayerId>) -> bool {
    match owner {
        RecordOwner::Any => true,
        RecordOwner::Permitted => card_owner == Some(player),
        RecordOwner::NotPermitted => card_owner.is_some_and(|other| other != player),
    }
}

fn accepts(
    engine: &MagicEngine,
    card: ObjectId,
    face: FaceDefId,
    variables: &std::collections::BTreeMap<crate::state::VariableId, crate::state::GameInt>,
    permission: &Live<'_>,
) -> bool {
    let row = &permission.row;
    marked::face_predicate(row).is_none_or(|predicate| {
        let query = engine.rules_query();
        let source = row.binds_source.then(|| {
            let choice = query.object(permission.source).and_then(|object| {
                crate::state::characteristics::entry_choice(
                    query.magic_state(),
                    object,
                    vizier_rules::EntryValueKind::CreatureType,
                )
            });
            let subtype = if let Some(TypedValue::CreatureType(subtype)) = choice {
                Some(*subtype)
            } else {
                None
            };
            PredicateInput::SourceCreatureType(subtype)
        });
        super::cost_spell_filter::face_matches(
            &engine.pack,
            Some((query, card)),
            face,
            variables,
            PermissionFilter {
                predicate,
                words: row.words,
                substitutions: &permission.substitutions,
                source,
            },
        )
    })
}

/// Whether a permission lets `player` cast the card for its mana cost, which
/// an alternative cost can then take the place of (rule 118.9a).
pub(super) fn casts_for_the_mana_cost(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
) -> bool {
    announced_face(engine, card, false).is_some_and(|face| {
        let announced = StackChoices::default();
        cast_grants(engine, player, card, face, &announced).keeps_the_mana_cost(&engine.pack)
            || super::library_top_permission::is_top(engine, player, card)
                && super::library_top_permission::type_permission_allows(engine, player, card, face)
    })
}

/// Whether a permission of an ability names no kind of card and lets `player`
/// cast this card from where it is. `unlimited` asks for one without a limit
/// on its uses.
pub(super) fn names_no_kind(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    unlimited: bool,
) -> bool {
    zone_of(engine, player, card).is_some_and(|zone| {
        live(engine, player, card, zone, PlayPermission::spells)
            .iter()
            .any(|permission| {
                marked::face_predicate(&permission.row).is_none()
                    && (!unlimited
                        || permission.row.permission.frequency == PlayFrequency::Unlimited)
                    && !permission.row.permission.terms.life
                    && !permission.row.permission.terms.free
                    && permission
                        .ability
                        .is_none_or(|ability| priced(&engine.pack, ability).is_none())
            })
    })
}

/// The face that a cast of `card` announces.
pub(super) fn announced_face(
    engine: &MagicEngine,
    card: ObjectId,
    back: bool,
) -> Option<FaceDefId> {
    let definition = engine.card_definition(card)?;
    if back {
        return engine.pack.cast_back_face(definition);
    }
    if engine.chose_adventure_face(card) {
        return super::adventure_layout::spell_face(&engine.pack, definition);
    }
    engine.selected_spell_face(card).or_else(|| {
        engine
            .rules_query()
            .object(card)
            .and_then(|row| row.representation.card_like())
            .map(|card| card.face.face)
    })
}

/// The permissions that allow `player` to cast `face` of `card` from the zone
/// it is in.
pub(super) fn cast_grants(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: FaceDefId,
    choices: &StackChoices,
) -> Grants {
    let mut grants = Grants::default();
    // A land is never cast (rule 305.1).
    if engine.pack.is_land_face(face) {
        return grants;
    }
    let Some(zone) = zone_of(engine, player, card) else {
        return grants;
    };
    for permission in live(engine, player, card, zone, PlayPermission::spells) {
        if choices.waiver_declined && permission.row.permission.terms.free {
            continue;
        }
        if !accepts(engine, card, face, &choices.variables, &permission) {
            continue;
        }
        let Some(ability) = permission.ability else {
            match permission.limited {
                Some(effect) => grants.timed.push(effect),
                None => grants.unlimited = true,
            }
            continue;
        };
        let unlimited = permission.row.permission.frequency == PlayFrequency::Unlimited;
        let key = GrantKey {
            source: permission.source,
            ability,
            player,
        };
        if !unlimited && spent(engine.rules_query(), key) {
            continue;
        }
        let terms = permission.row.permission.terms;
        let adds = engine
            .pack
            .catalog()
            .ability(ability)
            .is_some_and(|ability| !ability.additional_costs.is_empty());
        let gift = super::play_rider::has(&engine.pack, ability);
        if gift || terms != PlayTerms::NORMAL || adds || priced(&engine.pack, ability).is_some() {
            grants.termed.push(Termed { key, terms });
        } else if unlimited {
            grants.unlimited = true;
        } else {
            grants.once.push(key);
        }
    }
    grants.termed.sort_unstable();
    grants.termed.dedup();
    grants
}

/// Whether each permission that lets `player` cast `face` of the top card of
/// their library prices the spell in life (rules 118.9 and 119.4). A price in
/// life applies when no permission keeps the mana cost.
pub(super) fn priced_in_life(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: FaceDefId,
) -> bool {
    if super::library_top_permission::type_permission_allows(engine, player, card, face) {
        return false;
    }
    let mut permissions = live(
        engine,
        player,
        card,
        PlayZone::LibraryTop,
        PlayPermission::spells,
    )
    .into_iter()
    .filter(|permission| {
        accepts(
            engine,
            card,
            face,
            &std::collections::BTreeMap::new(),
            permission,
        )
    })
    .peekable();
    permissions.peek().is_some()
        && permissions.all(|permission| permission.row.permission.terms.life)
}

/// The mana that a cast by `ability`'s permission pays instead of the mana
/// cost (rule 118.9).
fn priced(pack: &CardPack, ability: AbilityDefId) -> Option<[u8; 7]> {
    pack.catalog()
        .ability(ability)?
        .programs
        .continuous
        .iter()
        .filter_map(|id| pack.catalog().program(*id))
        .find_map(vizier_content_magic::decode_permission_price)
}

/// The costs that the permission of this cast adds (rule 601.2f).
pub(super) fn added_costs(
    engine: &MagicEngine,
    card: ObjectId,
    back: bool,
    choices: &StackChoices,
) -> Vec<AdditionalCostDefinition> {
    used_ability(engine, card, back, choices)
        .and_then(|ability| engine.pack.catalog().ability(ability))
        .map_or_else(Vec::new, |ability| ability.additional_costs.clone())
}

/// The costs that a card's own permission added to a cast of it from its
/// owner's graveyard. The spell keeps no name of the permission, so the print
/// of the card gives them (rule 113.6b).
pub(super) fn own_graveyard_costs<'a>(
    engine: &'a MagicEngine,
    spell: &crate::state::SpellState,
    face: FaceDefId,
) -> &'a [AdditionalCostDefinition] {
    if spell.cast_via != crate::state::CastMethod::Normal
        || spell.cast_from
            != engine.location(crate::state::ZoneKind::Graveyard, Some(spell.controller))
    {
        return &[];
    }
    engine
        .pack
        .catalog()
        .face(face)
        .into_iter()
        .flat_map(|face| &face.abilities)
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .find(|ability| {
            !ability.additional_costs.is_empty() && rows(&engine.pack, ability).next().is_some()
        })
        .map_or(&[], |ability| &ability.additional_costs)
}

/// The mana that the permission of this cast asks instead of the mana cost.
pub(super) fn price(
    engine: &MagicEngine,
    card: ObjectId,
    back: bool,
    choices: &StackChoices,
) -> Option<[u8; 7]> {
    priced(&engine.pack, used_ability(engine, card, back, choices)?)
}

/// The ability of the one permission with terms or costs that this cast uses.
/// A cast by another method, or during a resolution, or by a granted
/// permission, uses none.
fn used_ability(
    engine: &MagicEngine,
    card: ObjectId,
    back: bool,
    choices: &StackChoices,
) -> Option<AbilityDefId> {
    let player = engine.owner(card)?;
    // Only a card of a graveyard, of exile or on top of a library can have
    // one.
    if !matches!(
        zone_of(engine, player, card),
        Some(PlayZone::Graveyard | PlayZone::Exile | PlayZone::LibraryTop)
    ) || super::resolution_evaluation::draw_cast::instruction(engine).is_some()
        || super::play_grant::names(engine, player, card)
        || super::cast_method::select(engine, card, player, None)
            != crate::state::CastMethod::Normal
    {
        return None;
    }
    let face = announced_face(engine, card, back)?;
    if super::library_top_permission::is_top(engine, player, card)
        && super::library_top_permission::type_permission_allows(engine, player, card, face)
    {
        return None;
    }
    super::graveyard_spell_permission::grants(engine, player, card, face, choices)
        .termed_only()
        .map(|termed| termed.key.ability)
}

/// The counters that the spell's permanent enters with because a permission
/// of `ability` allowed its cast: a record bound to the spell (rule 614.1c).
pub(super) fn entry_record(
    query: super::query::RulesQuery<'_>,
    key: GrantKey,
    source: crate::state::ObjectReference,
    spell: ObjectId,
) -> Result<Option<crate::state::MagicEventKind>, super::EngineFault> {
    let Some(ability) = query.pack.catalog().ability(key.ability) else {
        return Ok(None);
    };
    let Some((program, row)) =
        rows(query.pack, ability).find(|(_, row)| row.permission.terms.entry != EntryTerm::None)
    else {
        return Ok(None);
    };
    if row.permission.terms.entry == EntryTerm::PlusOneCreature {
        let creature = query
            .pack
            .permanent_type_id(vizier_content_magic::PermanentType::Creature)
            .ok_or(super::EngineFault::Characteristics)?;
        let characteristics = query
            .current_characteristics(spell)
            .map_err(|_| super::EngineFault::Characteristics)?;
        if !characteristics.type_line.card_types.contains(&creature) {
            return Ok(None);
        }
    }
    super::spell_change::bound_permission(query, key.player, source, program, spell).map(Some)
}

/// The land faces that a card outside the stack can be played with.
fn land_faces(pack: &CardPack, definition: CardDefId) -> impl Iterator<Item = FaceDefId> {
    [
        pack.default_face(definition).map(|face| face.id),
        pack.modal_back_face(definition),
    ]
    .into_iter()
    .flatten()
    .filter(move |face| pack.is_land_face(*face))
}

/// Whether a permission of this kind lets `player` play `card` as a land from
/// `zone`. A card with two land faces needs both to satisfy the predicate,
/// because the face is chosen after the permission is read.
pub(super) fn land(engine: &MagicEngine, player: PlayerId, card: ObjectId, zone: PlayZone) -> bool {
    if zone_of(engine, player, card) != Some(zone) {
        return false;
    }
    let Some(definition) = engine.card_definition(card) else {
        return false;
    };
    let faces = land_faces(&engine.pack, definition).collect::<Vec<_>>();
    !faces.is_empty()
        && live(engine, player, card, zone, PlayPermission::lands)
            .iter()
            .any(|permission| {
                !used_up(engine, player, permission) && all_faces(engine, card, &faces, permission)
            })
}

fn all_faces(
    engine: &MagicEngine,
    card: ObjectId,
    faces: &[FaceDefId],
    permission: &Live<'_>,
) -> bool {
    faces.iter().all(|face| {
        accepts(
            engine,
            card,
            *face,
            &std::collections::BTreeMap::new(),
            permission,
        )
    })
}

/// Whether a permission of an ability was used as often as it can be.
fn used_up(engine: &MagicEngine, player: PlayerId, permission: &Live<'_>) -> bool {
    permission.row.permission.frequency == PlayFrequency::OnceEachTurn
        && permission.ability.is_some_and(|ability| {
            spent(
                engine.rules_query(),
                GrantKey {
                    source: permission.source,
                    ability,
                    player,
                },
            )
        })
}

/// The permission that a play of `card` as a land uses when it states a gift
/// or a use limit: none where a plain permission allows the play too. The
/// player is not asked, so the first permission of either kind is taken.
pub(super) fn land_grant(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: FaceDefId,
) -> Option<GrantKey> {
    let zone = zone_of(engine, player, card)?;
    let plain = match zone {
        PlayZone::Graveyard => engine
            .live_land_play_permissions(player)
            .contains(&vizier_content_magic::StaticLandPlayPermission::FromGraveyard),
        PlayZone::LibraryTop => {
            super::library_top_permission::type_permission_plays_land(engine, player)
        }
        PlayZone::Exile | PlayZone::GraveyardOrExile => false,
    };
    if plain {
        return None;
    }
    let found = live(engine, player, card, zone, PlayPermission::lands);
    let mut chosen = None;
    for permission in &found {
        if used_up(engine, player, permission) || !all_faces(engine, card, &[face], permission) {
            continue;
        }
        let ability = permission.ability?;
        let limited = permission.row.permission.frequency == PlayFrequency::OnceEachTurn;
        let gift = super::play_rider::has(&engine.pack, ability);
        if !gift && !limited {
            return None;
        }
        chosen.get_or_insert(GrantKey {
            source: permission.source,
            ability,
            player,
        });
    }
    chosen
}

/// Whether the own permission of the exiled `card` lets `player` cast its
/// front face.
pub(super) fn own_card_allows(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> bool {
    let Some(face) = announced_face(engine, card, false) else {
        return false;
    };
    live(
        engine,
        player,
        card,
        PlayZone::Exile,
        PlayPermission::spells,
    )
    .iter()
    .any(|permission| {
        permission.row.permission.cards == PlayPermissionCards::OwnCard
            && accepts(
                engine,
                card,
                face,
                &std::collections::BTreeMap::new(),
                permission,
            )
    })
}

/// The limited rule of `player` that the play of `card` as a land uses: none
/// where another permission allows the play.
pub(super) fn land_use(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> Option<EffectId> {
    let zone = zone_of(engine, player, card)?;
    let found = live(engine, player, card, zone, PlayPermission::lands);
    if found.iter().any(|permission| permission.limited.is_none()) {
        return None;
    }
    let limited = found
        .iter()
        .filter_map(|permission| permission.limited)
        .collect::<Vec<_>>();
    timed::used(&limited)
}

/// The recipient's check of an offered play, from public facts and the pinned
/// content. It cannot read a condition, so it admits no less than the engine.
/// `definition` is `None` for an announced cast whose face is checked at its
/// offer. `shown` holds the values that the card has where it is, or `None`
/// when the public facts do not settle them; the face that a card shows is
/// then admitted.
#[expect(
    clippy::too_many_arguments,
    reason = "each argument is one public fact of the offered play"
)]
pub(crate) fn recipient_allows(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    player: PlayerId,
    definition: Option<CardDefId>,
    zone: PlayZone,
    back: bool,
    land: bool,
    shown: Option<&crate::state::CurrentCharacteristics>,
) -> bool {
    let catalog = pack.catalog();
    let face = definition.and_then(|definition| {
        if back {
            pack.cast_back_face(definition)
        } else {
            pack.default_face(definition).map(|face| face.id)
        }
    });
    if definition.is_some() && face.is_none_or(|face| pack.is_land_face(face) != land) {
        return false;
    }
    let own_turn = graph.turn.player.active() == Some(player);
    // A permission can allow the Adventure face alone (rule 715.3a).
    let adventure = definition
        .filter(|_| !back && !land)
        .and_then(|definition| super::adventure_layout::spell_face(pack, definition));
    // A card shows its default face in its zone, and a split card shows both
    // halves. Another face has its printed values there.
    let default_face =
        !back && definition.is_some_and(|definition| pack.split_halves(definition).is_none());
    let admits = |row: &StaticPlayPermission<'_>,
                  cards: PlayPermissionCards,
                  substitutions: &[TextWordSubstitution],
                  designations: &[crate::SemanticDesignation]| {
        let permission = row.permission;
        let source = row
            .binds_source
            .then(|| super::recipient_zone_card::chosen_creature_type(designations));
        // An opaque occurrence does not disclose a face. It still needs
        // the public source choice that makes the permission usable.
        if source == Some(None) && (face.is_none() || (default_face && shown.is_none())) {
            return false;
        }
        permission.cards == cards
            && permission.zone == zone
            && (if land {
                permission.lands()
            } else {
                permission.spells()
            })
            && (permission.window == PlayWindow::AnyTurn || own_turn)
            && face.is_none_or(|face| {
                let Some(predicate) = marked::face_predicate(row) else {
                    return true;
                };
                let filter = PermissionFilter {
                    predicate,
                    words: row.words,
                    substitutions,
                    source: source.map(PredicateInput::SourceCreatureType),
                };
                let printed = |face| {
                    super::cost_spell_filter::face_matches(
                        pack,
                        None,
                        face,
                        &std::collections::BTreeMap::new(),
                        filter,
                    )
                };
                if !default_face {
                    return printed(face);
                }
                adventure.is_some_and(printed)
                    || shown.is_none_or(|shown| {
                        super::cost_spell_filter::shown_face_matches(pack, face, shown, filter)
                    })
            })
    };
    let from_battlefield = graph
        .battlefield
        .iter()
        .filter(|source| {
            source.characteristics.controller == Some(player)
                && source
                    .permanent
                    .as_ref()
                    .is_some_and(|permanent| !permanent.phased_out)
        })
        .any(|source| {
            source
                .characteristics
                .abilities
                .iter()
                .filter_map(|id| catalog.ability(*id))
                .filter(|ability| functions_in(ability, AbilityZone::Battlefield))
                .any(|ability| {
                    rows(pack, ability).any(|(program, row)| {
                        admits(
                            &row,
                            PlayPermissionCards::ZoneCards,
                            &source.characteristics.text_substitutions,
                            &source.designations,
                        ) && (row.permission.frequency == PlayFrequency::Unlimited
                            || !recipient_spent(graph, player, source.handle, ability.id, program))
                    })
                })
        });
    if from_battlefield {
        return true;
    }
    let of_emblem = graph
        .zones
        .iter()
        .flat_map(|zone| &zone.emblems)
        .filter(|emblem| emblem.owner == player)
        .filter_map(|emblem| vizier_content_magic::emblem_ability_face(catalog, emblem.definition))
        .flat_map(|face| face.abilities.iter())
        .filter_map(|id| catalog.ability(*id))
        .filter(|ability| emblem_permits(ability))
        .any(|ability| {
            rows(pack, ability)
                .any(|(_, row)| admits(&row, PlayPermissionCards::ZoneCards, &[], &[]))
        });
    if of_emblem {
        return true;
    }
    let resolved = graph.effects.iter().any(|effect| {
        matches!(&effect.kind, EffectKind::Query(rule)
            if rule.kind == RuleQueryKind::Restriction
                && rule.query == super::player_rule_effect::PLAYER_STATIC_RULE)
            && matches!(effect.captured.as_slice(), [TypedValue::Player(named)] if *named == player)
            && catalog
                .program(effect.program)
                .and_then(contributed_play_permissions)
                .is_some_and(|rows| {
                    rows.iter()
                        .any(|row| admits(row, PlayPermissionCards::ZoneCards, &[], &[]))
                })
    });
    if resolved {
        return true;
    }
    let own_zone = match zone {
        PlayZone::Graveyard => AbilityZone::Graveyard,
        PlayZone::Exile => AbilityZone::Exile,
        PlayZone::LibraryTop | PlayZone::GraveyardOrExile => return false,
    };
    definition
        .and_then(|definition| pack.default_face(definition))
        .is_some_and(|printed| {
            printed
                .abilities
                .iter()
                .filter_map(|id| catalog.ability(*id))
                .filter(|ability| functions_in(ability, own_zone))
                .any(|ability| {
                    rows(pack, ability)
                        .any(|(_, row)| admits(&row, PlayPermissionCards::OwnCard, &[], &[]))
                })
        })
}

#[path = "play_permission_arrival.rs"]
mod arrival;
#[path = "play_permission_marked.rs"]
mod marked;

#[cfg(test)]
#[path = "play_permission_record_scale_tests.rs"]
mod record_scale_tests;

#[cfg(test)]
#[path = "play_permission_choice_tests.rs"]
mod choice_tests;
