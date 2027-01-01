//! Permissions that a resolving spell or ability gives to play the cards of a
//! set register until a duration ends (rules 116.2a, 118.9, 305.1, 601.3 and
//! 611.2c).
//!
//! One effect names one player and one exact card incarnation (rule 400.7), so
//! a card that leaves its zone and returns has no permission. The action and
//! the filter are applied to the card's faces as the effect is created: both
//! read printed characteristics, which do not change while the card waits.
//! For face-down cards the public type predicate is retained instead. Even
//! an empty face mask would disclose private information (rule 406.3).
//!
//! The captures are the card, one code and the terms, and for a grant with a
//! count of uses the uses that are left. The effects of one grant share their
//! source, time and program, and a use takes one from each of them. A negative code permits
//! every face of one action; another code is the mask of the permitted faces,
//! by their position on the card. The terms can waive the mana cost or let
//! mana of another color or type pay it.
//!
//! A free grant is an alternative cost (rule 118.9a). It admits the cast of a
//! face, and no other alternative cost of that card.
//!
//! Work: a creation is linear in the cards, their faces and the predicate. A
//! read of one card is one pass over the active effects.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AdditionalCostDefinition, CardDefId, FaceDefId, ProgramId};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{GrantMana, OfferedPart, PlayActions, PlayTerms, PlayZone};

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::cardpack::CostPaymentOption;
use crate::state::{
    EffectId, EffectKind, EffectState, GameInt, MagicEventKind, ManaRequirement, ObjectReference,
    ObjectRole, RuleQueryEffect, RuleQueryKind, RulesSource, TypedValue, VariableId, ZoneKind,
};

pub(crate) use crate::state::PLAY_GRANTED_CARD;

#[path = "play_grant_hidden.rs"]
pub(in crate::game) mod hidden;

pub(in crate::game) use vizier_magic_evaluator::payloads::PlayGrantRequested as Requested;

pub(super) const fn action_code(actions: PlayActions) -> i64 {
    match actions {
        PlayActions::Lands => -1,
        PlayActions::Spells => -2,
        PlayActions::LandsAndSpells => -3,
        PlayActions::SpellsAsFlash => -4,
    }
}

const fn action_permits(actions: PlayActions, land: bool) -> bool {
    match actions {
        PlayActions::Lands => land,
        PlayActions::Spells | PlayActions::SpellsAsFlash => !land,
        PlayActions::LandsAndSpells => true,
    }
}

pub(super) fn code_permits(
    pack: &crate::CardPack,
    definition: CardDefId,
    code: i64,
    face: FaceDefId,
) -> bool {
    let land = pack.is_land_face(face);
    if let Some(types) = hidden::spell_types(code) {
        return !land && super::cost_spell_filter::face_has_card_type(pack, face, types);
    }
    if code == action_code(PlayActions::Lands) {
        return land;
    }
    if code == action_code(PlayActions::Spells) {
        return !land;
    }
    if code == action_code(PlayActions::LandsAndSpells) {
        return true;
    }
    pack.catalog()
        .card(definition)
        .and_then(|card| card.faces.iter().position(|candidate| *candidate == face))
        .and_then(|position| u32::try_from(position).ok())
        .and_then(|position| 1_i64.checked_shl(position))
        .is_some_and(|bit| code >= 0 && code & bit != 0)
}

/// The code of one card, or `None` when the grant permits none of its faces.
fn code(
    engine: RulesQuery<'_>,
    object: ObjectId,
    definition: CardDefId,
    requested: &Requested,
) -> Option<i64> {
    let pack = engine.pack;
    let Some(predicate) = &requested.predicate else {
        return Some(action_code(requested.actions));
    };
    filtered_code(pack, definition, requested.actions, |face| {
        super::cost_spell_filter::face_matches_words(
            pack,
            Some((engine, object)),
            face,
            predicate,
            &requested.words,
        )
    })
}

/// The action and the predicate both constrain the mask at creation.
pub(super) fn filtered_code(
    pack: &crate::CardPack,
    definition: CardDefId,
    actions: PlayActions,
    accepts: impl Fn(FaceDefId) -> bool,
) -> Option<i64> {
    let card = pack.catalog().card(definition)?;
    let mut mask = 0_i64;
    for (position, face) in card.faces.iter().take(63).enumerate() {
        if action_permits(actions, pack.is_land_face(*face)) && accepts(*face) {
            mask |= 1_i64 << position;
        }
    }
    (mask != 0).then_some(mask)
}

/// One effect for each card that is now in the named zone.
pub(super) fn create<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut impl Iterator<Item = EffectId>,
    source: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    requested: &Requested,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine: RulesQuery<'a> = engine.into();
    // A rule bound to one spell during resolution cannot grant later casts.
    if requested.terms.graveyard == vizier_rules::SpellGraveyard::ExileOwnedInstantOrSorcery {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    // A permission for as long as the source stays on the battlefield, or
    // for as long as the player controls it, never starts once that is not
    // so (rule 611.2b).
    let under_control = super::effect_creation::is_source_control(&requested.duration);
    if (under_control || requested.duration == vizier_rules::DurationKind::WhileSource)
        && !matches!(source, ObjectReference::Live(source)
            if (!under_control || engine.controller(*source) == Some(requested.player))
                && engine
                    .object(*source)
                    .is_some_and(|row| matches!(row.role, ObjectRole::Permanent(_))))
    {
        return Ok(());
    }
    let public_filter = hidden::public_filter(engine.pack, program, requested);
    for reference in &requested.cards {
        let Some((object, definition)) = card_in_zone(engine, reference, requested) else {
            continue;
        };
        let Some(code) = public_filter.or_else(|| code(engine, object, definition, requested))
        else {
            continue;
        };
        if let Some(cost) = requested.cost
            && (!cost.opponents_only
                || super::play_grant_cost::opposes(engine, controller, requested.player))
        {
            let id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::play_grant_cost::record(
                engine,
                id,
                (source, controller, program),
                (cost, object, requested.player),
                super::effect_creation::permission_duration(
                    engine,
                    requested.duration.clone(),
                    source,
                    controller,
                    requested.player,
                ),
            ));
        }
        if let Some(ability) = requested.used {
            let id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            mutations.push(super::play_grant_use::watch(
                engine,
                id,
                (source, controller, program),
                (ability, object, requested.player),
                super::effect_creation::permission_duration(
                    engine,
                    requested.duration.clone(),
                    source,
                    controller,
                    requested.player,
                ),
            )?);
        }
        let id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
            id,
            game: engine.address().game,
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(source.clone()),
            controller: Some(requested.player),
            created_at: engine.next_timestamp(),
            duration: super::effect_creation::permission_duration(
                engine,
                requested.duration.clone(),
                source,
                controller,
                requested.player,
            ),
            program,
            kind: EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Permission,
                query: PLAY_GRANTED_CARD,
                predicate: None,
                priority: 0,
            }),
            captured: [
                TypedValue::Object(ObjectReference::Live(object)),
                TypedValue::Integer(crate::state::GameInt::new(code)),
                TypedValue::Integer(crate::state::GameInt::new(i64::from(
                    requested.terms.code(),
                ))),
            ]
            .into_iter()
            .chain(
                requested
                    .uses
                    .map(|uses| TypedValue::Integer(crate::state::GameInt::new(i64::from(uses)))),
            )
            .collect(),
        })));
    }
    Ok(())
}

/// The card, if it is where the grant names it. A graveyard is the one of the
/// card's owner, who need not be the permitted player.
fn card_in_zone(
    engine: RulesQuery<'_>,
    reference: &ObjectReference,
    requested: &Requested,
) -> Option<(ObjectId, CardDefId)> {
    let ObjectReference::Live(object) = *reference else {
        return None;
    };
    let row = engine.object(object)?;
    if !matches!(row.role, ObjectRole::ZoneCard) {
        return None;
    }
    let exiled = || row.location == engine.location(ZoneKind::Exile, None);
    let buried = || row.location == engine.location(ZoneKind::Graveyard, engine.owner(object));
    let there = match requested.zone {
        PlayZone::Exile => exiled(),
        PlayZone::Graveyard => buried(),
        PlayZone::GraveyardOrExile => buried() || exiled(),
        PlayZone::LibraryTop => false,
    };
    if !there {
        return None;
    }
    Some((object, engine.card_definition(object)?))
}

/// One active grant of a player for one incarnation.
#[derive(Debug, Clone, Copy)]
struct Grant {
    code: i64,
    terms: PlayTerms,
    /// Whether the condition of the permission holds now. A card that a
    /// closed permission names can still be looked at.
    open: bool,
}

/// The exact payload emitted for one incarnation. A counted grant ends
/// when its last use is spent. Unknown terms and extra captures never grant.
pub(super) struct GrantFields<'a, O> {
    pub card: &'a O,
    pub code: i64,
    pub terms: PlayTerms,
    pub remaining: Option<u8>,
}

pub(super) fn grant_fields<O, C>(captures: &[TypedValue<O, C>]) -> Option<GrantFields<'_, O>> {
    let [
        TypedValue::Object(card),
        TypedValue::Integer(code),
        TypedValue::Integer(terms),
        rest @ ..,
    ] = captures
    else {
        return None;
    };
    let remaining = if rest.is_empty() {
        None
    } else {
        let [TypedValue::Integer(left)] = rest else {
            return None;
        };
        let left = u8::try_from(left.get()).ok()?;
        if !(1..=253).contains(&left) {
            return None;
        }
        Some(left)
    };
    if code.get() < -4 && hidden::spell_types(code.get()).is_none() {
        return None;
    }
    Some(GrantFields {
        card,
        code: code.get(),
        terms: PlayTerms::from_code(u8::try_from(terms.get()).ok()?).filter(|terms| {
            terms.graveyard != vizier_rules::SpellGraveyard::ExileOwnedInstantOrSorcery
        })?,
        remaining,
    })
}

/// The active grants of `player` for this incarnation.
fn grants(
    engine: RulesQuery<'_>,
    player: PlayerId,
    object: ObjectId,
) -> impl Iterator<Item = Grant> {
    engine
        .granted_effects(object)
        .filter_map(move |(_, effect)| {
            let EffectKind::Query(rule) = &effect.kind else {
                return None;
            };
            let fields = grant_fields(&effect.captured)?;
            if rule.query != PLAY_GRANTED_CARD
                || rule.kind != RuleQueryKind::Permission
                || effect.controller != Some(player)
                || fields.card != &ObjectReference::Live(object)
                || !engine.duration_active(&effect.duration)
                || !hidden::eligible(engine, object, fields.code)
            {
                return None;
            }
            Some(Grant {
                code: fields.code,
                terms: fields.terms,
                open: super::play_gate::open(engine, effect, player),
            })
        })
}

/// The grants of `player` for this incarnation that apply now.
fn open_grants(
    engine: RulesQuery<'_>,
    player: PlayerId,
    object: ObjectId,
) -> impl Iterator<Item = Grant> {
    grants(engine, player, object).filter(|grant| grant.open)
}

/// The grants that permit this face.
fn permitting(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    face: FaceDefId,
) -> impl Iterator<Item = Grant> {
    let definition = engine.card_definition(object);
    open_grants(engine.rules_query(), player, object).filter(move |grant| {
        definition
            .is_some_and(|definition| code_permits(&engine.pack, definition, grant.code, face))
    })
}

/// The events of one use of a counted grant, when `player` plays `object` and
/// no grant without a count names it. The oldest counted grant gives the use:
/// each effect of that grant has one use less, and none is left at zero. Work:
/// one pass over the effects.
pub(super) fn spend(
    engine: RulesQuery<'_>,
    player: PlayerId,
    object: ObjectId,
) -> Vec<MagicEventKind> {
    if engine.magic_state().effects().is_empty() {
        return Vec::new();
    }
    let names = |effect: &EffectState| {
        matches!(&effect.kind, EffectKind::Query(rule)
            if rule.query == PLAY_GRANTED_CARD && rule.kind == RuleQueryKind::Permission)
            && effect.controller == Some(player)
            && matches!(effect.captured.as_slice(),
                [TypedValue::Object(ObjectReference::Live(card)), TypedValue::Integer(code), ..]
                    if *card == object && hidden::eligible(engine, object, code.get()))
            && engine.duration_active(&effect.duration)
            && super::play_gate::open(engine, effect, player)
    };
    let mut counted = None::<&EffectState>;
    let fired = super::play_grant_use::used(engine, player, object, &names);
    for (_, effect) in engine.effects() {
        if !names(effect) {
            continue;
        }
        if effect.captured.len() == 3 {
            return fired;
        }
        if counted.is_none_or(|oldest| effect.created_at < oldest.created_at) {
            counted = Some(effect);
        }
    }
    let Some(used) = counted else {
        return fired;
    };
    engine
        .effects()
        .map(|(_, effect)| effect)
        .filter(|effect| {
            effect.source == used.source
                && effect.created_at == used.created_at
                && effect.program == used.program
                && effect.controller == used.controller
        })
        .filter_map(|effect| {
            let [card, code, terms, TypedValue::Integer(left)] = effect.captured.as_slice() else {
                return None;
            };
            let left = left.get().saturating_sub(1);
            if left <= 0 {
                return Some(MagicEventKind::EffectRemoved {
                    effect: effect.id,
                    before: Box::new(effect.clone()),
                });
            }
            let mut after = effect.clone();
            after.captured = vec![
                card.clone(),
                code.clone(),
                terms.clone(),
                TypedValue::Integer(crate::state::GameInt::new(left)),
            ];
            Some(MagicEventKind::EffectChanged {
                effect: effect.id,
                before: Box::new(effect.clone()),
                after: Box::new(after),
            })
        })
        .chain(fired)
        .collect()
}

/// The grants that the committed casts of `requests` use.
pub(super) fn spend_staged_casts(
    query: RulesQuery<'_>,
    requests: &[crate::state::ZoneChangeRequest],
) -> Vec<MagicEventKind> {
    requests
        .iter()
        .filter(|request| request.completed_cast)
        .flat_map(|request| spend_staged_cast(query, request))
        .collect()
}

/// `spend` for a committed cast. A card in exile under a grant is cast by
/// that grant at any cost. A card in a graveyard can have its own permission
/// for another cost, so only a cast at the printed cost uses the grant. A
/// copy uses none.
fn spend_staged_cast(
    engine: RulesQuery<'_>,
    request: &crate::state::ZoneChangeRequest,
) -> Vec<MagicEventKind> {
    if engine.magic_state().effects().is_empty() {
        return Vec::new();
    }
    let crate::state::ZoneDestination::Move { role, .. } = &request.destination else {
        return Vec::new();
    };
    let ObjectRole::Spell(spell) = role.as_ref() else {
        return Vec::new();
    };
    let exiled = spell.cast_from == engine.location(ZoneKind::Exile, None);
    let buried =
        spell.cast_from == engine.location(ZoneKind::Graveyard, engine.owner(request.object));
    let uses = match spell.cast_via {
        crate::state::CastMethod::Normal => exiled || buried,
        // An offered cost takes the place of the mana cost of a cast that
        // the grant permits, so that cast uses the grant too.
        crate::state::CastMethod::Alternative(tag) => {
            exiled
                || buried
                    && (tag == super::cast_method::OFFER_EXILE_CAST
                        || tag == super::offered_cost::CAST_TAG)
        }
        crate::state::CastMethod::Copy => false,
    };
    if !uses {
        return Vec::new();
    }
    spend(engine, spell.controller, request.object)
}

/// Whether a grant of `player` lets them cast this face of the card.
pub(super) fn permits_face(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    face: FaceDefId,
) -> bool {
    permitting(engine, player, object, face).next().is_some()
}

/// Whether some grant of `player` names this card.
pub(super) fn names(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    grants(engine.rules_query(), player, object)
        .next()
        .is_some()
}

/// The cards of the graveyards of other players that a grant names for
/// `player`. A game without a grant costs one pass over the effects.
pub(super) fn in_other_graveyards(
    engine: &MagicEngine,
    player: PlayerId,
) -> impl Iterator<Item = ObjectId> + '_ {
    let granting = engine.rules_query().effects().any(|(_, effect)| {
        matches!(&effect.kind, EffectKind::Query(rule) if rule.query == PLAY_GRANTED_CARD)
    });
    engine
        .players()
        .into_iter()
        .filter(move |&other| granting && other != player)
        .flat_map(move |other| engine.objects_in(engine.location(ZoneKind::Graveyard, Some(other))))
        .copied()
        .filter(move |&object| names(engine, player, object))
}

/// Whether a grant lets `player` cast the announced face of this card.
pub(super) fn may_cast(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    back: bool,
) -> bool {
    super::play_permission::announced_face(engine, object, back).is_some_and(|face| {
        !engine.pack.is_land_face(face) && permitting(engine, player, object, face).next().is_some()
    })
        // The face that is permitted can be the one still to be chosen.
        || engine.asks_adventure_face(object)
            && super::adventure_layout::is_granted_adventure(engine, object, player)
}

/// Whether a grant at the printed cost lets `player` cast some spell face of
/// this card. Another alternative cost needs such a grant.
pub(super) fn may_cast_paid(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    if !names(engine, player, object) {
        return false;
    }
    let Some(card) = engine
        .card_definition(object)
        .and_then(|definition| engine.pack.catalog().card(definition))
    else {
        return false;
    };
    card.faces.iter().any(|face| {
        !engine.pack.is_land_face(*face)
            && permitting(engine, player, object, *face)
                .any(|grant| !grant.terms.free && !grant.terms.life)
    })
}

/// Whether every grant for this cast exiles the spell instead of putting it
/// into a graveyard. A grant without that term lets the player avoid it.
pub(super) fn exiles(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    awaits_cast(engine, object) && {
        let mut grants = open_grants(engine.rules_query(), player, object).peekable();
        grants.peek().is_some()
            && grants.all(|grant| grant.terms.graveyard == vizier_rules::SpellGraveyard::Exile)
    }
}

/// The selected free grant replaces a graveyard move. A different grant of
/// the same face without that restriction lets the player avoid it. Paid
/// permissions do not waive the cost and cannot supply this term.
pub(super) fn bottom_grant(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    back: bool,
) -> bool {
    if !awaits_cast(engine, object) {
        return false;
    }
    let Some(face) = super::play_permission::announced_face(engine, object, back) else {
        return false;
    };
    let mut free = permitting(engine, player, object, face)
        .filter(|grant| grant.terms.free)
        .peekable();
    free.peek().is_some()
        && free
            .all(|grant| grant.terms.graveyard == vizier_rules::SpellGraveyard::OwnersLibraryBottom)
        && super::play_permission::timed::free_rule(engine, player, object, face).is_none()
}

/// How the grants of a player price the cast of a card. A grant that waives
/// the cost is taken first. A price in life applies when no grant keeps the
/// mana cost (rule 118.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Price {
    Mana,
    Free,
    Life,
}

fn price(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> Price {
    if !awaits_cast(engine, object) {
        return library_price(engine, player, object);
    }
    // A caster who chose to pay takes no permission that waives the cost.
    let declined = super::offered_cost::declined(engine, object);
    if !declined && super::play_permission::timed::waives(engine, player, object) {
        return Price::Free;
    }
    let mut price = None;
    for grant in open_grants(engine.rules_query(), player, object) {
        if grant.terms.free {
            if !declined {
                return Price::Free;
            }
            continue;
        }
        let life = if grant.terms.life {
            Price::Life
        } else {
            Price::Mana
        };
        price = Some(if price == Some(Price::Mana) {
            Price::Mana
        } else {
            life
        });
    }
    price.unwrap_or(Price::Mana)
}

/// The price of the top card of the library of `player`, by the permissions
/// for it.
fn library_price(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> Price {
    if !super::library_top_permission::is_top(engine, player, object) {
        return Price::Mana;
    }
    let back = engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == super::in_flight::InFlightSubject::CastBack(object)
    });
    let life = super::play_permission::announced_face(engine, object, back)
        .is_some_and(|face| super::play_permission::priced_in_life(engine, player, object, face));
    if life { Price::Life } else { Price::Mana }
}

/// Whether the cast of this card by `player` pays no mana: it is free, or its
/// price is life. X is then zero (rule 107.3b) and no other alternative cost
/// can be taken (rule 118.9a).
pub(super) fn free(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    price(engine, player, object) != Price::Mana
}

/// The spending term of the offer under which `player` casts this card.
fn offered_mana(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> Option<GrantMana> {
    use super::resolution_evaluation::draw_cast;
    draw_cast::cast_context(engine, object, player)?;
    draw_cast::instruction(engine)
        .and_then(|request| request.offer.as_ref())
        .map(|offer| offer.terms.terms.mana)
}

/// The terms of the offer under which this card is being cast.
fn offered_terms(engine: &MagicEngine, object: ObjectId) -> vizier_rules::OfferedParts {
    use super::resolution_evaluation::draw_cast;
    draw_cast::request_player(engine)
        .filter(|&player| draw_cast::cast_context(engine, object, player).is_some())
        .and_then(|_| draw_cast::instruction(engine))
        .and_then(|request| request.offer.as_ref())
        .map(|offer| offer.terms.parts)
        .unwrap_or_default()
}

/// The cost parts that the offer asks instead of the mana cost (rule 118.9)
/// and that are paid as an additional cost is.
pub(super) fn offered_parts(
    engine: &MagicEngine,
    object: ObjectId,
) -> impl Iterator<Item = AdditionalCostDefinition> {
    offered_terms(engine, object)
        .iter()
        .filter_map(|part| match part {
            OfferedPart::DiscardCard => Some(super::graveyard_discard::discard_cost()),
            OfferedPart::SuspendCost => None,
        })
}

/// The mana that an offered cast pays instead of the mana cost. The inner
/// `None` is a price that cannot be locked.
#[expect(
    clippy::option_option,
    reason = "a cast without such a price differs from a price that cannot be locked"
)]
pub(super) fn offered_price(
    engine: &MagicEngine,
    object: ObjectId,
    variables: &std::collections::BTreeMap<VariableId, GameInt>,
) -> Option<Option<Vec<CostPaymentOption>>> {
    let parts = offered_terms(engine, object);
    if parts.generic() > 0 {
        let generic = GameInt::new(i64::from(parts.generic()));
        return Some(Some(vec![CostPaymentOption {
            requirements: vec![ManaRequirement::Generic(generic)],
            life: 0,
            phyrexian: 0,
        }]));
    }
    if !parts.has(OfferedPart::SuspendCost) {
        return None;
    }
    Some((|| {
        let definition = engine.card_definition(object)?;
        let cost = engine.pack.default_face(definition)?.suspend?.cost;
        engine.pack.locked_cost_payment_options(cost, variables)
    })())
}

/// The life that the cast of this subject pays instead of its mana cost: the
/// mana value of the face or half that is cast, with X zero (rules 119.4 and
/// 202.3). `None` when the mana cost or nothing is paid.
pub(super) fn life_price(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> Option<u32> {
    use super::in_flight::InFlightSubject;
    use super::resolution_evaluation::draw_cast;
    let back = match subject {
        InFlightSubject::Cast(_) => false,
        InFlightSubject::CastBack(_) => true,
        InFlightSubject::PlayLand(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return None,
    };
    let object = subject.object();
    let player = caster(engine, subject)?;
    // A cast that an instruction offers takes the terms of the offer only.
    let offered = draw_cast::request_player(engine)
        .is_some_and(|player| draw_cast::cast_context(engine, object, player).is_some());
    let life = if offered {
        draw_cast::instruction(engine)
            .and_then(|request| request.offer.as_ref())
            .is_some_and(|offer| offer.terms.terms.life)
    } else {
        price(engine, player, object) == Price::Life
    };
    if !life {
        return None;
    }
    let face = if back {
        super::play_permission::announced_face(engine, object, true)
    } else {
        engine.selected_spell_face(object)
    }?;
    let value = engine
        .pack
        .mana_value(face, &std::collections::BTreeMap::new())?;
    u32::try_from(value.get()).ok()
}

/// How mana can be spent to cast this card.
pub(super) fn mana(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> GrantMana {
    if let Some(term) = offered_mana(engine, player, object) {
        return term;
    }
    if !awaits_cast(engine, object) {
        return GrantMana::Normal;
    }
    open_grants(engine.rules_query(), player, object)
        .map(|grant| grant.terms.mana)
        .max()
        .unwrap_or(GrantMana::Normal)
}

/// Whether the card is in a zone that a grant can name.
fn awaits_cast(engine: &MagicEngine, object: ObjectId) -> bool {
    let query = engine.rules_query();
    let Some(row) = query.object(object) else {
        return false;
    };
    row.location == query.location(ZoneKind::Exile, None)
        || row.location == query.location(ZoneKind::Graveyard, query.owner(object))
}

/// The player who announces or pays for this cast.
pub(super) fn caster(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> Option<PlayerId> {
    engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject)
        .map(|cursor| cursor.decision_player)
        .or_else(|| engine.priority_holder())
}

/// Whether the cast of this subject pays no mana cost because of a grant.
pub(super) fn free_subject(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> bool {
    matches!(
        subject,
        super::in_flight::InFlightSubject::Cast(_) | super::in_flight::InFlightSubject::CastBack(_)
    ) && caster(engine, subject).is_some_and(|player| free(engine, player, subject.object()))
}

/// Whether a grant that keeps the cost lets `player` cast this face.
pub(super) fn may_cast_for_cost(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    back: bool,
) -> bool {
    super::play_permission::announced_face(engine, object, back)
        .is_some_and(|face| permitting(engine, player, object, face).any(|grant| !grant.terms.free))
}

/// Whether a grant lets `player` play this card as a land. A card with two
/// land faces needs both, because the face is chosen after the permission is
/// read.
pub(super) fn may_play_land(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    if !names(engine, player, object) {
        return false;
    }
    let Some(definition) = engine.card_definition(object) else {
        return false;
    };
    let mut faces = [
        engine.pack.default_face(definition).map(|face| face.id),
        engine.pack.modal_back_face(definition),
    ]
    .into_iter()
    .flatten()
    .filter(|face| engine.pack.is_land_face(*face))
    .peekable();
    faces.peek().is_some()
        && faces.all(|face| permitting(engine, player, object, face).next().is_some())
}

#[cfg(test)]
mod graveyard_destination_tests {
    use super::*;
    use crate::game::test_support::{BEARS, move_to_zone, object_in, setup_battlefield};
    use crate::state::{CastMethod, PhaseKind};
    use crate::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};
    use vizier_core::{ActorId, ClientCommandId, MatchId};
    use vizier_rules::{DurationKind, SpellGraveyard};

    #[test]
    fn free_grant_tracks_one_exiled_card_and_ends_when_the_spell_enters() {
        const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
        let source = concat!(
            r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
            "\n",
            r#"{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}"#,
            "\n",
            r#"{"oracle_id":"075fd933-689c-4199-85bd-e7994d936145","name":"Fortress Crab","layout":"normal","mana_cost":"{3}{U}","type_line":"Creature — Crab","power":"1","toughness":"6","oracle_text":""}"#,
        );
        let (mut engine, _, mut driver, cards, _) =
            setup_battlefield(MatchId([96; 16]), source, &[BEARS, CRAB, BEARS], &[]);
        let player = PlayerId(1);
        for _ in 0..8 {
            if engine.active_flow().turn.phase == PhaseKind::PrecombatMain {
                break;
            }
            driver.pass_window(&mut engine);
        }
        move_to_zone(
            &mut engine,
            cards[1],
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            901,
        );
        move_to_zone(
            &mut engine,
            cards[2],
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            902,
        );
        let card = object_in(&engine, None, ZoneKind::Exile, CRAB);
        let other = object_in(&engine, None, ZoneKind::Exile, BEARS);
        let request = Requested {
            cards: vec![ObjectReference::Live(card)],
            player,
            duration: DurationKind::UntilEndOfTurn,
            zone: PlayZone::Exile,
            actions: PlayActions::Spells,
            terms: PlayTerms {
                free: true,
                graveyard: SpellGraveyard::OwnersLibraryBottom,
                ..PlayTerms::NORMAL
            },
            predicate: None,
            words: Vec::new(),
            uses: None,
            cost: None,
            used: None,
        };
        let source = ObjectReference::Live(cards[0]);
        let mut events = Vec::new();
        let mut ids = engine.rules_query().next_effect_ids(1).unwrap().into_iter();
        create(
            engine.rules_query(),
            &mut ids,
            &source,
            player,
            crate::game::query_spell_program::CORE_SPELL_PROGRAM,
            &request,
            &mut events,
        )
        .unwrap();
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(903),
            actor: ActorId(1),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::System,
        };
        let outcome = engine.commit(meta, RulesSource::Object(source), events);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert!(bottom_grant(&engine, player, card, false));
        assert!(!bottom_grant(&engine, player, other, false));
        assert!(!bottom_grant(&engine, PlayerId(2), card, false));
        driver.commit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object: card },
        );
        let spell = object_in(&engine, None, ZoneKind::Stack, CRAB);
        assert_eq!(
            engine.rules_query().stack_spell(spell).unwrap().cast_via,
            CastMethod::Alternative(crate::game::cast_method::OFFER_BOTTOM_CAST)
        );
        driver.resolve(&mut engine);
        let permanent = object_in(&engine, None, ZoneKind::Battlefield, CRAB);
        assert!(!bottom_grant(&engine, player, permanent, false));
        move_to_zone(
            &mut engine,
            permanent,
            ZoneKind::Graveyard,
            Some(player),
            ObjectRole::ZoneCard,
            904,
        );
        object_in(&engine, Some(player), ZoneKind::Graveyard, CRAB);
        object_in(&engine, None, ZoneKind::Exile, BEARS);
    }
}
