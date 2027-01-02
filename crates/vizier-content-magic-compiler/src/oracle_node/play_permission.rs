//! Owner of the static `PlayerRule::PlayPermission` forms that keep the
//! normal costs and timing (rules 116.2a, 305.1 and 601.3): the card's own
//! permission in its zone, the controller's graveyard, the top card of the
//! controller's library and the cards in exile on the source's record (rule
//! 607.2a).
//!
//! The permissions that have a program of their own keep it, in
//! `library_access` and `graveyard_permission`. `play_terms` reads the terms.
//! A cost that a permission adds is the additional cost of the ability that
//! states it. Every other term is refused by the engine gap it needs.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    PlayPermissionSpec, decode_static_play_permissions, play_permission_program,
    spell_cost_predicate_is_supported, with_permission_price,
};
use vizier_rules::{
    EntryTerm, GrantMana, ObjectPredicate, PlayActions, PlayFrequency, PlayPermission,
    PlayPermissionCards, PlayTerms, PlayWindow, PlayZone, Program, RecordOwner,
};

#[path = "play_permission_arrival.rs"]
mod arrival;
#[path = "play_permission_marked.rs"]
mod marked;

use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{AbilityOrigin, Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::frame::NodeAbility;
use crate::oracle_node::group::NodePart;
use crate::oracle_node::rule_change::offered_cost;
use crate::oracle_node::{casting, exile_record, filter, play_condition, play_rider, play_terms};
use crate::{AbilityZone, AdditionalCostSpec, PermanentType};

fn refuse(lowering: &mut Lowering, rule: &ir::PlayerRule, gap: &'static str) -> Refused {
    lowering.refuse("PlayerRule", rule, NodeCapability::Engine(gap))
}

/// One static permission: its program, and the costs that a cast by it adds.
pub(super) struct StaticPermission {
    pub program: Program,
    pub added: Vec<AdditionalCostSpec>,
    /// The linked ability a play grants or triggers.
    pub gift: Option<NodePart>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScopeKind {
    Controller,
    All,
    /// The use limit counts uses of one resolving effect.
    Timed,
}

/// Lower a permission, preserving who may use it.
/// "During each of your turns, you may play ...": a permission that applies
/// while its controller is the active player is the permission whose terms
/// state those turns (rule 611.3a).
pub(in crate::oracle_node) fn during_own_turn(
    condition: &ir::Condition,
    then: &[ir::Ability],
    otherwise: &[ir::Ability],
) -> Option<ir::Ability> {
    if !matches!(
        condition,
        ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)
    ) || !otherwise.is_empty()
    {
        return None;
    }
    let [stated] = then else { return None };
    let mut stated = stated.clone();
    let ir::Ability::Static { changes, .. } = &mut stated else {
        return None;
    };
    for change in changes.iter_mut() {
        let ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
            terms: Some(terms), ..
        }) = change
        else {
            return None;
        };
        if terms.during.is_some() {
            return None;
        }
        terms.during = Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    }
    Some(stated)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    scope: ScopeKind,
) -> Lowered<StaticPermission> {
    let ir::PlayerRule::PlayPermission {
        cards,
        origins,
        action,
        filter,
        terms,
        cast_effects,
        counter_payment,
    } = rule
    else {
        return Err(refuse(
            lowering,
            rule,
            "no permission reader for this player rule",
        ));
    };
    if counter_payment.is_some() {
        return Err(gap(
            lowering,
            rule,
            "counters paid to play under a permission",
        ));
    }
    if scope == ScopeKind::All
        && (exile_record::zone(cards).is_none()
            || !matches!(
                terms.as_deref().and_then(|terms| terms.during.as_ref()),
                Some(ir::PlayerSet::One(ir::PlayerRef::Affected))
            )
            || cast_effects.is_some())
    {
        return Err(gap(
            lowering,
            rule,
            "each player's permission outside their own turn or exile record",
        ));
    }
    // Flash is not a term of the cost: the permission's action says it.
    // A gift is not a term of the cost either.
    let rider = terms.as_ref().and_then(|stated| {
        if scope == ScopeKind::All {
            play_rider::on_use(&stated.effects, action)
        } else {
            play_rider::split(&stated.effects)
        }
    });
    if scope == ScopeKind::All
        && rider.is_none()
        && terms
            .as_deref()
            .is_some_and(|terms| !terms.effects.is_empty())
    {
        return Err(gap(lowering, rule, play_terms::EFFECT));
    }
    let mut terms = terms.clone();
    let flash = terms
        .as_mut()
        .is_some_and(|stated| std::mem::take(&mut stated.flash));
    if rider.is_some()
        && let Some(stated) = terms.as_mut()
    {
        stated.effects.clear();
    }
    let mut read = play_terms::read(terms.as_deref(), cast_effects.as_deref())
        .map_err(|name| gap(lowering, rule, name))?;
    // A price in life is a term of the cast; only a permission for the top of
    // a library can have it.
    read.price_in_life();
    let stated = Stated {
        cards,
        origins: Some(&origins.0),
        action,
        filter,
        flash,
        scope,
        rider: rider.as_ref(),
    };
    permitted(lowering, rule, &stated, &read)
}

/// "Once during each of your turns, you may cast a spell from your
/// graveyard": the text of a permission with a use limit is an action that
/// the player may take while the ability applies. The action is one play of a
/// card, so it is the same permission.
pub(super) fn special_action(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
) -> Lowered<StaticPermission> {
    let Some((operation, limit, during)) = offered_play(rule) else {
        return Err(refuse(lowering, rule, "no special action of this form"));
    };
    let ir::Operation::PlayCards {
        actor,
        action,
        cards,
        count,
        terms,
        group,
    } = operation
    else {
        return Err(refuse(lowering, rule, "no special action of this form"));
    };
    let one = matches!(
        count,
        ir::Count::UpTo(ir::Expr::Constant(1)) | ir::Count::Exactly(ir::Expr::Constant(1))
    );
    if !matches!(
        actor,
        ir::PlayerSet::One(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController)
    ) || !one
        || group.is_some()
    {
        return Err(refuse(lowering, rule, "no special action of this form"));
    }
    let mut read =
        play_terms::read(Some(terms.as_ref()), None).map_err(|name| gap(lowering, rule, name))?;
    if read.limit.is_some() || read.during.is_some() {
        return Err(refuse(lowering, rule, "no special action of this form"));
    }
    read.limit = limit;
    read.during = during;
    let stated = Stated {
        cards,
        origins: None,
        action,
        filter: &ir::ObjectFilter::Any,
        flash: false,
        scope: ScopeKind::Controller,
        rider: None,
    };
    permitted(lowering, rule, &stated, &read)
}

pub(in crate::oracle_node) type OfferedPlay<'a> = (
    &'a ir::Operation,
    Option<&'a ir::PlayLimit>,
    Option<&'a ir::PlayerSet>,
);

/// The one play of a special action that costs nothing to take.
pub(in crate::oracle_node) fn offered_play(rule: &ir::PlayerRule) -> Option<OfferedPlay<'_>> {
    let ir::PlayerRule::SpecialAction {
        body,
        cost: None,
        limit,
        during,
        instant_speed: false,
    } = rule
    else {
        return None;
    };
    let body = if let ir::Operand::List(members) = body.as_ref() {
        let [member] = members.as_slice() else {
            return None;
        };
        member
    } else {
        body.as_ref()
    };
    let ir::Operand::Program(program) = body else {
        return None;
    };
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    Some((operation, limit.as_ref(), during.as_ref()))
}

/// What a permission states beside its terms. The origins are absent where
/// the set of cards alone names the zone.
struct Stated<'a> {
    cards: &'a ir::ObjectSet,
    origins: Option<&'a [ir::EventZone]>,
    action: &'a ir::CardPlayAction,
    filter: &'a ir::ObjectFilter,
    /// The spells that the permission casts may be cast as though they had
    /// flash.
    flash: bool,
    scope: ScopeKind,
    rider: Option<&'a play_rider::Rider<'a>>,
}

fn static_hand_permission(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    stated: &Stated<'_>,
    read: &play_terms::Read<'_>,
) -> Lowered<Option<StaticPermission>> {
    let &Stated {
        cards,
        origins,
        action,
        filter,
        flash,
        rider,
        ..
    } = stated;
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players:
                    ir::PlayerSet::One(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Hand,
            },
        kind: ir::ObjectKind::Card,
        filter: held,
    } = cards
    else {
        return Ok(None);
    };
    if flash {
        return Err(gap(lowering, rule, play_terms::FLASH));
    }
    if origins.is_some_and(|origins| !matches!(origins, [ir::EventZone::Hand]))
        || matches!(action, ir::CardPlayAction::PlayLand)
    {
        return Err(refuse(
            lowering,
            rule,
            "permission of this kind over the hand",
        ));
    }
    if rider.is_some() {
        return Err(gap(lowering, rule, play_terms::EFFECT));
    }
    Ok(Some(StaticPermission {
        program: offered_cost::hand_permission(lowering, rule, [held, filter], read)?,
        added: Vec::new(),
        gift: None,
    }))
}

fn permitted(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    stated: &Stated<'_>,
    read: &play_terms::Read<'_>,
) -> Lowered<StaticPermission> {
    if read.terms.graveyard == vizier_rules::SpellGraveyard::OwnersLibraryBottom {
        return Err(gap(
            lowering,
            rule,
            "library-bottom replacement of a static permission",
        ));
    }
    if read.condition.is_some() {
        return Err(gap(lowering, rule, play_condition::GAP));
    }
    let &Stated {
        cards,
        origins,
        action,
        filter,
        flash,
        scope,
        rider,
    } = stated;
    let timed = scope == ScopeKind::Timed;
    if let Some(permission) = static_hand_permission(lowering, rule, stated, read)? {
        return Ok(permission);
    }
    let (frequency, window) = timing(read, timed).map_err(|name| gap(lowering, rule, name))?;
    let window = if scope == ScopeKind::All {
        PlayWindow::EachPlayersTurn
    } else {
        window
    };
    let (zone, permitted, selected) =
        cards_of(lowering, cards, scope).map_err(|name| gap(lowering, rule, name))?;
    let origin = match zone {
        // No card selection names both zones.
        PlayZone::Graveyard | PlayZone::GraveyardOrExile => ir::EventZone::Graveyard,
        PlayZone::Exile => ir::EventZone::Exile,
        PlayZone::LibraryTop => ir::EventZone::Library,
    };
    if let Some(origins) = origins
        && !matches!(origins, [named] if std::mem::discriminant(named) == std::mem::discriminant(&origin))
    {
        return Err(refuse(
            lowering,
            rule,
            "no permission for cards in these zones",
        ));
    }
    let actions = match action {
        ir::CardPlayAction::CastSpell => PlayActions::Spells,
        ir::CardPlayAction::PlayLand => PlayActions::Lands,
        ir::CardPlayAction::Either => PlayActions::LandsAndSpells,
    };
    let cast_filter = read.cast_filter;
    if cast_filter.is_some() && actions != PlayActions::Spells {
        return Err(refuse(
            lowering,
            rule,
            "no permission reads a cast filter beside a land play",
        ));
    }
    let mut conjuncts = Vec::new();
    for filter in selected.iter().chain([filter]).chain(cast_filter) {
        conjoin(&mut conjuncts, filter, zone);
    }
    let (conjuncts, mark) = if let PlayPermissionCards::Marked(_) = permitted {
        marked::split(conjuncts)
            .ok_or_else(|| gap(lowering, rule, play_terms::card_set_gap(cards)))?
    } else {
        (conjuncts, None)
    };
    let (conjuncts, arrived) =
        if permitted == PlayPermissionCards::ZoneCards && zone == PlayZone::Graveyard {
            arrival::split(conjuncts)
        } else {
            (conjuncts, Vec::new())
        };
    if permitted == PlayPermissionCards::OwnCard && !conjuncts.is_empty() {
        return Err(refuse(
            lowering,
            rule,
            "no permission of a card filters that card",
        ));
    }
    let source = !timed
        && lowering.origin != AbilityOrigin::Emblem
        && zone == PlayZone::LibraryTop
        && actions == PlayActions::Spells
        && !flash
        && read.alternate.is_none()
        && rider.is_none();
    let (predicate, words, binds_source) = read_predicate(
        lowering,
        rule,
        conjuncts,
        zone == PlayZone::Graveyard,
        source,
    )?;
    if let Some(predicate) = &predicate {
        if actions == PlayActions::Lands && !lands_only(predicate) {
            return Err(refuse(
                lowering,
                rule,
                "no land play permission reads this filter",
            ));
        }
        if actions == PlayActions::Spells && requires_land(predicate) {
            return Err(refuse(
                lowering,
                rule,
                "no permission to cast reads a filter of lands only",
            ));
        }
    }
    // The engine waives the mana cost only for the cards of an exile record,
    // by the rule of a resolution or by the permission of a permanent.
    if read.terms.free && !matches!(permitted, PlayPermissionCards::ExiledWith(_)) {
        return Err(gap(lowering, rule, play_terms::FREE));
    }
    // The tags of a static permission have no code for this rule.
    if read.terms.mana == GrantMana::ColorlessAsAnyColor {
        return Err(gap(lowering, rule, play_terms::MANA));
    }
    // Only a cast from exile under a record's permission reads a mana term.
    if read.terms.mana != GrantMana::Normal
        && !matches!(
            permitted,
            PlayPermissionCards::ExiledWith(_) | PlayPermissionCards::Marked(_)
        )
    {
        return Err(gap(lowering, rule, play_terms::MANA));
    }
    let mut terms = read.terms;
    // A play of a land casts no spell. A change that names no spells could be
    // about that land too.
    let casts_only = actions == PlayActions::Spells;
    if terms.entry != EntryTerm::None
        && !casts_only
        && (terms.entry == EntryTerm::Tapped || read.entry_spells.is_none())
    {
        return Err(gap(
            lowering,
            rule,
            "entry change of a land that a permission plays",
        ));
    }
    if let Some(spells) = read.entry_spells {
        terms.entry = entry_of(
            lowering,
            rule,
            terms.entry,
            spells,
            permitted,
            predicate.as_ref(),
        )?;
    }
    let mut added = match read.added {
        Some(cost) => added_cost(lowering, rule, cost)?,
        None => Vec::new(),
    };
    let price = match read.alternate {
        None => None,
        Some(cost) => {
            // The engine prices a cast from the graveyard or the library top.
            if zone == PlayZone::Exile || actions != PlayActions::Spells {
                return Err(gap(lowering, rule, play_terms::ALTERNATE));
            }
            let ir::Operand::Cost(cost) = cost else {
                return Err(gap(lowering, rule, play_terms::ALTERNATE));
            };
            let Some((mana, others)) = offered_cost::permission_price(cost) else {
                return Err(gap(lowering, rule, play_terms::ALTERNATE));
            };
            if !others.is_empty() {
                if !added.is_empty() {
                    return Err(gap(lowering, rule, play_terms::ALTERNATE));
                }
                added = added_cost(
                    lowering,
                    rule,
                    &ir::Operand::Cost(ir::Cost { parts: others }),
                )?;
            }
            Some(mana)
        }
    };
    // The engine adds no cost to a cast from exile.
    if zone == PlayZone::Exile && !added.is_empty() {
        return Err(gap(lowering, rule, "added cost of a cast from exile"));
    }
    if actions == PlayActions::Lands && (terms != PlayTerms::NORMAL || !added.is_empty()) {
        return Err(refuse(
            lowering,
            rule,
            "no permission gives cast terms to a land play",
        ));
    }
    let actions = match (flash, actions) {
        (false, actions) => actions,
        (true, PlayActions::Spells) => PlayActions::SpellsAsFlash,
        (true, PlayActions::Lands | PlayActions::LandsAndSpells | PlayActions::SpellsAsFlash) => {
            return Err(gap(lowering, rule, play_terms::FLASH));
        }
    };
    let permission = PlayPermission {
        zone,
        cards: permitted,
        actions,
        frequency,
        window,
        terms,
    };
    place(lowering, permission).map_err(|name| gap(lowering, rule, name))?;
    let predicate = match mark {
        Some(mark) => Some(marked::predicate(lowering, mark, predicate)?),
        None => predicate,
    };
    let predicate = arrival::joined(arrived, predicate);
    let program = play_permission_program(&[PlayPermissionSpec {
        permission,
        predicate,
        words,
        binds_source,
    }])
    .and_then(|program| match price {
        Some(mana) => with_permission_price(program, mana),
        None => Some(program),
    })
    .ok_or_else(|| refuse(lowering, rule, "no play permission has these operands"))?;
    let (program, gift) = match rider {
        // A permission for a time keeps no link to a gift.
        Some(_) if timed => return Err(gap(lowering, rule, play_terms::EFFECT)),
        Some(rider) => play_rider::attach(lowering, rule, rider, (permitted, zone), program)?,
        None => (program, None),
    };
    Ok(StaticPermission {
        program,
        added,
        gift,
    })
}

fn gap(lowering: &mut Lowering, rule: &ir::PlayerRule, name: &'static str) -> Refused {
    lowering.refuse("PlayerRule", rule, NodeCapability::Engine(name))
}

/// The use limit and the turns of the permission.
fn timing(
    read: &play_terms::Read<'_>,
    timed: bool,
) -> Result<(PlayFrequency, PlayWindow), &'static str> {
    let frequency = if read.limit.is_none() {
        PlayFrequency::Unlimited
    } else if timed
        && matches!(
            read.limit,
            Some(ir::PlayLimit::Total(1) | ir::PlayLimit::EachTurn(1))
        )
    {
        PlayFrequency::Total(1)
    } else if !timed && matches!(read.limit, Some(ir::PlayLimit::EachTurn(1))) {
        PlayFrequency::OnceEachTurn
    } else {
        return Err(play_terms::USE_LIMIT);
    };
    let window = if read.during.is_none() {
        PlayWindow::AnyTurn
    } else if matches!(
        read.during,
        Some(ir::PlayerSet::One(
            ir::PlayerRef::Affected | ir::PlayerRef::AbilityController
        ))
    ) {
        PlayWindow::OwnTurn
    } else {
        return Err(play_terms::TURNS);
    };
    Ok((frequency, window))
}

/// The entry term for the spells that the permission casts. The counters can
/// name every such spell, or the creature spells alone.
fn entry_of(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    entry: EntryTerm,
    spells: &ir::ObjectFilter,
    permitted: PlayPermissionCards,
    permission: Option<&ObjectPredicate>,
) -> Lowered<EntryTerm> {
    // A card's own permission casts the card that the counters name.
    if permitted == PlayPermissionCards::OwnCard {
        return Ok(entry);
    }
    let mut conjuncts = Vec::new();
    conjoin(&mut conjuncts, spells, PlayZone::Exile);
    if conjuncts.is_empty() {
        return Ok(entry);
    }
    let (named, _) = predicate(lowering, rule, conjuncts, false)?;
    let Some(named) = named else {
        return Ok(entry);
    };
    let holds = atoms(permission);
    if atoms(Some(&named)).iter().all(|atom| holds.contains(atom)) {
        return Ok(entry);
    }
    if entry == EntryTerm::PlusOne
        && named == ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit())
    {
        return Ok(EntryTerm::PlusOneCreature);
    }
    Err(gap(
        lowering,
        rule,
        "entry counters for some of the spells that a permission casts",
    ))
}

/// The conjuncts of a predicate.
fn atoms(predicate: Option<&ObjectPredicate>) -> Vec<&ObjectPredicate> {
    let mut found = Vec::new();
    let mut waiting: Vec<_> = predicate.into_iter().collect();
    while let Some(next) = waiting.pop() {
        if let ObjectPredicate::All(members) = next {
            waiting.extend(members.iter());
        } else {
            found.push(next);
        }
    }
    found
}

/// The components of an added cost, which one payment fills (rule 601.2h).
fn added_cost(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    cost: &ir::Operand,
) -> Lowered<Vec<AdditionalCostSpec>> {
    let sacrificed;
    let parts = if let ir::Operand::Cost(cost) = cost {
        cost.parts.as_slice()
    } else if let Some(part) = sacrificed_permanent(cost) {
        sacrificed = [part];
        &sacrificed
    } else {
        return Err(refuse(
            lowering,
            rule,
            "no permission adds a cost of this amount",
        ));
    };
    let mut added = Vec::new();
    for part in parts {
        match casting::components::lower(lowering, part)? {
            Some(components) => added.extend(components),
            None => {
                return Err(lowering.refuse(
                    "CostPart",
                    part,
                    NodeCapability::Engine("this component in an added cost of a permission"),
                ));
            }
        }
    }
    if added.is_empty() || !casting::components::combinable(&added) {
        return Err(lowering.refuse("PlayerRule", rule, casting::components::UNPAYABLE_LIST));
    }
    Ok(added)
}

/// "By sacrificing a creature" can be read as an action of one instruction.
/// The cost part of the same sacrifice pays it (rule 601.2h).
fn sacrificed_permanent(cost: &ir::Operand) -> Option<ir::CostPart> {
    let ir::Operand::List(items) = cost else {
        return None;
    };
    let [ir::Operand::Program(program)] = items.as_slice() else {
        return None;
    };
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects,
        choose: Some(ir::Count::AsManyAsCan(ir::Expr::Constant(1))),
    } = operation
    else {
        return None;
    };
    Some(ir::CostPart::Sacrifice {
        objects: objects.clone(),
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
    })
}

type Selected = (PlayZone, PlayPermissionCards, Vec<ir::ObjectFilter>);

/// The zone, and the filters of the zone's cards: the card itself, the
/// controller's graveyard, the top card of the controller's library or the
/// cards of the source's exile record.
fn cards_of(
    lowering: &Lowering,
    cards: &ir::ObjectSet,
    scope: ScopeKind,
) -> Result<Selected, &'static str> {
    if let Some(filters) = exile_record::record_filters(cards) {
        // The record takes only the cards that an instruction exiles.
        if lowering.exile.has_unrecorded_writer() {
            return Err("record of the cards that a cost or a replacement exiles");
        }
        let (owner, filters) = if scope == ScopeKind::All {
            match filters.as_slice() {
                [] => (RecordOwner::Any, Vec::new()),
                [ir::ObjectFilter::OwnedBy(ir::PlayerSet::OthersThan(ir::PlayerRef::Affected))] => {
                    (RecordOwner::NotPermitted, Vec::new())
                }
                [ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::Affected))] => {
                    (RecordOwner::Permitted, Vec::new())
                }
                _ => return Err("ownership of cards in a shared exile record"),
            }
        } else {
            record_owner(filters)
        };
        return Ok((
            PlayZone::Exile,
            PlayPermissionCards::ExiledWith(owner),
            filters,
        ));
    }
    if let Some((mark, filters)) = marked::zone(cards) {
        return Ok((PlayZone::Exile, PlayPermissionCards::Marked(mark), filters));
    }
    if matches!(cards, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        let zone = match lowering.zones.as_deref() {
            Some([AbilityZone::Graveyard]) => PlayZone::Graveyard,
            Some([AbilityZone::Exile]) => PlayZone::Exile,
            Some(_) | None => return Err("own card permission scope"),
        };
        return Ok((zone, PlayPermissionCards::OwnCard, Vec::new()));
    }
    if let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players:
                    ir::PlayerSet::One(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard,
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = cards
    {
        return Ok((
            PlayZone::Graveyard,
            PlayPermissionCards::ZoneCards,
            vec![filter.clone()],
        ));
    }
    if matches!(
        crate::oracle_node::objects::prefix(cards),
        Ok((
            ir::PlayerRef::Affected | ir::PlayerRef::AbilityController,
            1
        ))
    ) {
        return Ok((
            PlayZone::LibraryTop,
            PlayPermissionCards::ZoneCards,
            Vec::new(),
        ));
    }
    Err(play_terms::card_set_gap(cards))
}

/// "Cards you own exiled with this" (rule 108.3): the owner leaves the filter
/// and goes with the cards of the record.
fn record_owner(filters: Vec<ir::ObjectFilter>) -> (RecordOwner, Vec<ir::ObjectFilter>) {
    let mut owner = RecordOwner::Any;
    let mut rest = Vec::new();
    let mut pending = filters;
    pending.reverse();
    while let Some(filter) = pending.pop() {
        if let ir::ObjectFilter::AllOf(members) = filter {
            pending.extend(members.into_iter().rev());
        } else if matches!(
            filter,
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(
                ir::PlayerRef::Affected | ir::PlayerRef::AbilityController,
            ))
        ) {
            owner = RecordOwner::Permitted;
        } else {
            rest.push(filter);
        }
    }
    (owner, rest)
}

/// The engine reads an own card's permission in that card's zone, and every
/// other permission from a permanent on the battlefield (rule 113.6).
fn place(lowering: &Lowering, permission: PlayPermission) -> Result<(), &'static str> {
    if !permission.is_supported() {
        return Err("limited or unsupported play permission");
    }
    if permission.cards == PlayPermissionCards::OwnCard {
        return Ok(());
    }
    // An emblem's permission is read from the command zone. It has no use
    // limit, because the engine counts uses of a permanent's ability.
    if lowering.origin == AbilityOrigin::Emblem {
        return if lowering.zones.is_none()
            && permission.cards == PlayPermissionCards::ZoneCards
            && permission.frequency == PlayFrequency::Unlimited
        {
            Ok(())
        } else {
            Err("limited permission of an emblem")
        };
    }
    // A permanent's granted ability is read as a printed one.
    if !matches!(
        lowering.zones.as_deref(),
        None | Some([AbilityZone::Battlefield])
    ) {
        return Err("permission outside the battlefield");
    }
    Ok(())
}

/// Add the atoms of `filter` to the conjunction. A filter that only repeats
/// the zone of the permission adds nothing.
fn conjoin<'a>(
    conjuncts: &mut Vec<&'a ir::ObjectFilter>,
    filter: &'a ir::ObjectFilter,
    zone: PlayZone,
) {
    if let ir::ObjectFilter::AllOf(members) = filter {
        for member in members {
            conjoin(conjuncts, member, zone);
        }
        return;
    }
    let repeats_zone = zone == PlayZone::Graveyard
        && matches!(
            filter,
            ir::ObjectFilter::InZone(ir::ZoneScope::Players {
                players: ir::PlayerSet::One(
                    ir::PlayerRef::Affected | ir::PlayerRef::AbilityController
                ),
                zone: ir::EventZone::Graveyard,
            })
        );
    // "A land or a spell" names every card: one of the two takes any.
    let every = matches!(filter, ir::ObjectFilter::Any)
        || matches!(filter, ir::ObjectFilter::AnyOf(members)
            if members.iter().any(|member| matches!(member, ir::ObjectFilter::Any)));
    if !repeats_zone && !every {
        conjuncts.push(filter);
    }
}

/// The shared object predicate over the conjunction, and the subtype words it
/// reads. It may read only characteristics that a card has while it is played,
/// and with `arrivals` how each graveyard card arrived this turn (CR 400.7).
pub(in crate::oracle_node) fn predicate(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    conjuncts: Vec<&ir::ObjectFilter>,
    arrivals: bool,
) -> Lowered<(Option<ObjectPredicate>, Vec<String>)> {
    read_predicate(lowering, rule, conjuncts, arrivals, false)
        .map(|(predicate, words, _)| (predicate, words))
}

fn read_predicate(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    conjuncts: Vec<&ir::ObjectFilter>,
    arrivals: bool,
    source: bool,
) -> Lowered<(Option<ObjectPredicate>, Vec<String>, bool)> {
    if conjuncts.is_empty() {
        return Ok((None, Vec::new(), false));
    }
    let combined = if let [single] = conjuncts.as_slice() {
        (*single).clone()
    } else {
        ir::ObjectFilter::AllOf(conjuncts.into_iter().cloned().gather())
    };
    let mut scope = Scope::default();
    let mut lowered = lowering.field("filter", |lowering| {
        filter::lower_reading(
            lowering,
            &mut scope,
            filter::Reads {
                zone: false,
                exile: false,
                source,
                names: false,
                card_subtypes: true,
                computed: false,
                arrivals,
                stack: false,
                on_stack: false,
                spell_or_permanent: false,
                spell_target: false,
                controlled_target: false,
                caster_is_controller: false,
                target: false,
                rule_numbers: false,
                rule_bounds: false,
                live_permanents: false,
                attached: false,
            },
            &combined,
        )
    })?;
    // The permission program binds the source after any literal subtype words.
    // Its encoder checks that only a creature type choice reads that object.
    let binds_source = source && matches!(lowered.inputs.last(), Some(filter::Input::Source));
    if binds_source {
        lowered.inputs.pop();
    }
    let words = lowered
        .inputs
        .into_iter()
        .map(|input| match input {
            filter::Input::Subtype(word) => Some(word),
            filter::Input::Source
            | filter::Input::Controller
            | filter::Input::Register(_)
            | filter::Input::ChosenX
            | filter::Input::Counted(_)
            | filter::Input::SourceSuccessor
            | filter::Input::EventSuccessor
            | filter::Input::DefendingPlayer
            | filter::Input::ActivePlayer
            | filter::Input::EventObject(_)
            | filter::Input::ControllerGraveyardSize
            | filter::Input::EventAmount
            | filter::Input::EventPlayer => None,
        })
        .gather::<Option<Vec<_>>>();
    match words {
        Some(words)
            if lowered
                .predicate
                .as_ref()
                .is_none_or(spell_cost_predicate_is_supported) =>
        {
            Ok((lowered.predicate, words, binds_source))
        }
        Some(_) | None => Err(refuse(
            lowering,
            rule,
            "no play permission reads this filter",
        )),
    }
}

/// A land is named by its type, subtypes and supertypes alone here, so that a
/// filter of another kind of card is never read as "lands".
fn lands_only(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            members.iter().all(lands_only)
        }
        // "Historic lands" include artifact lands. A type that no permanent
        // has names no land.
        ObjectPredicate::CardTypes(mask) => {
            let permanent = [
                PermanentType::Artifact,
                PermanentType::Creature,
                PermanentType::Enchantment,
                PermanentType::Land,
                PermanentType::Planeswalker,
            ]
            .into_iter()
            .fold(0, |bits, kind| bits | kind.runtime_bit());
            *mask != 0 && *mask & !permanent == 0
        }
        ObjectPredicate::Subtype(_) | ObjectPredicate::Supertype(_) => true,
        ObjectPredicate::Not(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => false,
    }
}

/// Whether no card but a land can satisfy the predicate, as far as its card
/// type atoms say. A land is never cast (rule 305.1).
fn requires_land(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(members) => members.iter().any(requires_land),
        ObjectPredicate::Any(members) => members.iter().all(requires_land),
        ObjectPredicate::CardTypes(mask) => *mask == PermanentType::Land.runtime_bit(),
        ObjectPredicate::Not(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => false,
    }
}

/// The permissions of one printed line in one program, so that they share the
/// line's ability.
pub(super) fn joined(parts: &[NodePart]) -> Option<Program> {
    let mut specs = Vec::with_capacity(parts.len());
    for part in parts {
        let NodeAbility::Static(node) = &part.ability else {
            return None;
        };
        // An added cost belongs to the ability of one permission.
        if !node.additional_costs.is_empty() {
            return None;
        }
        for row in decode_static_play_permissions(&node.program)? {
            specs.push(PlayPermissionSpec {
                permission: row.permission,
                predicate: row.predicate.cloned(),
                words: row.words.iter().map(str::to_owned).collect(),
                binds_source: row.binds_source,
            });
        }
    }
    play_permission_program(&specs)
}

/// Whether a permission of the program can be used only so often.
pub(super) fn is_limited(program: &Program) -> bool {
    decode_static_play_permissions(program).is_some_and(|rows| {
        rows.iter()
            .any(|row| row.permission.frequency != PlayFrequency::Unlimited)
    })
}

#[cfg(test)]
#[path = "play_permission_choice_tests.rs"]
mod choice_tests;
