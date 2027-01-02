//! An offer to cast or play cards while an ability resolves (rules 118.9, 305
//! and 608.2g).
//!
//! The offer has parts that are lowered one by one: the offered cards, the
//! player, the number of plays, whether a land can be played, the cost, the
//! destination of the spell and the conditions on the spell. The engine asks
//! once for each play, and declining is the "may" of the text. The frame admits
//! the offer only where the program can resume.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{PermanentType, RegionCardType, Supertype};
use vizier_rules::{
    ActionKind, Capability, EntryTerm, FaceTypes, GrantMana, IntegerComparison,
    MAXIMUM_BOUNDED_ITEMS, MAXIMUM_OFFERED_PLAYS, ObjectNumber, ObjectPredicate, ObjectQuality,
    OfferFace, OfferTerms, OfferedPart, OfferedParts, Operation, QueryKind, Register, SelectorKind,
    SharedQuality, SharedWith, ValueType,
};

use super::bindings::{Extent, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::Payment;
use super::objects::Objects;
use super::play_condition;
use super::{
    body, filter, move_results, objects, paid, play_grant, play_terms, players, zone_groups,
};

/// "You may cast ...": the offer asks, so the instruction needs no separate
/// question.
pub(super) fn lower_optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if let [
        ir::Instruction::Effect {
            result,
            operation:
                operation @ ir::Operation::PlayCards {
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    action: ir::CardPlayAction::CastSpell,
                    cards:
                        ir::ObjectSet::Zone {
                            scope:
                                ir::ZoneScope::Players {
                                    zone: ir::EventZone::Graveyard,
                                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                                },
                            kind: ir::ObjectKind::Card,
                            ..
                        },
                    count: ir::Count::UpTo(ir::Expr::Constant(1)),
                    ..
                },
        },
        ir::Instruction::Effect {
            operation: change, ..
        },
    ] = body.instructions.as_slice()
        && matches!(decider, ir::PlayerRef::AbilityController)
        && let Some(destination) = super::replacement::offered_destination(change, result.0)
    {
        // Bind the transition after the play to the committed spell.
        return Some(lowering.field("body", |lowering| {
            let mut offer = read(lowering, scope, operation, true)?;
            if offer.terms != OfferTerms::default() {
                return Err(lowering.refuse(
                    "Operation",
                    change,
                    NodeCapability::Engine("conditional destination on a modified cast"),
                ));
            }
            offer.terms.terms.graveyard = destination;
            emit(scope, &offer, offer.cards);
            Ok(())
        }));
    }
    let (operation, caster) = sole_offer(body)?;
    players::same_player(decider, caster)
        .then(|| lowering.field("body", |lowering| lower(lowering, scope, operation, true)))
}

/// "You may cast it. If you don't, ...": a play is possible or not, and the
/// offer asks only when one is. The branch reads whether a card left the offer.
pub(super) fn lower_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    let [ir::CostPart::PlayerAction { player, body }] = pair.cost.parts.as_slice() else {
        return None;
    };
    let (operation, caster) = sole_offer(body)?;
    if !pair.optional
        || !players::same_player(pair.player, player)
        || !players::same_player(player, caster)
    {
        return None;
    }
    Some(tested(lowering, scope, pair, operation))
}

/// "You may cast a spell from each opponent's graveyard": one offer of the
/// cards of all those graveyards, with at most one play of the cards of each
/// owner. The player sets the order with each play (rule 608.2g). `None` is
/// another loop.
pub(super) fn lower_per_owner(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let ir::Instruction::ForEachPlayerInChosenOrder {
        players: domain @ ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        binding,
        chooser: ir::PlayerRef::AbilityController,
        body,
    } = instruction
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::PlayCards {
                    actor,
                    action,
                    cards,
                    count: count @ ir::Count::UpTo(ir::Expr::Constant(1)),
                    terms,
                    group,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(owner)),
            },
        kind,
        filter,
    } = cards
    else {
        return None;
    };
    (owner.0 == binding.0).then(|| {
        let joint = ir::Operation::PlayCards {
            actor: actor.clone(),
            action: action.clone(),
            cards: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    players: domain.clone(),
                },
                kind: kind.clone(),
                filter: filter.clone(),
            },
            count: count.clone(),
            terms: terms.clone(),
            group: group.clone(),
        };
        let mut offer = lowering.field("body", |lowering| read(lowering, scope, &joint, true))?;
        offer.plays = MAXIMUM_OFFERED_PLAYS;
        offer.terms.one_per_owner = true;
        emit(scope, &offer, offer.cards);
        Ok(())
    })
}

/// Whether a program offers one cast, with a count that only an offer that
/// can be declined reads.
pub(super) fn is_one_cast(program: &ir::Program) -> bool {
    matches!(
        sole_offer(program),
        Some((ir::Operation::PlayCards { count, .. }, _)) if one(count)
    )
}

/// An offer can constrain the spell face while still naming exactly the
/// card the controller inspected. Leave that filter to the offer (601.3e).
pub(super) fn offers_inspected_top(program: &ir::Program) -> bool {
    let Some((
        ir::Operation::PlayCards {
            action: ir::CardPlayAction::CastSpell,
            cards,
            ..
        },
        ir::PlayerRef::AbilityController,
    )) = sole_offer(program)
    else {
        return false;
    };
    let set = if let ir::ObjectSet::Matching { objects, .. } = cards {
        objects.as_ref()
    } else {
        cards
    };
    matches!(
        objects::prefix(set),
        Ok((ir::PlayerRef::AbilityController, 1))
    )
}

fn one(count: &ir::Count) -> bool {
    matches!(
        count,
        ir::Count::Exactly(ir::Expr::Constant(1)) | ir::Count::AsManyAsCan(ir::Expr::Constant(1))
    )
}

/// The one instruction of a program that offers cards to one player.
fn sole_offer(program: &ir::Program) -> Option<(&ir::Operation, &ir::PlayerRef)> {
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    let ir::Operation::PlayCards {
        actor: ir::PlayerSet::One(caster),
        ..
    } = operation
    else {
        return None;
    };
    Some((operation, caster))
}

/// `optional` says that "you may" holds the node.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    optional: bool,
) -> Lowered<()> {
    let offer = read(lowering, scope, operation, optional)?;
    emit(scope, &offer, offer.cards);
    Ok(())
}

/// An offer and the two programs that test whether it was taken.
///
/// Work: each program is lowered once.
fn tested(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    operation: &ir::Operation,
) -> Lowered<()> {
    let (performed, unperformed) = if pair.negated {
        (pair.otherwise, pair.then)
    } else {
        (pair.then, pair.otherwise)
    };
    if paid::named_by(performed, pair.receipt) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("spell that an offer cast"),
        ));
    }
    let offer = read(lowering, scope, operation, true)?;
    // A play takes a card out of the offer. A copy that is cast leaves its
    // card where it was, so the test counts the copies on the stack instead
    // (rule 707.12).
    let taken = if offer.terms.copies > 0 {
        let before = stack_copies(scope, offer.cards);
        emit(scope, &offer, offer.cards);
        let after = stack_copies(scope, offer.cards);
        fewer(scope, before, after)
    } else {
        let before = present(scope, offer.cards);
        emit(scope, &offer, before);
        let after = present(scope, before);
        let had = size_of(scope, before);
        let left = size_of(scope, after);
        fewer(scope, left, had)
    };
    let then_operations = branch(lowering, scope, "then", performed)?;
    let else_operations = branch(lowering, scope, "otherwise", unperformed)?;
    if !then_operations.is_empty() || !else_operations.is_empty() {
        scope.emitter.push(Operation::If {
            condition: taken,
            then_operations,
            else_operations,
        });
    }
    Ok(())
}

fn branch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    name: &'static str,
    program: &ir::Program,
) -> Lowered<Vec<Operation>> {
    if program.instructions.is_empty() {
        return Ok(Vec::new());
    }
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    scope.emitter.open_block();
    let lowered = lowering.field(name, |lowering| {
        body::lower_program(lowering, scope, program)
    });
    let operations = scope.emitter.close_block();
    scope.extent = extent;
    lowered?;
    scope.branch_decision |= !operations
        .iter()
        .all(vizier_rules::choice_prefix::completes);
    Ok(operations)
}

/// The members of a set that are still the objects it named (rule 400.7).
fn present(scope: &mut Scope, objects: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::PresentObjects,
        inputs: vec![objects],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

fn size_of(scope: &mut Scope, objects: Register) -> Register {
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![objects],
    });
    size
}

fn fewer(scope: &mut Scope, left: Register, right: Register) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        comparison: IntegerComparison::LessThan,
        left,
        right,
    });
    out
}

/// The spells on the stack that copy a member of the set.
fn stack_copies(scope: &mut Scope, cards: Register) -> Register {
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::StackCopiesOfCards,
        inputs: vec![cards],
    });
    out
}

/// The lowered parts of one offer.
struct Offer {
    player: Register,
    cards: Register,
    terms: OfferTerms,
    plays: u16,
    spell: SpellCondition,
}

/// Offer one spell from a set the player just inspected. The choice of a
/// spell is optional even when looking was mandatory (rules 118.9 and 608.2g).
pub(super) fn offer_free_cast(scope: &mut Scope, player: Register, cards: Register) {
    let offer = Offer {
        player,
        cards,
        terms: OfferTerms {
            terms: vizier_rules::PlayTerms {
                free: true,
                ..vizier_rules::PlayTerms::NORMAL
            },
            ..OfferTerms::default()
        },
        plays: 1,
        spell: SpellCondition::default(),
    };
    emit(scope, &offer, cards);
}

fn emit(scope: &mut Scope, offer: &Offer, cards: Register) {
    let terms = scope.emitter.constant(offer.terms.code());
    let plays = scope.emitter.constant(i64::from(offer.plays));
    let face = scope.emitter.constant(i64::from(offer.spell.face.code()));
    let maximum = offer.spell.maximum.map(|bound| match bound {
        Bound::Printed(value) => scope.emitter.constant(value),
        Bound::Computed(register) => register,
        Bound::Below(register) => {
            let one = scope.emitter.constant(1);
            let out = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::CheckedSubtract {
                out,
                left: register,
                right: one,
            });
            out
        }
    });
    let subtype = offer.spell.subtype.clone().map(|value| {
        let out = scope.emitter.register(ValueType::Subtype);
        scope.emitter.push(Operation::ConstSubtype { out, value });
        out
    });
    // The subtype follows the bound, which zero card types leave open.
    let maximum = maximum.or_else(|| {
        subtype
            .is_some()
            .then(|| scope.emitter.constant(i64::from(u32::MAX)))
    });
    // The object follows the bound, which can be open.
    let compared = offer.spell.shares_card_type;
    let maximum = maximum.or_else(|| {
        compared
            .is_some()
            .then(|| scope.emitter.constant(i64::from(u32::MAX)))
    });
    let mut operands = vec![offer.player, cards, terms, plays, face];
    operands.extend(maximum);
    operands.extend(subtype);
    operands.extend(compared);
    super::operation::apply(scope, ActionKind::OfferPlays, operands, 1);
}

fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    optional: bool,
) -> Lowered<Offer> {
    let ir::Operation::PlayCards {
        actor,
        action,
        cards,
        count,
        terms,
        group,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    let copies = scope
        .offered_copies
        .clone()
        .filter(|copies| super::offered_copies::names(cards, copies.result));
    let ir::PlayerSet::One(caster) = actor else {
        return Err(lowering.refuse(
            "PlayerSet",
            actor,
            NodeCapability::Engine("casts by several players during a resolution"),
        ));
    };
    if copies
        .as_ref()
        .is_some_and(|copies| !players::same_player(caster, &copies.maker))
    {
        return Err(lowering.refuse(
            "PlayerSet",
            actor,
            NodeCapability::Engine("cast of copies that another player made"),
        ));
    }
    let lands = match action {
        ir::CardPlayAction::CastSpell => false,
        ir::CardPlayAction::Either => true,
        ir::CardPlayAction::PlayLand => {
            return Err(lowering.refuse(
                "CardPlayAction",
                action,
                NodeCapability::Engine("play of a land only during a resolution"),
            ));
        }
    };
    // The count can be the offered cards themselves. The player may cast any
    // of them if the offer can be declined (rule 608.2g), and else must cast
    // each copy.
    // "The copy" of "the exiled card" is each copy that was made: each may be
    // cast (rules 607.3 and 707.12).
    // "For each player, you may cast a card that player ...": each card is
    // its owner's, and the player sets the order with each play (rule 608.2g).
    let per_owner = matches!(
        count,
        ir::Count::PerPlayer {
            players: ir::PlayerSet::All,
            each,
        } if matches!(each.as_ref(), ir::Count::UpTo(ir::Expr::Constant(1)))
    );
    let every = counts(count, cards)
        || one(count) && copies.as_ref().is_some_and(|copies| copies.each_exiled);
    // A cast that no "may" holds is one that the player must make.
    let mandatory = !optional && (one(count) || copies.is_some() && every);
    let plays = if per_owner || every && (optional || mandatory) {
        MAXIMUM_OFFERED_PLAYS
    } else {
        plays(lowering, count, optional || mandatory)?
    };
    if group.is_some() {
        return Err(lowering.refuse(
            "Operand",
            group,
            NodeCapability::Engine("offer of a card group with its own limit"),
        ));
    }
    let mut offered_terms = offer_terms(lowering, terms)?;
    // A timed permission needs an explicit duration and the grant owner.
    // The grammar can lose that duration on a free play with a destination.
    // Only ordinary paid offers of spells are supported with this term.
    if offered_terms.terms.graveyard == vizier_rules::SpellGraveyard::OwnersLibraryBottom
        && (lands
            || copies.is_some()
            || offered_terms.terms.free
            || offered_terms.terms.life
            || !super::exile_record::names(cards))
    {
        return Err(lowering.refuse(
            "PlayTerms",
            terms,
            NodeCapability::Engine("library-bottom replacement outside a paid exile-record offer"),
        ));
    }
    let player = lowering.field("actor", |lowering| {
        players::lower_player(lowering, scope, caster)
    })?;
    let mut conditions = Vec::new();
    let mut cards = lowering.field("cards", |lowering| {
        offered_cards(lowering, scope, caster, cards, !lands, &mut conditions)
    })?;
    // The terms can state what the spell must be, as the set of cards can.
    if let Some(filter) = terms.cast_filter.as_deref() {
        if lands {
            return Err(lowering.refuse(
                "PlayTerms",
                terms,
                NodeCapability::Engine(play_terms::SECOND_FILTER),
            ));
        }
        conditions.push(filter);
    }
    // Only a card with suspend has a suspend cost, so the offer that asks
    // that cost has already left out each other card.
    if offered_terms.parts.has(OfferedPart::SuspendCost) {
        conditions.retain(|condition| {
            !matches!(
                condition,
                ir::ObjectFilter::HasKeywordFamily(ir::KeywordFamily::Suspend)
            )
        });
    }
    // These conditions select the cards before the offer, not a face: a card
    // has its counters where it is (rule 122.2), and it is a commander or
    // one of the named cards whichever face is cast (rule 903.3).
    let (of_card, conditions): (Vec<_>, Vec<_>) = conditions
        .into_iter()
        .partition(|condition| condition_of_the_card(condition));
    for condition in of_card {
        cards = lowering.field("cards", |lowering| {
            let filter = filter::lower_performed(lowering, scope, condition)?;
            objects::select_matching(lowering, scope, cards, MAXIMUM_BOUNDED_ITEMS, filter)
        })?;
    }
    let mut spell = SpellCondition::default();
    for condition in conditions {
        // Rule 601.3e tests the proposed spell, not the card in its zone.
        if let ir::ObjectFilter::SharesNameWithAny(objects) = condition
            && super::turn_history::spells_cast_this_turn(objects)
        {
            spell.face.name_cast_this_turn = true;
            continue;
        }
        let lowered = lowering.field("cards", |lowering| {
            let reads = filter::Reads {
                computed: true,
                ..filter::Reads::default()
            };
            filter::lower_reading(lowering, scope, reads, condition)
        })?;
        if spell
            .add(lowered.predicate.as_ref(), &lowered.inputs)
            .is_none()
        {
            return Err(lowering.refuse(
                "ObjectFilter",
                condition,
                NodeCapability::Engine("condition on a spell cast during a resolution"),
            ));
        }
    }
    offered_terms.lands = lands && !spell.excludes_lands;
    offered_terms.mandatory = mandatory;
    offered_terms.one_per_owner |= per_owner;
    offered_terms.copies = copies.as_ref().map_or(0, |copies| copies.times);
    // The offer tests the conditions on the face of a spell only.
    if offered_terms.lands
        && (spell.face != OfferFace::default()
            || spell.subtype.is_some()
            || spell.maximum.is_some()
            || spell.shares_card_type.is_some())
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("condition on a land played during a resolution"),
        ));
    }
    spell.face.transformed = lowering.casts_transformed;
    Ok(Offer {
        player,
        cards,
        terms: offered_terms,
        plays,
        spell,
    })
}

/// Whether a condition asks what the card is, whichever face is cast. Who
/// owns a card and whether it lies face up are facts of the card too (rules
/// 108.3 and 406.3).
fn condition_of_the_card(condition: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = condition {
        return parts.iter().all(condition_of_the_card);
    }
    if let ir::ObjectFilter::Not(inner) = condition {
        return matches!(
            inner.as_ref(),
            ir::ObjectFilter::State(ir::ObjectState::FaceDown)
        );
    }
    matches!(
        condition,
        ir::ObjectFilter::Counters { .. }
            | ir::ObjectFilter::InSet(_)
            | ir::ObjectFilter::OwnedBy(_)
            | ir::ObjectFilter::State(ir::ObjectState::Commander)
    )
}

/// Whether the count is the number of the offered cards themselves.
fn counts(count: &ir::Count, cards: &ir::ObjectSet) -> bool {
    matches!(count, ir::Count::Exactly(ir::Expr::CountObjects(counted))
        if serde_json::to_value(counted).ok() == serde_json::to_value(cards).ok())
}

/// `one_cast` says that the offer can be declined or that it is one cast that
/// the player must make. A count that the game computes has no reading yet.
fn plays(lowering: &mut Lowering, count: &ir::Count, one_cast: bool) -> Lowered<u16> {
    let plays = match count {
        ir::Count::AnyNumber => Some(MAXIMUM_OFFERED_PLAYS),
        ir::Count::UpTo(ir::Expr::Constant(value)) => u16::try_from(*value)
            .ok()
            .filter(|value| (1..=MAXIMUM_OFFERED_PLAYS).contains(value)),
        count if one_cast && one(count) => Some(1),
        ir::Count::Exactly(_) | ir::Count::AsManyAsCan(_) => {
            return Err(lowering.refuse(
                "Count",
                count,
                NodeCapability::Engine("mandatory cast during a resolution"),
            ));
        }
        ir::Count::PerPlayer { .. } => {
            return Err(lowering.refuse(
                "Count",
                count,
                NodeCapability::Engine("casts for each player during a resolution"),
            ));
        }
        ir::Count::UpTo(_) | ir::Count::All | ir::Count::AtLeast(_) | ir::Count::Between { .. } => {
            None
        }
    };
    plays.ok_or_else(|| {
        lowering.refuse(
            "Count",
            count,
            NodeCapability::Engine("computed number of casts during a resolution"),
        )
    })
}

/// The cost and the destination of a spell that the offer casts. Each other
/// term has no operand.
fn offer_terms(lowering: &mut Lowering, terms: &ir::PlayTerms) -> Lowered<OfferTerms> {
    let mut parts = OfferedParts::default();
    let read = play_terms::read(Some(terms), None).and_then(|mut read| {
        read.price_in_life();
        parts = read.price_in_parts();
        let gap = [
            (read.condition.is_some(), play_condition::GAP),
            (read.limit.is_some(), play_terms::USE_LIMIT),
            (read.during.is_some(), play_terms::TURNS),
            (read.added.is_some(), play_terms::ADDED_COST),
            (read.alternate.is_some(), play_terms::ALTERNATE),
            (read.terms.entry != EntryTerm::None, play_terms::ENTRY),
            // The offer states a rule for every mana, not for colorless.
            (
                read.terms.mana == GrantMana::ColorlessAsAnyColor,
                play_terms::MANA,
            ),
        ]
        .into_iter()
        .find_map(|(present, name)| present.then_some(name));
        gap.map_or(Ok(read.terms), Err)
    });
    match read {
        Ok(terms) => Ok(OfferTerms {
            copies: 0,
            lands: false,
            one_per_owner: false,
            mandatory: false,
            parts,
            terms,
        }),
        Err(name) => Err(lowering.refuse("PlayTerms", terms, NodeCapability::Engine(name))),
    }
}

#[cfg(test)]
#[path = "play_cards_chosen_copy_tests.rs"]
mod chosen_copy_tests;

/// The cards that a copy instruction names.
pub(super) fn copied_cards(
    lowering: &mut Lowering,
    scope: &mut Scope,
    caster: &ir::PlayerRef,
    cards: &ir::ObjectSet,
) -> Lowered<Register> {
    // "Choose a ... card exiled this way and copy it": the condition
    // describes the card in exile, before anyone proposes a spell (707.12).
    // Read the named move only. A replacement can send a card elsewhere.
    if let Some((
        ir::ObjectSet::Transition {
            result,
            phase: ir::ObjectPhase::After,
        },
        vizier_rules::PlayZone::Exile,
        tests,
    )) = play_grant::narrowed(cards)
        && !tests.is_empty()
    {
        let arrivals = move_results::exiled_arrivals(scope, result.0)
            .or_else(|| super::recorded_moves::arrivals(scope, result.0, None))
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectSet",
                    cards,
                    NodeCapability::Binding("exiled cards of the named move"),
                )
            })?;
        let mut candidates = objects::in_region(
            scope,
            arrivals,
            MAXIMUM_BOUNDED_ITEMS,
            vizier_rules::RegionKind::Exile,
        );
        for test in tests {
            let predicate = move_results::card_filter(lowering, scope, test, None)?;
            candidates = objects::select_matching(
                lowering,
                scope,
                candidates,
                MAXIMUM_BOUNDED_ITEMS,
                predicate,
            )?;
        }
        let player = players::lower_player(lowering, scope, caster)?;
        let selected = super::choose::select(scope, player, candidates, 1, true);
        // Keep the public domain live at the offer. A reconstructed choice
        // cannot substitute another exiled card for a member of this move.
        let chosen = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::SelectMatching {
            out: chosen,
            objects: selected,
            predicate: ObjectPredicate::InSet { input: 0 },
            inputs: vec![candidates],
            maximum: 1,
        });
        return Ok(chosen);
    }
    let mut conditions = Vec::new();
    let set = offered_cards(lowering, scope, caster, cards, false, &mut conditions)?;
    if conditions
        .iter()
        .any(|condition| !matches!(condition, ir::ObjectFilter::Any))
    {
        return Err(lowering.refuse(
            "ObjectSet",
            cards,
            NodeCapability::Engine("copies of the cards of a zone that satisfy a condition"),
        ));
    }
    Ok(set)
}

/// The set of the offered cards. A condition on the cards of a zone or of a
/// narrowed set reads the face that is cast (rule 601.3e), so it is returned
/// and not applied to the set.
///
/// Work: one visit of each narrowing.
fn offered_cards<'a>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    caster: &ir::PlayerRef,
    cards: &'a ir::ObjectSet,
    casts_only: bool,
    conditions: &mut Vec<&'a ir::ObjectFilter>,
) -> Lowered<Register> {
    if let Some((holder, selected, _)) = super::card_sets::selected_hand(scope, cards) {
        let viewer = scope.controller();
        let inspected = scope.emitter.current_block().iter().any(|op| {
            matches!(op, Operation::ApplyAction {
                kind: ActionKind::InspectHand, inputs, ..
            } if inputs.as_slice() == [viewer, holder, selected])
        });
        if !inspected || !casts_only || !matches!(caster, ir::PlayerRef::AbilityController) {
            return Err(lowering.refuse(
                "ObjectSet",
                cards,
                NodeCapability::Engine("cast by the viewer of selected hand cards"),
            ));
        }
        return Ok(selected);
    }
    // A name is one of the card and not of a face that is cast, so a
    // condition on it selects the cards (rule 201.2a).
    if let ir::ObjectSet::Matching { objects, filter } = cards
        && !matches!(filter, ir::ObjectFilter::SharesNameWith(_))
    {
        conditions.push(filter);
        let offered = offered_cards(lowering, scope, caster, objects, casts_only, conditions)?;
        return if names_nonland(filter) {
            without_lands(lowering, scope, offered)
        } else {
            Ok(offered)
        };
    }
    if let Some(copies) = scope.offered_copies.as_ref()
        && super::offered_copies::names(cards, copies.result)
    {
        return Ok(copies.cards);
    }
    // The observer already tested the card at discard. Only the captured
    // object can be cast, and only if still in this graveyard (400.7e,
    // 608.2g). A replacement or a later move leaves an empty offer.
    if casts_only
        && matches!(caster, ir::PlayerRef::AbilityController)
        && scope.discarded_card.is_some()
        && objects::DiscardedCard::in_graveyard(cards)
    {
        let card = super::event_successor::parameter(scope);
        let controller = scope.controller();
        let graveyard = super::movement::resolve_region(
            scope,
            vizier_rules::RegionKind::Graveyard,
            Some(controller),
        );
        let single = set_of(lowering, scope, cards, &Objects::One(card))?;
        return Ok(objects::in_resolved_region(scope, single, 1, graveyard));
    }
    // "Casts it": the record of a reveal is the cards that it showed.
    if let ir::ObjectSet::Recorded(result) = cards {
        let shown = ir::ObjectSet::Observed(result.clone());
        if let Some(revealed) = super::card_sets::read(lowering, scope, &shown) {
            return revealed;
        }
    }
    // "You may cast a spell from among them" after a mill (rule 608.2g).
    if super::milled_measure::names_milled(cards)
        && let Some(milled) = scope.milled
    {
        return Ok(milled);
    }
    // "Counter target spell ... exile it instead ... you may cast it".
    if let Some(card) = play_grant::countered_card(scope, cards) {
        return Ok(card);
    }
    // "Those cards" of an exile are read where they arrived: the engine leaves
    // out a card that a play can no longer take.
    if !matches!(cards, ir::ObjectSet::One(_))
        && let Some(result) = play_grant::moved_by(cards)
        && move_results::arrival_source(cards)
            .is_none_or(|(_, zone)| matches!(zone, None | Some(ir::EventZone::Exile)))
        && let Some(arrived) = move_results::exiled_arrivals(scope, result)
    {
        return Ok(arrived);
    }
    // "Spells from among those nonland cards" of a walk that states no
    // receipt: the recorded arrivals are the cards, and the other words are
    // conditions on the spell (rule 601.3e).
    if let Some((ir::ObjectSet::Transition { result, phase }, vizier_rules::PlayZone::Exile, tests)) =
        play_grant::narrowed(cards)
        && matches!(phase, ir::ObjectPhase::After)
        && !scope.batch_moves.contains_key(&result.0)
        && let Some(arrived) = super::recorded_moves::arrivals(scope, result.0, None)
    {
        let nonland = tests.iter().any(|test| names_nonland(test));
        conditions.extend(tests);
        return if nonland {
            without_lands(lowering, scope, arrived)
        } else {
            Ok(arrived)
        };
    }
    // "A noncreature spell from among cards exiled with this": the words
    // describe the spell (rule 601.3e), and a card in exile can be face down,
    // where it has none of them (rule 406.3).
    if casts_only && let Some(record) = spells_of_record(cards, conditions) {
        let offered = zone_groups::lower_objects(lowering, scope, &record)?;
        return set_of(lowering, scope, cards, &offered);
    }
    let lowered = if let ir::ObjectSet::Zone {
        scope: zone,
        kind: ir::ObjectKind::Card,
        filter: condition,
    } = cards
        // The record names its cards, so its filter selects from them.
        && !super::exile_record::names(cards)
        // "The cards exiled this way" name the cards, not the spell.
        && !matches!(condition, ir::ObjectFilter::InSet(..))
    {
        if let ir::ZoneScope::Players {
            zone: ir::EventZone::Hand,
            players: holder,
        } = zone
            && !matches!(holder, ir::PlayerSet::One(holder) if players::same_player(holder, caster))
        {
            return Err(lowering.refuse(
                "ObjectSet",
                cards,
                NodeCapability::Engine("cast from another player's hand"),
            ));
        }
        conditions.push(condition);
        let whole = ir::ObjectSet::Zone {
            scope: zone.clone(),
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        };
        zone_groups::lower_objects(lowering, scope, &whole)?
    } else {
        zone_groups::lower_objects(lowering, scope, cards)?
    };
    set_of(lowering, scope, cards, &lowered)
}

/// The record of a set of exiled cards that words about the spell narrow.
/// Those words move to `conditions`.
///
/// Work: one visit of each member of the filter.
fn spells_of_record<'a>(
    cards: &'a ir::ObjectSet,
    conditions: &mut Vec<&'a ir::ObjectFilter>,
) -> Option<ir::ObjectSet> {
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter: ir::ObjectFilter::AllOf(parts),
    } = cards
    else {
        return None;
    };
    if !super::exile_record::names(cards) {
        return None;
    }
    let of_spell = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::AnyOf(_)
                | ir::ObjectFilter::Not(_)
                | ir::ObjectFilter::CardType(_)
                | ir::ObjectFilter::Subtype(_)
                | ir::ObjectFilter::Color(_)
        )
    };
    let (spell, record): (Vec<_>, Vec<_>) = parts.iter().partition(|part| of_spell(part));
    if spell.is_empty() {
        return None;
    }
    conditions.extend(spell);
    Some(ir::ObjectSet::Zone {
        scope: scope.clone(),
        kind: kind.clone(),
        filter: ir::ObjectFilter::AllOf(record.into_iter().cloned().collect()),
    })
}

fn set_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: &ir::ObjectSet,
    lowered: &Objects,
) -> Lowered<Register> {
    let object = match *lowered {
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
                NodeCapability::Binding("offered card"),
            ));
        }
    };
    let set = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: set,
        input: object,
    });
    Ok(set)
}

/// Whether a filter of offered cards says "nonland".
///
/// Work: one visit of each word of the filter.
fn names_nonland(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(members) = filter {
        return members.iter().any(names_nonland);
    }
    matches!(filter, ir::ObjectFilter::Not(inner)
        if matches!(inner.as_ref(), ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)))
}

/// "Nonland" describes the card and not the spell. A land card with an
/// Adventure is only a land card where it is (rule 715.4), so its Adventure
/// is not offered.
///
/// Work: one visit of each offered card.
fn without_lands(lowering: &mut Lowering, scope: &mut Scope, cards: Register) -> Lowered<Register> {
    let nonland = ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::CardType(
        oracle_ir_grammar::model::mtg_types::CardType::Land,
    )));
    let lowered = filter::lower_reading(lowering, scope, filter::Reads::default(), &nonland)?;
    super::objects::select_matching(lowering, scope, cards, MAXIMUM_BOUNDED_ITEMS, lowered)
}

#[derive(Clone, Copy)]
enum Bound {
    Printed(i64),
    Computed(Register),
    /// Less than the value of the register.
    Below(Register),
}

/// "With mana value 1 or 2": equal values without a gap between them are one
/// range. Work: a sort of the printed values.
fn value_range(members: &[ObjectPredicate]) -> Option<(u8, u8)> {
    let mut values = Vec::with_capacity(members.len());
    for member in members {
        let ObjectPredicate::Compare {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::Equal,
            value,
        } = member
        else {
            return None;
        };
        values.push(u8::try_from(*value).ok().filter(|value| *value < 16)?);
    }
    values.sort_unstable();
    values.dedup();
    let (least, most) = (*values.first()?, *values.last()?);
    (usize::from(most - least) + 1 == values.len()).then_some((least, most))
}

/// What the spell must be, in the operands of the action.
#[derive(Default)]
struct SpellCondition {
    face: OfferFace,
    subtype: Option<String>,
    maximum: Option<Bound>,
    /// The object that the spell shares a card type with.
    shares_card_type: Option<Register>,
    /// The text names nonland cards, so no land is played.
    excludes_lands: bool,
}

impl SpellCondition {
    /// The action reads card types to have and to lack, colors, one subtype
    /// and one bound of the mana value, which it tests on the face that is
    /// cast. Any other condition has no operand. The predicate has a bounded number of members, each read
    /// once.
    fn add(&mut self, predicate: Option<&ObjectPredicate>, inputs: &[filter::Input]) -> Option<()> {
        let members = match predicate {
            None => &[][..],
            Some(all @ ObjectPredicate::All(_)) => all.children(),
            Some(member) => std::slice::from_ref(member),
        };
        for member in members {
            self.add_member(member, inputs)?;
        }
        Some(())
    }

    /// "A Vehicle or artifact creature spell", "a Hero or noncreature spell":
    /// one subtype, or card types that the face must all have or lack.
    fn subtype_or_types(
        &mut self,
        members: &[ObjectPredicate],
        inputs: &[filter::Input],
    ) -> Option<()> {
        let [ObjectPredicate::Subtype(input), types] = members else {
            return None;
        };
        if self.subtype.is_some()
            || self.shares_card_type.is_some()
            || self.face.card_types != 0
            || self.face.excluded_types != 0
        {
            return None;
        }
        let filter::Input::Subtype(word) = inputs.get(usize::from(*input))? else {
            return None;
        };
        let conditions = if matches!(types, ObjectPredicate::All(_)) {
            types.children()
        } else {
            std::slice::from_ref(types)
        };
        for condition in conditions {
            if let ObjectPredicate::CardTypes(types) = condition
                && types.is_power_of_two()
            {
                self.face.card_types |= types;
            } else if let ObjectPredicate::Not(inner) = condition
                && let ObjectPredicate::CardTypes(types) = inner.as_ref()
            {
                self.face.excluded_types |= types;
            } else {
                return None;
            }
        }
        self.face.types = FaceTypes::SubtypeOrEvery;
        self.subtype = Some(word.clone());
        Some(())
    }

    fn add_member(&mut self, member: &ObjectPredicate, inputs: &[filter::Input]) -> Option<()> {
        let register = |input: u16| match inputs.get(usize::from(input))? {
            filter::Input::Register(register) => Some(*register),
            filter::Input::Source
            | filter::Input::Controller
            | filter::Input::Subtype(_)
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
        };
        match member {
            ObjectPredicate::CardTypes(types) if self.face.card_types == 0 && *types != 0 => {
                self.face.card_types = *types;
            }
            ObjectPredicate::Colors(colors) if self.face.colors == 0 && *colors != 0 => {
                self.face.colors = *colors;
            }
            ObjectPredicate::Subtype(input)
                if self.subtype.is_none() && self.shares_card_type.is_none() =>
            {
                let filter::Input::Subtype(word) = inputs.get(usize::from(*input))? else {
                    return None;
                };
                self.subtype = Some(word.clone());
            }
            ObjectPredicate::Not(inner)
                if matches!(inner.as_ref(), ObjectPredicate::Supertype(tag)
                    if *tag == Supertype::Legendary.runtime_tag()) =>
            {
                self.face.nonlegendary = true;
            }
            ObjectPredicate::Not(inner) => {
                let ObjectPredicate::CardTypes(types) = inner.as_ref() else {
                    return None;
                };
                let land = RegionCardType::Permanent(PermanentType::Land).runtime_bit();
                self.excludes_lands |= types & land != 0;
                // A land is no spell, so its exclusion needs no operand.
                self.face.excluded_types |= types & !land;
            }
            ObjectPredicate::Compare {
                number: ObjectNumber::ManaValue,
                comparison,
                value,
            } if self.maximum.is_none() => {
                let maximum = match comparison {
                    IntegerComparison::LessThanOrEqual => *value,
                    IntegerComparison::LessThan => value.checked_sub(1)?,
                    IntegerComparison::Equal => {
                        self.face.exact_value = true;
                        *value
                    }
                    IntegerComparison::NotEqual
                    | IntegerComparison::GreaterThan
                    | IntegerComparison::GreaterThanOrEqual => return None,
                };
                self.maximum = Some(Bound::Printed(maximum));
            }
            ObjectPredicate::CompareInput {
                number: ObjectNumber::ManaValue,
                comparison,
                input,
            } if self.maximum.is_none() => {
                let value = register(*input)?;
                self.maximum = Some(match comparison {
                    IntegerComparison::LessThanOrEqual => Bound::Computed(value),
                    IntegerComparison::LessThan => Bound::Below(value),
                    IntegerComparison::Equal => {
                        self.face.exact_value = true;
                        Bound::Computed(value)
                    }
                    IntegerComparison::NotEqual
                    | IntegerComparison::GreaterThan
                    | IntegerComparison::GreaterThanOrEqual => return None,
                });
            }
            any @ ObjectPredicate::Any(_) => {
                let members = any.children();
                if let Some((least, most)) = value_range(members) {
                    if self.maximum.is_some() {
                        return None;
                    }
                    self.face.minimum_value = least;
                    self.maximum = Some(Bound::Printed(i64::from(most)));
                } else {
                    self.subtype_or_types(members, inputs)?;
                }
            }
            ObjectPredicate::Shares {
                quality: SharedQuality::Of(ObjectQuality::CardType),
                with: SharedWith::Object,
                input,
            } if self.shares_card_type.is_none() && self.subtype.is_none() => {
                self.shares_card_type = Some(register(*input)?);
            }
            ObjectPredicate::All(_)
            | ObjectPredicate::CardTypes(_)
            | ObjectPredicate::Supertype(_)
            | ObjectPredicate::Subtype(_)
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
            | ObjectPredicate::CardName(_)
            | ObjectPredicate::CountsAsNamed(_)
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
            | ObjectPredicate::Shares { .. } => return None,
        }
        Some(())
    }
}
