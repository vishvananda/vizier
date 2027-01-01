//! Owner of a `PlayerRule::PlayPermission` that a resolving spell or ability
//! gives for the cards of an earlier instruction (rules 400.7, 601.3 and
//! 611.2c). The permission is one engine operation over a set register; the
//! action and the filter are its data. The move that found the cards is an
//! ordinary move.
//!
//! The filter is read by the static owner's reader. The set must be cards that
//! an exile moved, because the engine gives a permission only in exile and a
//! set in another zone would give none.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    DurationCondition, DurationKind, DurationObject, DurationPlayer, DurationStep, EntryTerm,
    GrantCost, GrantMana, MAXIMUM_BOUNDED_ITEMS, Operation, PlayActions, PlayFrequency,
    PlayPermission, PlayPermissionCards, PlayTerms, PlayWindow, PlayZone, RegionKind, Register,
    SelectorKind, ValueType,
};

use crate::gather::Gather as _;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::continuous::Effect;
use super::objects::{self, Objects};
use super::{move_results, play_condition, play_terms, players};

fn gap(lowering: &mut Lowering, rule: &ir::PlayerRule, name: &'static str) -> Refused {
    lowering.refuse("PlayerRule", rule, NodeCapability::Engine(name))
}

fn refuse(lowering: &mut Lowering, rule: &ir::PlayerRule, gap: &'static str) -> Refused {
    lowering.refuse("PlayerRule", rule, NodeCapability::Engine(gap))
}

/// Grant the permissions of an effect whose every change is one. `None` is
/// another effect.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
) -> Option<Lowered<()>> {
    // A permission for a whole zone names no cards of an earlier
    // instruction, unless the zone is narrowed to such cards. It is a timed
    // player rule.
    if effect.changes.is_empty() || !effect.changes.iter().all(grantable) {
        return None;
    }
    Some(effect.changes.iter().try_for_each(|change| {
        let ir::Change::PlayerRule(rule) = change else {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("no permission reader for this player rule"),
            ));
        };
        grant(lowering, scope, effect, rule)
    }))
}

/// Whether this change is a permission for cards that an instruction names.
fn grantable(change: &ir::Change) -> bool {
    matches!(
        change,
        ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { cards, .. })
            if !matches!(cards, ir::ObjectSet::Zone { .. }) && !own_library_top(cards)
                || narrowed(cards).is_some()
    )
}

/// The top card of the player's own library, whichever it is at each time.
/// The permission for it is a timed player rule.
fn own_library_top(cards: &ir::ObjectSet) -> bool {
    matches!(
        crate::oracle_node::objects::prefix(cards),
        Ok((
            ir::PlayerRef::Affected | ir::PlayerRef::AbilityController,
            1
        ))
    )
}

/// "You may play those cards this turn. You may play an additional land this
/// turn": the permissions of an effect that states other changes too, and the
/// other changes. They apply together, so the owner of each part lowers it.
pub(super) fn split(effect: &Effect<'_>) -> Option<(Vec<ir::Change>, Vec<ir::Change>)> {
    if !effect.changes.iter().any(grantable) || effect.changes.iter().all(grantable) {
        return None;
    }
    let grants = effect
        .changes
        .iter()
        .filter(|change| grantable(change))
        .cloned()
        .gather();
    let rest = effect
        .changes
        .iter()
        .filter(|change| !grantable(change))
        .cloned()
        .gather();
    Some((grants, rest))
}

fn grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
    rule: &ir::PlayerRule,
) -> Lowered<()> {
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
    // "Once each turn" of an effect that ends with the turn is that many
    // uses.
    let turn_only = matches!(effect.duration, ir::Duration::EndOfTurn);
    // "You may cast it as an Adventure": the permission is for the face that
    // is an Adventure, at that face's own cost (rule 715.3).
    let adventure =
        ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Adventure);
    let (terms, filter) = match terms.as_deref() {
        Some(
            stated @ ir::PlayTerms {
                cost: ir::PlayCost::Using(ir::CostedKeyword::Adventure),
                ..
            },
        ) if matches!(filter, ir::ObjectFilter::Any) => {
            let mut own_cost = stated.clone();
            own_cost.cost = ir::PlayCost::Normal;
            (Some(own_cost), &adventure)
        }
        Some(stated) => (Some(stated.clone()), filter),
        None => (None, filter),
    };
    // "When you play a card this way": the event and its effect.
    let (terms, used) = match terms {
        Some(mut stated) => {
            let used = super::play_grant_use::stated(&mut stated.effects, action);
            (Some(stated), used)
        }
        None => (None, None),
    };
    // "That spell costs {2} less to cast": the one effect that changes a
    // cost.
    let mut cost = None;
    let terms = terms.map(|mut stated| {
        cost = super::play_grant_cost::read(&stated.effects);
        if cost.is_some() {
            stated.effects.clear();
        }
        stated
    });
    let (terms, frequency, condition) =
        grant_terms(terms.as_ref(), cast_effects.as_deref(), turn_only)
            .map_err(|name| gap(lowering, rule, name))?;
    let stated = Stated {
        cards,
        origins: Some(&origins.0),
        action,
        filter,
        terms,
        frequency,
        condition,
        owner: None,
        used: used.as_ref(),
        cost,
    };
    emit(lowering, scope, effect, rule, &stated)
}

/// "You may cast this card from exile as long as ...", gained by cards in
/// exile that `player` owns: one grant of each card of `cards`, for as long as
/// it remains there (rule 400.7), while the condition holds.
pub(super) fn gained(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rule: &ir::PlayerRule,
    condition: &ir::Condition,
    (cards, player): (Register, Register),
) -> Lowered<()> {
    let source = ir::ObjectRef::Source;
    let affected =
        ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let effect = Effect {
        source: &source,
        affected: &affected,
        changes: &[],
        duration: &ir::Duration::Indefinite,
        evaluation: &ir::EffectEvaluation::Snapshot,
    };
    // The set register replaces this set.
    let stated = Stated {
        cards: &ir::ObjectSet::One(ir::ObjectRef::Source),
        origins: None,
        action: &ir::CardPlayAction::CastSpell,
        filter: &ir::ObjectFilter::Any,
        terms: PlayTerms::NORMAL,
        frequency: PlayFrequency::Unlimited,
        condition: Some(condition),
        owner: Some(Owned { cards, player }),
        used: None,
        cost: None,
    };
    emit(lowering, scope, &effect, rule, &stated)
}

/// A group effect joins the actual arrivals, including the performed
/// objects of a payment (118.12 and 400.7j). Keep the empty sets. If no
/// library card moved, the card of the payment still has the permission.
pub(super) fn one_of_exiled(
    lowering: &mut Lowering,
    scope: &mut Scope,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
    until: Option<&ir::Duration>,
) -> Option<Lowered<()>> {
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
    else {
        return None;
    };
    let [ir::Operand::Player(player @ ir::PlayerRef::AbilityController)] = operands.as_slice()
    else {
        return None;
    };
    let ir::EffectSubject::Objects(ir::ObjectSet::Union(parts)) = subject else {
        return None;
    };
    if family != "GroupExiledEffect"
        || form != "OneMayBePlayedBy"
        || !matches!(
            until,
            Some(ir::Duration::UntilEndOfNextTurn(
                ir::PlayerRef::AbilityController
            ))
        )
        || !scope.arrival_paid
    {
        return None;
    }
    // This receipt joins the event card moved as a cost and one later
    // arrival. The order of the two sets has no rules meaning.
    let [a, b] = parts.as_slice() else {
        return None;
    };
    let pair = |paid: &ir::ObjectSet, moved: &ir::ObjectSet| {
        let ir::ObjectSet::One(ir::ObjectRef::Query { .. }) = paid else {
            return None;
        };
        let (_, payment) = super::paid::exiled(scope, paid)?;
        let ir::ObjectSet::One(ir::ObjectRef::Result {
            result,
            index: 0,
            phase: ir::ObjectPhase::After,
        }) = moved
        else {
            return None;
        };
        move_results::exiled_one(scope, result.0).then_some((payment, result.0))
    };
    let (payment, result) = pair(a, b).or_else(|| pair(b, a))?;
    let duration = deadline(until?, player)?;
    Some((|| {
        let arrivals = move_results::exiled_arrivals(scope, result).ok_or_else(|| {
            lowering.refuse(
                "EffectSubject",
                subject,
                NodeCapability::Engine("unbound group exile receipt"),
            )
        })?;
        let joined = super::card_sets::union(scope, payment, arrivals);
        let player = scope.controller();
        let expiry = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: expiry,
            value: duration,
        });
        scope.emitter.push(Operation::EmitPlayPermission {
            permission: PlayPermission {
                zone: PlayZone::Exile,
                cards: PlayPermissionCards::Granted,
                actions: PlayActions::LandsAndSpells,
                frequency: PlayFrequency::Total(1),
                window: PlayWindow::AnyTurn,
                terms: PlayTerms::NORMAL,
            },
            predicate: None,
            inputs: vec![joined, player, expiry],
        });
        Ok(())
    })())
}

/// "You may play one of those cards this turn" can be written as an action
/// with a use limit. A limit in total is the count of the grant's uses, and a
/// limit each turn is too for an effect that ends with the turn. `None` is
/// another action.
pub(super) fn limited_action(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
    rule: &ir::PlayerRule,
) -> Option<Lowered<()>> {
    let (operation, limit, during) = super::library_access::play_permission::offered_play(rule)?;
    let ir::Operation::PlayCards {
        actor,
        action,
        cards,
        count,
        terms,
        group,
    } = operation
    else {
        return None;
    };
    let (uses, each_turn) = match limit {
        Some(ir::PlayLimit::EachTurn(uses)) => (uses, true),
        Some(ir::PlayLimit::Total(uses)) => (uses, false),
        Some(ir::PlayLimit::OnePerCardType(_) | ir::PlayLimit::OnePerColorEachTurn) | None => {
            return None;
        }
    };
    // The permission is over cards of an earlier instruction.
    if (matches!(cards, ir::ObjectSet::Zone { .. }) && narrowed(cards).is_none())
        || during.is_some()
    {
        return None;
    }
    let held = matches!(
        count,
        ir::Count::UpTo(ir::Expr::Constant(held)) | ir::Count::Exactly(ir::Expr::Constant(held))
            if *held == *uses
    );
    let uses = u8::try_from(*uses)
        .ok()
        .filter(|uses| (1..=253).contains(uses));
    let (Some(uses), true) = (uses, held) else {
        return None;
    };
    if each_turn && !matches!(effect.duration, ir::Duration::EndOfTurn)
        || !matches!(
            actor,
            ir::PlayerSet::One(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController)
        )
        || group.is_some()
    {
        return None;
    }
    Some((|| {
        let (terms, frequency, condition) = grant_terms(Some(terms.as_ref()), None, false)
            .map_err(|name| gap(lowering, rule, name))?;
        if frequency != PlayFrequency::Unlimited {
            return Err(gap(lowering, rule, play_terms::USE_LIMIT));
        }
        // The words name a spell, so they read the face that is cast and
        // not the card (rules 601.3e and 715.3a).
        let (cards, filter) = if let ir::ObjectSet::Matching { objects, filter } = cards {
            (objects.as_ref(), filter)
        } else {
            (cards, &ir::ObjectFilter::Any)
        };
        let stated = Stated {
            cards,
            origins: None,
            action,
            filter,
            terms,
            frequency: PlayFrequency::Total(uses),
            condition,
            owner: None,
            used: None,
            cost: None,
        };
        emit(lowering, scope, effect, rule, &stated)
    })())
}

/// "Until end of turn, you may cast a creature spell from among cards exiled
/// with this artifact": one play over every card of a record, also one that
/// is exiled later (rule 611.2c). It is the timed permission with one use.
/// `None` is another action.
pub(super) fn zone_action(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    rule: &ir::PlayerRule,
) -> Option<Lowered<()>> {
    let (play, limit, during) = super::library_access::play_permission::offered_play(rule)?;
    let ir::Operation::PlayCards {
        actor: ir::PlayerSet::One(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController),
        action,
        cards,
        count: ir::Count::UpTo(ir::Expr::Constant(1)) | ir::Count::Exactly(ir::Expr::Constant(1)),
        terms,
        group: None,
    } = play
    else {
        return None;
    };
    let (cards, filter) = if let ir::ObjectSet::Matching { objects, filter } = cards {
        (objects.as_ref(), filter.clone())
    } else {
        (cards, ir::ObjectFilter::Any)
    };
    if !matches!(limit, Some(ir::PlayLimit::EachTurn(1)))
        || during.is_some()
        || terms.limit.is_some()
        || super::exile_record::zone(cards).is_none()
    {
        return None;
    }
    let mut terms = terms.clone();
    terms.limit = Some(ir::PlayLimit::EachTurn(1));
    let changes = [ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
        cards: cards.clone(),
        origins: ir::CardPlayOrigins(vec![ir::EventZone::Exile]),
        action: action.clone(),
        filter,
        terms: Some(terms),
        cast_effects: None,
        counter_payment: None,
    })];
    let effect = Effect {
        source: effect.source,
        affected: effect.affected,
        changes: &changes,
        duration: effect.duration,
        evaluation: effect.evaluation,
    };
    super::continuous::player_rules_for_a_time(lowering, scope, operation, &effect)
}

/// "For each of those cards, its owner may play it": one permission for each
/// player over the cards of an earlier exile that the player owns. Every
/// card gets the permission that a pass over it would give, so the loop over
/// cards is a loop over players. `None` is another loop.
pub(super) fn to_owners(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let ir::Instruction::ForEachObject {
        objects,
        binding,
        body,
    } = instruction
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateContinuousEffect {
                    source,
                    affected:
                        affected @ ir::EffectSubjects::Players(ir::PlayerSet::One(
                            ir::PlayerRef::OwnerOf(owned),
                        )),
                    changes,
                    duration,
                    evaluation,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [ir::Change::PlayerRule(rule @ ir::PlayerRule::PlayPermission { .. })] = changes.as_slice()
    else {
        return None;
    };
    let ir::PlayerRule::PlayPermission { cards, .. } = rule else {
        return None;
    };
    let bound =
        |named: &ir::ObjectRef| matches!(named, ir::ObjectRef::Bound(id) if id.0 == binding.0);
    if !bound(owned) || !matches!(cards, ir::ObjectSet::One(card) if bound(card)) {
        return None;
    }
    // The loop is over cards that an instruction put into exile.
    let moved = narrowed(objects).map_or(objects, |(set, ..)| set);
    moved_by(moved)?;
    let effect = Effect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    };
    Some(owners_grants(lowering, scope, objects, &effect, rule))
}

fn owners_grants(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    effect: &Effect<'_>,
    rule: &ir::PlayerRule,
) -> Lowered<()> {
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
        return Err(gap(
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
    let (terms, frequency, condition) =
        grant_terms(terms.as_deref(), cast_effects.as_deref(), false)
            .map_err(|name| gap(lowering, rule, name))?;
    // A count of uses is of one grant, not of one for each owner.
    if frequency != PlayFrequency::Unlimited {
        return Err(gap(lowering, rule, play_terms::USE_LIMIT));
    }
    let moved = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, objects)
    })?;
    let Objects::Set(moved, _) = moved else {
        return Err(gap(lowering, rule, "permission for this set of cards"));
    };
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, &ir::PlayerSet::All)
    })?;
    players::each_player(
        scope,
        visited,
        players::Timing::TurnOrder,
        |scope, player| {
            let owned = scope.emitter.register(ValueType::ObjectSet);
            scope
                .emitter
                .require(vizier_rules::Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: owned,
                selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                inputs: vec![moved, player],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            let stated = Stated {
                cards,
                origins: Some(&origins.0),
                action,
                filter,
                terms,
                frequency,
                condition,
                owner: Some(Owned {
                    cards: owned,
                    player,
                }),
                used: None,
                cost: None,
            };
            emit(lowering, scope, effect, rule, &stated)
        },
    )
}

/// The part of a loop over cards that one owner has.
#[derive(Clone, Copy)]
struct Owned {
    cards: Register,
    player: Register,
}

/// "If that spell is countered this way, exile it instead ... You may play
/// it": a counter into exile whose card a later instruction permits. One walk
/// over the later instructions of such a counter.
pub(super) fn note_countered(
    scope: &mut Scope,
    result: u32,
    operation: &ir::Operation,
    later: &[ir::Instruction],
) {
    let exiles = matches!(
        operation,
        ir::Operation::Counter {
            destination: ir::MovementDestination::Exile { .. },
            ..
        }
    );
    if exiles && result != u32::MAX && (permits_later(result, later) || casts_later(result, later))
    {
        scope.countered = Some(Countered {
            result,
            spell: None,
        });
    }
}

/// "Exile target creature until this leaves. You may cast that card": the
/// move and the return are one effect of the engine, which reports no
/// arrivals. The card is the successor of the object that was read before.
pub(super) fn note_temporary_exile(
    scope: &mut Scope,
    result: u32,
    target: Register,
    later: &[ir::Instruction],
) {
    if result != u32::MAX && permits_later(result, later) {
        let object = super::game_action::target_object(scope, target);
        scope.countered = Some(Countered {
            result,
            spell: Some(object),
        });
    }
}

/// Whether a later instruction permits the cards that this one moved.
pub(super) fn permits_later(result: u32, later: &[ir::Instruction]) -> bool {
    struct Permits(u32, bool);
    impl Visitor for Permits {
        fn operation(&mut self, operation: &ir::Operation) -> bool {
            if let ir::Operation::CreateContinuousEffect { changes, .. } = operation {
                self.1 |= changes.iter().any(|change| {
                    matches!(
                        change,
                        ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { cards, .. })
                            if moved_by(cards) == Some(self.0)
                    )
                });
            }
            !self.1
        }
    }
    let mut permits = Permits(result, false);
    for instruction in later {
        instruction.walk(&mut permits);
    }
    permits.1
}

/// Whether a later instruction casts the card that this one moved, as it
/// resolves.
fn casts_later(result: u32, later: &[ir::Instruction]) -> bool {
    struct Casts(u32, bool);
    impl Visitor for Casts {
        fn operation(&mut self, operation: &ir::Operation) -> bool {
            if let ir::Operation::PlayCards { cards, .. } = operation {
                self.1 |= moved_by(cards) == Some(self.0);
            }
            !self.1
        }
    }
    let mut casts = Casts(result, false);
    for instruction in later {
        instruction.walk(&mut casts);
    }
    casts.1
}

/// The card of the spell that was countered into exile, when `cards` names
/// it. It is empty when the spell was not countered into exile.
pub(super) fn countered_card(scope: &mut Scope, cards: &ir::ObjectSet) -> Option<Register> {
    let Countered { result, spell } = scope.countered?;
    let spell = spell?;
    (moved_by(cards) == Some(result)).then(|| exiled_successor(scope, spell))
}

/// What a grant states. The origins are absent where the set of cards alone
/// names the zone.
struct Stated<'a> {
    cards: &'a ir::ObjectSet,
    origins: Option<&'a [ir::EventZone]>,
    action: &'a ir::CardPlayAction,
    filter: &'a ir::ObjectFilter,
    terms: PlayTerms,
    frequency: PlayFrequency,
    condition: Option<&'a ir::Condition>,
    /// The cards and the player, where the grant is one owner's part.
    owner: Option<Owned>,
    /// The effect of each use of the grant.
    used: Option<&'a ir::Program>,
    /// The cost change of a spell that is cast by the grant.
    cost: Option<GrantCost>,
}

fn emit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
    rule: &ir::PlayerRule,
    stated: &Stated<'_>,
) -> Lowered<()> {
    let &Stated {
        cards,
        origins,
        action,
        filter,
        terms,
        frequency,
        condition,
        owner,
        used,
        cost,
    } = stated;
    let ir::EffectSubjects::Players(ir::PlayerSet::One(player)) = effect.affected else {
        return Err(gap(lowering, rule, "permission for another set of players"));
    };
    let (cards, stated_zone, tests) = narrowed(cards)
        .map_or((cards, None, Vec::new()), |(set, zone, tests)| {
            (set, Some(zone), tests)
        });
    // "You may cast this card from your graveyard": an ability that works
    // only there has its own card there.
    let own = matches!(cards, ir::ObjectSet::One(ir::ObjectRef::Source))
        && lowering.zones.as_deref() == Some(&[crate::AbilityZone::Graveyard]);
    // "You may cast this card for as long as it remains exiled", after an
    // ability that exiled its own card: an ability that works in exile has no
    // later object of its card there.
    let exiled_self = matches!(cards, ir::ObjectSet::One(ir::ObjectRef::Source))
        && while_exiled_self(effect.duration)
        && lowering
            .zones
            .as_deref()
            .is_some_and(|zones| !zones.contains(&crate::AbilityZone::Exile));
    let source = if let Some(owned) = owner {
        Source::Fixed { set: owned.cards }
    } else if exiled_self {
        Source::ExiledSelf
    } else if own {
        Source::OwnGraveyard
    } else {
        card_source(scope, cards).map_err(|name| gap(lowering, rule, name))?
    };
    let zone = source.zone();
    // The grant is over one zone, so it would keep cards that left that zone.
    if stated_zone.is_some_and(|stated| stated != zone) {
        return Err(gap(lowering, rule, "permission for this set of cards"));
    }
    let zone = named_zone(zone, origins)
        .ok_or_else(|| refuse(lowering, rule, "no permission for cards in these zones"))?;
    // Only the player who looked at a face-down card may play it (rule
    // 406.3b), and only the controller of this effect is known to have.
    if matches!(source, Source::Looked { .. })
        && !matches!(player, ir::PlayerRef::AbilityController)
    {
        return Err(gap(lowering, rule, FACE_DOWN_UNSEEN));
    }
    // The offers of a graveyard are those of its owner.
    if matches!(zone, PlayZone::Graveyard | PlayZone::GraveyardOrExile)
        && !matches!(player, ir::PlayerRef::AbilityController)
    {
        return Err(gap(
            lowering,
            rule,
            "permission for another player's graveyard",
        ));
    }
    let actions = match action {
        ir::CardPlayAction::CastSpell => PlayActions::Spells,
        ir::CardPlayAction::PlayLand => PlayActions::Lands,
        ir::CardPlayAction::Either => PlayActions::LandsAndSpells,
    };
    // "For as long as you control this": the engine ends it when the
    // permitted player loses control of the source (rule 611.2b).
    let controlled = matches!(player, ir::PlayerRef::AbilityController)
        && matches!(
            effect.duration,
            ir::Duration::WhileControlled {
                player: ir::PlayerRef::AbilityController,
                object: ir::ObjectRef::Source,
            }
        );
    let duration = if controlled {
        Some(DurationKind::WhileConditions(vec![
            DurationCondition::ObjectControlledBy {
                object: DurationObject::Source,
                player: DurationPlayer::EffectController,
            },
        ]))
    } else {
        duration(effect.duration, source, player)
    }
    .ok_or_else(|| gap(lowering, rule, "this duration of a permission"))?;
    let conjuncts = tests
        .into_iter()
        .chain((!matches!(filter, ir::ObjectFilter::Any)).then_some(filter))
        .gather();
    let (predicate, words) =
        super::library_access::permission_predicate(lowering, rule, conjuncts, false)?;
    let (window, predicate, words) = if let Some(condition) = condition {
        // The window takes the one predicate of the instruction, and a count
        // of uses would be spent through a closed window.
        let Some(stated) = lowering.field("condition", |lowering| {
            play_condition::read(lowering, scope, condition)
        })?
        else {
            return Err(gap(lowering, rule, play_condition::GAP));
        };
        if predicate.is_some() || !words.is_empty() || frequency != PlayFrequency::Unlimited {
            return Err(gap(lowering, rule, play_condition::GAP));
        }
        (stated.window, stated.predicate, stated.words)
    } else {
        (PlayWindow::AnyTurn, predicate, words)
    };
    let frequency = match source {
        Source::Arrived { single: true, .. } if frequency == PlayFrequency::Unlimited => {
            PlayFrequency::Total(1)
        }
        Source::Arrived { .. }
        | Source::Exiled(_)
        | Source::Joined(_)
        | Source::ExiledSelf
        | Source::OwnGraveyard
        | Source::ExileTarget
        | Source::Milled(_)
        | Source::Looked { .. }
        | Source::Countered { .. }
        | Source::Offered(_)
        | Source::EventCard
        | Source::Fixed { .. }
        | Source::Own { .. }
        | Source::Chosen { .. } => frequency,
    };
    // The engine finds the condition of a grant by its program.
    if scope.emitter.grants_play(false) && window.is_gated() || scope.emitter.grants_play(true) {
        return Err(gap(lowering, rule, play_condition::GAP));
    }

    let mut inputs = Vec::with_capacity(words.len() + 3);
    for value in words {
        let out = scope.emitter.register(ValueType::Subtype);
        scope.emitter.push(Operation::ConstSubtype { out, value });
        inputs.push(out);
    }
    inputs.push(card_set(lowering, scope, cards, source)?);
    inputs.push(match owner {
        Some(owned) => owned.player,
        None => lowering.field("affected", |lowering| {
            players::lower_player(lowering, scope, player)
        })?,
    });
    let expiry = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: expiry,
        value: duration,
    });
    inputs.push(expiry);
    if let Some(cost) = cost {
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::ConstInt {
            out,
            value: cost.code(),
        });
        inputs.push(out);
    }
    if let Some(body) = used {
        inputs.push(super::play_grant_use::lower(lowering, scope, rule, body)?);
    }
    let permission = PlayPermission {
        zone,
        cards: PlayPermissionCards::Granted,
        actions,
        frequency,
        window,
        terms,
    };
    if terms.graveyard == vizier_rules::SpellGraveyard::OwnersLibraryBottom
        && !permission.is_supported()
    {
        return Err(gap(lowering, rule, "terms of the library-bottom grant"));
    }
    scope.emitter.push(Operation::EmitPlayPermission {
        permission,
        predicate,
        inputs,
    });
    Ok(())
}

/// The zone of a grant whose cards are in `zone`, when it is the zone that
/// the permission names. A milled card can be where a replacement sent it,
/// so the permission for it names exile beside the graveyard (rule 701.17c).
/// One grant covers both, and its count of uses is one count.
fn named_zone(zone: PlayZone, origins: Option<&[ir::EventZone]>) -> Option<PlayZone> {
    let exile = |named: &ir::EventZone| matches!(named, ir::EventZone::Exile);
    let graveyard = |named: &ir::EventZone| matches!(named, ir::EventZone::Graveyard);
    let fits = match zone {
        PlayZone::Exile => origins.is_none_or(|named| matches!(named, [one] if exile(one))),
        PlayZone::Graveyard => {
            if let Some([first, second]) = origins {
                return (exile(first) && graveyard(second) || graveyard(first) && exile(second))
                    .then_some(PlayZone::GraveyardOrExile);
            }
            origins.is_none_or(|named| matches!(named, [one] if graveyard(one)))
        }
        PlayZone::LibraryTop | PlayZone::GraveyardOrExile => false,
    };
    fits.then_some(zone)
}

/// The terms of a grant, its count of uses and its condition.
type Granted<'a> = (PlayTerms, PlayFrequency, Option<&'a ir::Condition>);

/// The terms that the casting code applies to a granted permission. The
/// error is the engine gap that another term needs.
fn grant_terms<'a>(
    terms: Option<&'a ir::PlayTerms>,
    cast_effects: Option<&'a [ir::PermissionCastEffect]>,
    turn_only: bool,
) -> Result<Granted<'a>, &'static str> {
    let mut read = play_terms::read(terms, cast_effects)?;
    read.price_in_life();
    let uses = match read.limit {
        None => None,
        // "You may play one of those cards": the grant counts its uses.
        Some(ir::PlayLimit::Total(uses)) => Some(uses),
        Some(ir::PlayLimit::EachTurn(uses)) if turn_only => Some(uses),
        Some(
            ir::PlayLimit::EachTurn(_)
            | ir::PlayLimit::OnePerCardType(_)
            | ir::PlayLimit::OnePerColorEachTurn,
        ) => return Err(play_terms::USE_LIMIT),
    };
    let frequency = match uses {
        None => PlayFrequency::Unlimited,
        Some(uses) => u8::try_from(*uses)
            .ok()
            .filter(|uses| (1..=253).contains(uses))
            .map(PlayFrequency::Total)
            .ok_or(play_terms::USE_LIMIT)?,
    };
    if read.during.is_some() {
        return Err(play_terms::TURNS);
    }
    if read.added.is_some() {
        return Err(play_terms::ADDED_COST);
    }
    if read.alternate.is_some() {
        return Err(play_terms::ALTERNATE);
    }
    if read.cast_filter.is_some() {
        return Err(play_terms::SECOND_FILTER);
    }
    // The terms have no code for both.
    if read.terms.life && read.terms.mana == GrantMana::ColorlessAsAnyColor {
        return Err(play_terms::MANA);
    }
    if read.terms.entry != EntryTerm::None {
        return Err(play_terms::ENTRY);
    }
    Ok((read.terms, frequency, read.condition))
}

/// An exile of one object that reports no arrivals, as a counter into exile:
/// the number of its instruction, and the object once it is read.
#[derive(Debug, Clone, Copy)]
pub(super) struct Countered {
    pub(super) result: u32,
    pub(super) spell: Option<Register>,
}

/// Where the permitted cards are.
#[derive(Debug, Clone, Copy)]
enum Source {
    /// The arrivals that an offered exile of this instruction kept.
    Offered(u32),
    /// The arrivals of the exile of this instruction.
    Exiled(u32),
    /// The cards of several exiles of this program together: the result of
    /// the last one.
    Joined(u32),
    /// The card of the source, which the ability moved to exile.
    ExiledSelf,
    /// An announced card in the exile record of the source.
    ExileTarget,
    /// Announced cards of the controller's graveyard.
    OwnGraveyard,
    /// The arrivals of the controller's mill of this instruction.
    Milled(u32),
    /// The new objects in exile of the move of this instruction, from its
    /// receipt. `single` is a move that the compiler cannot bound to one
    /// card, where the permission names one.
    Arrived {
        result: u32,
        set: Register,
        single: bool,
    },
    /// The arrivals of a face-down exile of this instruction that the
    /// controller may look at.
    Looked { result: u32, set: Register },
    /// The card that a countered spell of this instruction became in exile.
    Countered { result: u32, spell: Register },
    /// The card that the event put into a graveyard.
    EventCard,
    /// The cards of one owner in a loop over cards of an exile.
    Fixed { set: Register },
    /// The part that one player owns of the arrivals of an exile of every
    /// player's own cards.
    Own { arrived: Register, player: Register },
    /// The cards that the choice of this instruction took from a domain whose
    /// every card is in one zone.
    Chosen {
        result: u32,
        set: Register,
        zone: PlayZone,
    },
}

impl Source {
    const fn zone(self) -> PlayZone {
        match self {
            Self::Exiled(_)
            | Self::Joined(_)
            | Self::Offered(_)
            | Self::ExiledSelf
            | Self::ExileTarget
            | Self::Arrived { .. }
            | Self::Looked { .. }
            | Self::Own { .. }
            | Self::Fixed { .. }
            | Self::Countered { .. } => PlayZone::Exile,
            Self::OwnGraveyard | Self::Milled(_) | Self::EventCard => PlayZone::Graveyard,
            Self::Chosen { zone, .. } => zone,
        }
    }
}

/// The choice whose cards a set names, and whether it names one card.
fn named_choice(cards: &ir::ObjectSet) -> Option<(u32, bool)> {
    if let ir::ObjectSet::Selected(result)
    | ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = cards
    {
        return Some((result.0, false));
    }
    if let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    }) = cards
    {
        return Some((result.0, true));
    }
    None
}

/// The one zone of every card of the domain of a choice, when the program
/// shows it: the arrivals of a noted exile or mill, the exile zone, the
/// controller's graveyard, or a part of one of those. A part is at most as
/// large as the printed domain, so the walk is linear in it.
pub(super) fn domain_zone(scope: &Scope, objects: &ir::ObjectSet) -> Option<PlayZone> {
    if let Some((result, _)) = move_results::arrival_source(objects) {
        return if move_results::exiled(scope, result) {
            Some(PlayZone::Exile)
        } else if move_results::milled_by_controller(scope, result) {
            Some(PlayZone::Graveyard)
        } else {
            scope.card_selections.get(&result).copied()
        };
    }
    if let ir::ObjectSet::Zone {
        scope: zone,
        kind: ir::ObjectKind::Card,
        ..
    } = objects
    {
        if matches!(
            zone,
            ir::ZoneScope::Shared(ir::EventZone::Exile)
                | ir::ZoneScope::Players {
                    zone: ir::EventZone::Exile,
                    ..
                }
        ) {
            return Some(PlayZone::Exile);
        }
        return matches!(
            zone,
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            }
        )
        .then_some(PlayZone::Graveyard);
    }
    if let ir::ObjectSet::Matching { objects, .. } | ir::ObjectSet::Difference { objects, .. } =
        objects
    {
        return domain_zone(scope, objects);
    }
    if let ir::ObjectSet::Selected(result) = objects {
        return scope.card_selections.get(&result.0).copied();
    }
    if let ir::ObjectSet::Union(parts) = objects {
        let (first, rest) = parts.split_first()?;
        let zone = domain_zone(scope, first)?;
        return rest
            .iter()
            .all(|part| domain_zone(scope, part) == Some(zone))
            .then_some(zone);
    }
    None
}

const FACE_DOWN_UNSEEN: &str = "permission for a face down card that its player may not see";

/// A set of the cards of an earlier instruction that are still in a zone:
/// "those cards that remain exiled", or the cards of the exile zone that are
/// among them and pass other tests. The result names the set, the zone and the
/// tests.
pub(super) type Narrowed<'a> = (&'a ir::ObjectSet, PlayZone, Vec<&'a ir::ObjectFilter>);

pub(super) fn narrowed(cards: &ir::ObjectSet) -> Option<Narrowed<'_>> {
    if let ir::ObjectSet::InZone { objects, zone } = cards {
        let zone = if matches!(zone, ir::EventZone::Exile) {
            PlayZone::Exile
        } else if matches!(zone, ir::EventZone::Graveyard) {
            PlayZone::Graveyard
        } else {
            return None;
        };
        return Some((objects, zone, Vec::new()));
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
        kind: ir::ObjectKind::Card,
        filter,
    } = cards
    else {
        return None;
    };
    let conjuncts = if let ir::ObjectFilter::AllOf(members) = filter {
        members.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut set = None;
    let mut tests = Vec::with_capacity(conjuncts.len());
    for conjunct in conjuncts {
        if let ir::ObjectFilter::InSet(objects) = conjunct {
            if set.replace(objects.as_ref()).is_some() {
                return None;
            }
        } else {
            tests.push(conjunct);
        }
    }
    Some((set?, PlayZone::Exile, tests))
}

/// The proof of where a set of cards is. A set in another zone than its
/// grant names would give no permission.
fn card_source(scope: &mut Scope, cards: &ir::ObjectSet) -> Result<Source, &'static str> {
    // "One of the exiled cards", where two instructions exiled them.
    if let ir::ObjectSet::Union(parts) = cards {
        return joined_source(scope, parts);
    }
    if let Some((result, one)) = named_choice(cards)
        && let Some(zone) = scope.card_selections.get(&result).copied()
        && let Some((set, maximum)) = scope.selections.get(&result).copied()
    {
        // "That card" after a choice of several would not say which.
        if one && maximum != 1 {
            return Err("permission for one of several chosen cards");
        }
        return Ok(Source::Chosen { result, set, zone });
    }
    if let ir::ObjectSet::Targets(slot) = cards {
        return scope
            .bindings
            .group(slot.0)
            .filter(|group| {
                scope
                    .bindings
                    .own_graveyard_targets
                    .contains(&group.targets)
            })
            .map(|_| Source::OwnGraveyard)
            .ok_or("permission for target cards");
    }
    if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = cards {
        let target = scope
            .bindings
            .target(slot.0, *index)
            .ok_or("permission for target cards")?;
        if scope
            .bindings
            .linked_exile_targets
            .contains(&target.register)
        {
            return Ok(Source::ExileTarget);
        }
        return scope
            .bindings
            .own_graveyard_targets
            .contains(&target.register)
            .then_some(Source::OwnGraveyard)
            .ok_or("permission for target cards");
    }
    // "The cards they exiled this way": the part that this player owns of an
    // exile of every player's own cards.
    if let ir::ObjectSet::MovedBy {
        result,
        phase: ir::ObjectPhase::After,
        player: ir::PlayerRef::Bound(member),
    } = cards
        && let Some((binding, player)) = scope.loop_player
        && binding == member.0
        && scope.each_player_moves.contains(&result.0)
        && let Some(arrived) = scope.own_arrivals
    {
        return Ok(Source::Own { arrived, player });
    }
    if let Some(Countered {
        result,
        spell: Some(spell),
    }) = scope.countered
        && moved_by(cards) == Some(result)
    {
        return Ok(Source::Countered { result, spell });
    }
    if objects::graveyard_event_destination(cards) {
        return Ok(Source::EventCard);
    }
    // The engine reads a permission over a whole zone only from a permanent.
    if matches!(cards, ir::ObjectSet::Zone { .. }) {
        return Err("permission over a zone that a resolution cannot fix");
    }
    if let Some((result, set)) = super::paid::exiled(scope, cards) {
        return Ok(Source::Arrived {
            result,
            set,
            single: false,
        });
    }
    if let Some((result, set)) = super::scan::named(scope, cards) {
        return Ok(Source::Arrived {
            result,
            set,
            single: false,
        });
    }
    let result = moved_by(cards).ok_or_else(|| play_terms::card_set_gap(cards))?;
    if !matches!(cards, ir::ObjectSet::Matching { .. })
        && super::play_offered_exile::kept(scope, result)
    {
        return Ok(Source::Offered(result));
    }
    if let Some(moved) = scope.face_down_moves.get(&result).copied() {
        if !moved.seen || matches!(cards, ir::ObjectSet::Matching { .. }) {
            return Err(FACE_DOWN_UNSEEN);
        }
        return Ok(Source::Looked {
            result,
            set: moved.arrivals,
        });
    }
    if move_results::milled(scope, result) {
        return Ok(Source::Milled(result));
    }
    // A transition moved one object or one announced group. "That card" after
    // a move of several cards would not say which.
    let transition = scope.transition_producers.contains(&result)
        || scope.transitions_after.contains_key(&result);
    let exiled = transition
        || if matches!(cards, ir::ObjectSet::One(_)) {
            move_results::exiled_one(scope, result)
        } else {
            move_results::exiled(scope, result)
        };
    if exiled {
        return Ok(Source::Exiled(result));
    }
    // A move that was noted for its receipt, as of an object that left the
    // battlefield. A filter of its arrivals has no reader here.
    if !matches!(cards, ir::ObjectSet::Matching { .. })
        && let Some(arrived) = super::receipt::arrivals(scope, result)
        && arrived.zone == RegionKind::Exile
        && (arrived.one || arrived.remainder || !matches!(cards, ir::ObjectSet::One(_)))
    {
        // "Exile one of them ... play the exiled card": the text names one
        // card of a move of a remainder, so one use names it. After a move of
        // a printed number of cards, "that card" would not say which.
        return Ok(Source::Arrived {
            result,
            set: arrived.set,
            single: !arrived.one && matches!(cards, ir::ObjectSet::One(_)),
        });
    }
    Err("permission cards outside exile")
}

/// Cards that several instructions of this program put into exile. The set
/// itself is lowered as the union of their arrivals.
fn joined_source(scope: &mut Scope, parts: &[ir::ObjectSet]) -> Result<Source, &'static str> {
    let mut last = None;
    for part in parts {
        last = match card_source(scope, part)? {
            Source::Exiled(result) | Source::Arrived { result, .. } => Some(result),
            Source::Joined(_)
            | Source::ExiledSelf
            | Source::Offered(_)
            | Source::OwnGraveyard
            | Source::ExileTarget
            | Source::Milled(_)
            | Source::Looked { .. }
            | Source::Countered { .. }
            | Source::EventCard
            | Source::Fixed { .. }
            | Source::Own { .. }
            | Source::Chosen { .. } => return Err("permission for this set of cards"),
        };
    }
    last.map(Source::Joined)
        .ok_or("permission for this set of cards")
}

/// The instruction whose moved cards a set names.
pub(super) fn moved_by(cards: &ir::ObjectSet) -> Option<u32> {
    let named = if let ir::ObjectSet::Matching { objects, .. } = cards {
        objects.as_ref()
    } else {
        cards
    };
    if let Some((result, zone)) = move_results::arrival_source(named) {
        return matches!(
            zone,
            None | Some(ir::EventZone::Exile | ir::EventZone::Graveyard)
        )
        .then_some(result);
    }
    if let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    }) = named
    {
        return Some(result.0);
    }
    None
}

/// The set register of the permitted cards.
fn card_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: &ir::ObjectSet,
    source: Source,
) -> Lowered<Register> {
    if let Source::Arrived { set, .. }
    | Source::Looked { set, .. }
    | Source::Chosen { set, .. }
    | Source::Fixed { set } = source
    {
        return Ok(set);
    }
    if matches!(source, Source::Offered(_)) {
        let controller = players::lower_player(lowering, scope, &ir::PlayerRef::AbilityController)?;
        return super::play_offered_exile::arrivals(scope, controller).ok_or_else(|| {
            let refused = NodeCapability::Engine("move arrivals that a permission cannot name");
            lowering.refuse("ObjectSet", cards, refused)
        });
    }
    // A spell that was not countered into exile left no card there.
    if let Source::Countered { spell, .. } = source {
        return Ok(exiled_successor(scope, spell));
    }
    if matches!(source, Source::ExiledSelf) {
        return match scope.source_object() {
            Some(object) => Ok(exiled_successor(scope, object)),
            None => Err(lowering.refuse(
                "ObjectSet",
                cards,
                NodeCapability::Engine("move arrivals that a permission cannot name"),
            )),
        };
    }
    if matches!(source, Source::EventCard)
        && let Objects::Set(set, _) = lowering.field("cards", |lowering| {
            objects::lower_objects(lowering, scope, cards)
        })?
    {
        return Ok(set);
    }
    if let Source::Own { arrived, player } = source {
        let out = scope.emitter.register(ValueType::ObjectSet);
        scope
            .emitter
            .require(vizier_rules::Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetOwnedByPlayer,
            inputs: vec![arrived, player],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        return Ok(out);
    }
    // Every arrival of a noted move is read as it is: the engine leaves out a
    // card that is not in exile.
    if !matches!(cards, ir::ObjectSet::Matching { .. })
        && let Source::Exiled(result) = source
        && let Some(arrived) = move_results::exiled_arrivals(scope, result)
    {
        return Ok(arrived);
    }
    if !matches!(cards, ir::ObjectSet::Matching { .. })
        && let Source::Milled(result) = source
        && let Some(arrived) = move_results::arrivals(lowering, scope, cards, result)
    {
        return arrived;
    }
    let lowered = lowering.field("cards", |lowering| {
        objects::lower_objects(lowering, scope, cards)
    })?;
    let object = match lowered {
        Objects::Set(set, _) => return Ok(set),
        Objects::One(object) if object.value_type == ValueType::Object => object,
        // An announced card is read where it is as the ability resolves.
        Objects::One(target) if target.value_type == ValueType::Target => {
            super::game_action::target_object(scope, target)
        }
        Objects::One(_) => {
            return Err(lowering.refuse(
                "ObjectSet",
                cards,
                NodeCapability::Engine("move arrivals that a permission cannot name"),
            ));
        }
    };
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope
        .emitter
        .push(Operation::AsObjectSet { out, input: object });
    Ok(out)
}

/// "For as long as it remains exiled" of the source card. The permission is
/// over that one object, which ends it (rule 400.7).
fn while_exiled_self(duration: &ir::Duration) -> bool {
    matches!(
        duration,
        ir::Duration::Indefinite | ir::Duration::WhileExiled(ir::ObjectRef::Source)
    )
}

/// The card that `object` became in exile, as a set. It is empty when the
/// object did not move there or has left (rule 400.7).
fn exiled_successor(scope: &mut Scope, object: Register) -> Register {
    let exile = super::movement::resolve_region(scope, RegionKind::Exile, None);
    let card = scope.emitter.register(ValueType::Object);
    scope.emitter.require(vizier_rules::Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: card,
        kind: vizier_rules::QueryKind::ImmediateSuccessorInRegion,
        inputs: vec![object, exile],
    });
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope
        .emitter
        .push(Operation::AsObjectSet { out, input: card });
    out
}

/// Whose turns a deadline of a grant counts: "you" is the controller of the
/// resolving ability, and the permitted player is named as the grant names
/// that player.
fn deadline_player(named: &ir::PlayerRef, permitted: &ir::PlayerRef) -> Option<DurationPlayer> {
    if matches!(named, ir::PlayerRef::AbilityController) {
        Some(DurationPlayer::EffectController)
    } else {
        players::same_player(named, permitted).then_some(DurationPlayer::PermittedPlayer)
    }
}

/// The deadline at a step or turn of one player (rules 500.7 and 611.2a).
fn deadline(duration: &ir::Duration, permitted: &ir::PlayerRef) -> Option<DurationKind> {
    let step = |named, step| {
        deadline_player(named, permitted).map(|player| DurationKind::UntilNextStep { player, step })
    };
    if let ir::Duration::UntilNext {
        players: ir::PlayerSet::One(named),
        point,
    } = duration
    {
        return if matches!(point, ir::TurnPoint::EndStepBegins) {
            step(named, DurationStep::End)
        } else if matches!(point, ir::TurnPoint::UpkeepBegins) {
            step(named, DurationStep::Upkeep)
        } else {
            None
        };
    }
    if let ir::Duration::UntilEndOfNextTurn(named) = duration {
        return step(named, DurationStep::Cleanup);
    }
    if let ir::Duration::EndOfCombatOnNextTurn(named) = duration {
        return step(named, DurationStep::CombatEnd);
    }
    if let ir::Duration::UntilNextTurn(named) = duration {
        return deadline_player(named, permitted)
            .map(|player| DurationKind::UntilNextTurn { player });
    }
    // "During your next turn": the engine counts the turns of the permitted
    // player, who must be the one that the words name.
    if let ir::Duration::DuringNextTurn(named) = duration {
        return players::same_player(named, permitted)
            .then_some(DurationKind::DuringNextTurn { capture: 0 });
    }
    None
}

/// The duration of a grant. The exact incarnation ends a permission that lasts
/// while the card remains exiled (rule 400.7).
fn duration(
    duration: &ir::Duration,
    source: Source,
    permitted: &ir::PlayerRef,
) -> Option<DurationKind> {
    if matches!(duration, ir::Duration::EndOfTurn) {
        return Some(DurationKind::UntilEndOfTurn);
    }
    // "For as long as this remains on the battlefield": a permanent that
    // leaves is another object when it returns (rules 400.7 and 611.2b).
    if matches!(
        duration,
        ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source)
    ) {
        return Some(DurationKind::WhileSource);
    }
    if let Some(deadline) = deadline(duration, permitted) {
        return Some(deadline);
    }
    // "For as long as it remains exiled" of the card of a pass: the permission
    // is over that object, which ends it (rule 400.7).
    if matches!(source, Source::ExiledSelf) {
        return while_exiled_self(duration).then_some(DurationKind::Permanent);
    }
    if matches!(source, Source::Fixed { .. }) {
        return matches!(
            duration,
            ir::Duration::WhileExiled(ir::ObjectRef::Bound(_)) | ir::Duration::Indefinite
        )
        .then_some(DurationKind::Permanent);
    }
    // A countered spell is one card, so each way to say that it remains
    // exiled names it.
    if matches!(source, Source::Countered { .. })
        && matches!(
            duration,
            ir::Duration::WhileExiled(_)
                | ir::Duration::WhileAnyExiled(_)
                | ir::Duration::UntilCast(_)
        )
    {
        return Some(DurationKind::Permanent);
    }
    // "For as long as it remains exiled" names the choice or the exile.
    let (Source::Exiled(result)
    | Source::Joined(result)
    | Source::Offered(result)
    | Source::Arrived { result, .. }
    | Source::Countered { result, .. }
    | Source::Looked { result, .. }
    | Source::Chosen {
        result,
        zone: PlayZone::Exile,
        ..
    }) = source
    else {
        return None;
    };
    let while_exiled = matches!(
        duration,
        ir::Duration::WhileExiled(ir::ObjectRef::Result {
            result: named,
            ..
        }) if named.0 == result
    ) || matches!(
        duration,
        ir::Duration::WhileAnyExiled(ir::ObjectSet::Transition {
            result: named,
            ..
        }) if named.0 == result
    );
    // "It remains exiled" can name the exile only by its act. The cards are
    // then the arrivals of that move.
    let earlier_exile = matches!(source, Source::Arrived { .. })
        && matches!(
            duration,
            ir::Duration::WhileExiled(ir::ObjectRef::Earlier {
                what: ir::EarlierObjects::Exiled,
                by: None,
            })
        );
    (while_exiled || earlier_exile || matches!(duration, ir::Duration::Indefinite))
        .then_some(DurationKind::Permanent)
}
