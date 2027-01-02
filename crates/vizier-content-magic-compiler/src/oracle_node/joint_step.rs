//! One step of a loop over players as one action of all of them. Rules 101.4
//! and 608.2e: the first action is performed for all players at the same time,
//! then the next one. So an instruction that each player performs for their
//! own objects and about no number of their own is the same instruction with
//! the whole set of players, and its ordinary owner lowers it.
//!
//! A later step can name what an earlier step moved: "the cards they exiled
//! this way". For one player that is their part of the one set, so for all
//! players it is the whole set.
//!
//! Work: a constant number of passes over one instruction.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

use super::bindings::Scope;
use super::body::lower_program;
use super::context::{Lowered, Lowering};
use super::values::query_int;

/// Lower every instruction of the body for all players. `None` is a body with
/// an instruction that has no joint form.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let all = matches!(domain, ir::PlayerSet::All);
    // A later step reads the set of players again. Only these sets cannot
    // change between the steps.
    if scope.loop_player.is_some()
        || body.instructions.len() > 1
            && !matches!(
                domain,
                ir::PlayerSet::All
                    | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
                    | ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
            )
    {
        return None;
    }
    let each = Each {
        binding,
        domain,
        keeps_libraries: super::library_top::tops_unmoved(scope),
        walked: None,
    };
    // The cards that all players moved in an earlier loop are each player's
    // own cards, only if that loop also visited all players.
    let mut moved = if all {
        scope.each_player_moves.clone()
    } else {
        BTreeSet::new()
    };
    let mut instructions = Vec::with_capacity(body.instructions.len());
    let mut own = Vec::new();
    let mut discard = None;
    for instruction in &body.instructions {
        let step = each.step(instruction, &moved)?;
        discard = discard.or(step.discards_one);
        if let Some(result) = step.moved {
            moved.insert(result);
            own.push(result);
        }
        instructions.push(step.instruction);
    }
    let program = ir::Program { instructions };
    scope.joint_discard = None;
    let lowered = lowering.field("body", |lowering| lower_program(lowering, scope, &program));
    if lowered.is_ok() {
        if all {
            scope.each_player_moves.extend(own);
        }
        if let (Some(result), Some(cards)) = (discard, scope.joint_discard) {
            scope.one_card_discards.insert(result, cards);
        }
    }
    Some(lowered)
}

/// The cards of an observation that are in the library of the visited player,
/// named without that player. `None` is another set.
pub(super) fn own_observed(
    domain: &ir::PlayerSet,
    binding: u32,
    objects: &ir::ObjectSet,
) -> Option<ir::ObjectSet> {
    let each = Each {
        binding,
        domain,
        keeps_libraries: false,
        walked: None,
    };
    each.observed_in_libraries(objects)
}

/// One move of the cards that all players revealed from their own libraries by
/// the instruction `walked`. `None` is another step, or one that reads
/// something else of one player.
pub(super) fn after_walk(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (domain, binding): (&ir::PlayerSet, u32),
    walked: u32,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    if !matches!(
        instruction,
        ir::Instruction::Effect {
            operation: ir::Operation::Move { .. },
            ..
        }
    ) {
        return None;
    }
    let each = Each {
        binding,
        domain,
        keeps_libraries: false,
        walked: Some(walked),
    };
    let step = each.step(instruction, &BTreeSet::new())?;
    let program = ir::Program {
        instructions: vec![step.instruction],
    };
    Some(lowering.field("body", |lowering| lower_program(lowering, scope, &program)))
}

/// The instruction result of "each opponent who can't", when `players` is that
/// set.
pub(super) fn failed_opponents(players: &ir::PlayerSet) -> Option<u32> {
    let mut parts = Vec::new();
    let mut pending = vec![players];
    while let Some(set) = pending.pop() {
        if let ir::PlayerSet::Intersection(sets) = set {
            pending.extend(sets);
        } else {
            parts.push(set);
        }
    }
    let mut opponents = false;
    let mut failed = None;
    for part in parts {
        if matches!(
            part,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        ) {
            opponents = true;
        } else if let ir::PlayerSet::Matching { binding, condition } = part
            && let ir::Condition::Not(inner) = condition.as_ref()
            && let ir::Condition::PlayerTook {
                player: ir::PlayerRef::Bound(member),
                result,
            } = inner.as_ref()
            && member.0 == binding.0
            && failed.is_none_or(|known| known == result.0)
        {
            failed = Some(result.0);
        } else {
            return None;
        }
    }
    failed.filter(|_| opponents)
}

/// "For each opponent who can't": the opponents who did not discard in an
/// earlier loop of one card each. A player can't discard only with an empty
/// hand (rule 609.3), so they are the opponents without a discarded card.
pub(super) fn opponents_who_could_not(
    scope: &mut Scope,
    players: &ir::PlayerSet,
) -> Option<Register> {
    let cards = *scope.one_card_discards.get(&failed_opponents(players)?)?;
    let controller = scope.controller();
    scope.emitter.require(Capability::StateQuery);
    let all = query_int(scope, QueryKind::OpponentCount, controller);
    let did = query_int(scope, QueryKind::ObjectSetSize, cards);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtract {
        out,
        left: all,
        right: did,
    });
    Some(out)
}

/// The players of the loop and the name that its body gives each of them.
#[derive(Clone, Copy)]
pub(super) struct Each<'a> {
    pub binding: u32,
    pub domain: &'a ir::PlayerSet,
    /// No earlier instruction of the program may have changed a library, so
    /// a top card can be read where the program stands (rule 608.2c).
    pub keeps_libraries: bool,
    /// The result of a walk in which each player revealed cards of their own
    /// library, whose cards this step can name.
    pub walked: Option<u32>,
}

/// Whose cards a set holds after the rewrite.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    /// Each player's part is cards in that player's own zones, or cards that
    /// the player moved from them, so the player owns them.
    Owned,
    /// Each player's part is permanents that the player controls.
    Controlled,
    /// The set does not name the player. Only a sacrifice gives each player
    /// their own part of it (rule 701.21a).
    Shared,
}

impl Each<'_> {
    fn is_member(&self, player: &ir::PlayerRef) -> bool {
        matches!(player, ir::PlayerRef::Bound(id) if id.0 == self.binding)
    }

    fn is_member_set(&self, players: &ir::PlayerSet) -> bool {
        matches!(players, ir::PlayerSet::One(player) if self.is_member(player))
    }

    /// The instruction with all players of the loop in place of one. `None` is
    /// an instruction that acts for one player alone. `moved` holds the
    /// results of earlier steps that moved each player's own cards.
    pub(super) fn step(
        &self,
        instruction: &ir::Instruction,
        moved: &BTreeSet<u32>,
    ) -> Option<Step> {
        let ir::Instruction::Effect { result, operation } = instruction else {
            return None;
        };
        let mut operation = operation.clone();
        let owned_move = self.rewrite(&mut operation, moved)?;
        let instruction = ir::Instruction::Effect {
            result: result.clone(),
            operation,
        };
        // A number or a condition of one player has no joint form.
        if !holds_for_all(&instruction, self.binding) {
            return None;
        }
        let discards_one = matches!(
            &instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Discard {
                    players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(1),
                    random: false,
                },
                result,
            } if result.0 != u32::MAX
        )
        .then_some(result.0);
        Some(Step {
            instruction,
            moved: (owned_move && result.0 != u32::MAX).then_some(result.0),
            discards_one,
        })
    }

    /// The answer says whether this step moves each player's own cards.
    fn rewrite(&self, operation: &mut ir::Operation, moved: &BTreeSet<u32>) -> Option<bool> {
        if let ir::Operation::Draw { players, .. }
        | ir::Operation::GainLife { players, .. }
        | ir::Operation::LoseLife { players, .. }
        | ir::Operation::Mill { players, .. }
        | ir::Operation::Discard { players, .. }
        | ir::Operation::CreateTokens { players, .. }
        | ir::Operation::Shuffle {
            players,
            excluding: None,
        }
        | ir::Operation::DealDamage {
            recipients: ir::Recipients::Players(players),
            ..
        } = operation
        {
            self.widen(players)?;
            return Some(false);
        }
        if let ir::Operation::Sacrifice {
            players, objects, ..
        } = operation
        {
            self.widen(players)?;
            self.joint_set(objects, moved)?;
            return Some(false);
        }
        if let ir::Operation::Destroy { objects, .. }
        | ir::Operation::SetTapped { objects, .. }
        | ir::Operation::Reveal { objects } = operation
        {
            return (self.joint_set(objects, moved)? != Held::Shared).then_some(false);
        }
        if let ir::Operation::PutCounters { placements } = operation {
            for placement in placements {
                let ir::Recipients::Objects(objects) = &mut placement.recipients else {
                    return None;
                };
                if placement.selection.is_some() || self.joint_set(objects, moved)? == Held::Shared
                {
                    return None;
                }
            }
            return Some(false);
        }
        if let ir::Operation::Move {
            objects,
            destination,
            qualifiers,
        } = operation
        {
            let held = if let Some(tops) = self.own_top_cards(objects, destination) {
                *objects = tops;
                Held::Owned
            } else {
                self.joint_set(objects, moved)?
            };
            if held == Held::Shared || !qualifiers.is_empty() {
                return None;
            }
            self.name_owner(destination, held)?;
            return Some(held == Held::Owned);
        }
        self.discard_cost(operation)
    }

    fn widen(&self, players: &mut ir::PlayerSet) -> Option<()> {
        self.is_member_set(players).then(|| {
            *players = self.domain.clone();
        })
    }

    /// "That player discards a card" as a cost that the player cannot refuse
    /// is the discard itself.
    fn discard_cost(&self, operation: &mut ir::Operation) -> Option<bool> {
        let ir::Operation::PayCost {
            player,
            cost,
            optional: false,
        } = operation
        else {
            return None;
        };
        let [
            ir::CostPart::Discard {
                count,
                filter: ir::ObjectFilter::Any,
                random,
            },
        ] = cost.parts.as_slice()
        else {
            return None;
        };
        if !self.is_member(player) {
            return None;
        }
        let discard = ir::Operation::Discard {
            players: self.domain.clone(),
            amount: count.clone(),
            random: *random,
        };
        *operation = discard;
        Some(false)
    }

    /// A card is put into its owner's hand (rule 400.3). "Under their
    /// control" names the owner only for cards that the player owns.
    fn name_owner(&self, destination: &mut ir::MovementDestination, held: Held) -> Option<()> {
        // Each owner shuffles or orders their own library, also one who
        // puts no card there (rules 401.4 and 701.24c).
        if matches!(destination, ir::MovementDestination::Library { .. }) {
            return None;
        }
        if let ir::MovementDestination::Battlefield { controller, .. } = destination
            && matches!(controller, ir::EntryController::Player(player) if self.is_member(player))
        {
            if held != Held::Owned {
                return None;
            }
            *controller = ir::EntryController::Owner;
        }
        if let ir::MovementDestination::Hand { player, arrival } = destination
            && self.is_member(player)
        {
            let arrival = arrival.clone();
            *destination = ir::MovementDestination::OwnersHand(arrival);
        }
        Some(())
    }

    /// "Each player puts the top card of their library into their hand" is
    /// one move of the top cards of all of them. A hand and a graveyard take
    /// each card to its owner (rule 400.3).
    fn own_top_cards(
        &self,
        objects: &ir::ObjectSet,
        destination: &ir::MovementDestination,
    ) -> Option<ir::ObjectSet> {
        let ir::ObjectSet::Take {
            objects,
            count: ir::Expr::Constant(1),
            from: ir::SequenceEnd::Top,
        } = objects
        else {
            return None;
        };
        let ir::ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    zone: ir::EventZone::Library,
                    players,
                },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        } = objects.as_ref()
        else {
            return None;
        };
        let owners_zone = matches!(
            destination,
            ir::MovementDestination::OwnersHand(_)
                | ir::MovementDestination::Hand { .. }
                | ir::MovementDestination::OwnersGraveyard(_)
        );
        let tops = matches!(
            self.domain,
            ir::PlayerSet::All
                | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
                | ir::PlayerSet::Targets(_)
        );
        (self.keeps_libraries && owners_zone && tops && self.is_member_set(players))
            .then(|| ir::ObjectSet::LibraryTops(self.domain.clone()))
    }

    /// A library holds its owner's cards (rule 400.3). Across all players,
    /// intersecting each library with the same observation is the observation
    /// restricted to that zone. Keep every other test on the cards. The
    /// ordinary card-set reader tests which identities are still there.
    fn observed_in_libraries(&self, objects: &ir::ObjectSet) -> Option<ir::ObjectSet> {
        let ir::ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    zone: ir::EventZone::Library,
                    players,
                },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::AllOf(parts),
        } = objects
        else {
            return None;
        };
        if !matches!(self.domain, ir::PlayerSet::All) || !self.is_member_set(players) {
            return None;
        }
        let mut observed = None;
        let mut tests = Vec::new();
        for test in parts {
            if let ir::ObjectFilter::InSet(set) = test
                && matches!(set.as_ref(), ir::ObjectSet::Observed(_))
                && observed.is_none()
            {
                observed = Some(set.clone());
            } else if !matches!(test, ir::ObjectFilter::OwnedBy(owner) if self.is_member_set(owner))
            {
                tests.push(test.clone());
            }
        }
        let cards = ir::ObjectSet::InZone {
            objects: observed?,
            zone: ir::EventZone::Library,
        };
        if tests.is_empty() {
            return Some(cards);
        }
        let filter = if tests.len() == 1 {
            tests.pop()?
        } else {
            ir::ObjectFilter::AllOf(tests)
        };
        Some(ir::ObjectSet::Matching {
            objects: Box::new(cards),
            filter,
        })
    }

    /// Replace each player's part of a set by the parts of all players.
    fn joint_set(&self, objects: &mut ir::ObjectSet, moved: &BTreeSet<u32>) -> Option<Held> {
        // A library holds its owner's cards (rule 400.3).
        if self.walked.is_some() && super::card_sets::observed_result(objects) == self.walked {
            return Some(Held::Owned);
        }
        if let ir::ObjectSet::Union(parts) = objects {
            let mut held = None;
            for part in parts {
                let next = self.joint_set(part, moved)?;
                if next == Held::Shared {
                    return None;
                }
                held = Some(match held {
                    None => next,
                    Some(previous) if previous == next => next,
                    Some(_) => Held::Controlled,
                });
            }
            return held;
        }
        if let ir::ObjectSet::MovedBy {
            result,
            phase: ir::ObjectPhase::After,
            player,
        } = objects
        {
            if !self.is_member(player) || !moved.contains(&result.0) {
                return None;
            }
            let result = result.clone();
            *objects = ir::ObjectSet::Transition {
                result,
                phase: ir::ObjectPhase::After,
            };
            return Some(Held::Owned);
        }
        if let Some(observed) = self.observed_in_libraries(objects) {
            *objects = observed;
            return Some(Held::Owned);
        }
        if let Some(exiled) = self.exiled_this_way(objects, moved) {
            *objects = exiled;
            return Some(Held::Owned);
        }
        let ir::ObjectSet::Zone { scope, filter, .. } = objects else {
            return None;
        };
        if let ir::ZoneScope::Players { zone, players } = scope
            && self.is_member_set(players)
        {
            let held = match zone {
                ir::EventZone::Graveyard | ir::EventZone::Hand | ir::EventZone::Library => {
                    Held::Owned
                }
                ir::EventZone::Battlefield => Held::Controlled,
                ir::EventZone::Exile
                | ir::EventZone::Stack
                | ir::EventZone::Command
                | ir::EventZone::Ante
                | ir::EventZone::Outside
                | ir::EventZone::PlanarDeck => return None,
            };
            // Every graveyard is the graveyards of all players.
            if matches!(self.domain, ir::PlayerSet::All) && *zone == ir::EventZone::Graveyard {
                *scope = ir::ZoneScope::Shared(ir::EventZone::Graveyard);
            } else {
                *players = self.domain.clone();
            }
            return Some(held);
        }
        if !matches!(scope, ir::ZoneScope::Shared(ir::EventZone::Battlefield)) {
            return None;
        }
        let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
            parts.as_mut_slice()
        } else {
            std::slice::from_mut(filter)
        };
        let mut held = Held::Shared;
        for part in parts {
            if let ir::ObjectFilter::ControlledBy(players) = part
                && self.is_member_set(players)
            {
                *players = self.domain.clone();
                held = Held::Controlled;
            } else if let ir::ObjectFilter::OwnedBy(players) = part
                && self.is_member_set(players)
            {
                *players = self.domain.clone();
                held = Held::Owned;
            }
        }
        Some(held)
    }

    /// "Cards in exile that they exiled this way".
    fn exiled_this_way(
        &self,
        objects: &ir::ObjectSet,
        moved: &BTreeSet<u32>,
    ) -> Option<ir::ObjectSet> {
        let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
            filter: ir::ObjectFilter::InSet(set),
            ..
        } = objects
        else {
            return None;
        };
        let ir::ObjectSet::MovedBy {
            result,
            phase: ir::ObjectPhase::After,
            player,
        } = set.as_ref()
        else {
            return None;
        };
        (self.is_member(player) && moved.contains(&result.0)).then(|| {
            ir::ObjectSet::TransitionWhere {
                result: result.clone(),
                phase: ir::ObjectPhase::After,
                from: None,
                to: Some(ir::EventZone::Exile),
            }
        })
    }
}

/// One joint instruction, and the result by which a later step can name the
/// cards that it moved.
pub(super) struct Step {
    pub instruction: ir::Instruction,
    pub moved: Option<u32>,
    /// The result of a discard of one card by each opponent.
    pub discards_one: Option<u32>,
}

/// Whether a step of the body asks a player for an answer.
pub(super) fn holds_decision(body: &ir::Program) -> bool {
    let mut visitor = Decides(false);
    for instruction in &body.instructions {
        instruction.walk(&mut visitor);
    }
    visitor.0
}

struct Decides(bool);

impl Visitor for Decides {
    fn instruction(&mut self, instruction: &ir::Instruction) -> bool {
        self.0 |= matches!(
            instruction,
            ir::Instruction::Optional { .. } | ir::Instruction::ChooseOne { .. }
        );
        !self.0
    }

    fn operation(&mut self, operation: &ir::Operation) -> bool {
        self.0 |= matches!(
            operation,
            ir::Operation::PayCost { .. }
                | ir::Operation::ChooseObjects { .. }
                | ir::Operation::ChooseValue { .. }
                | ir::Operation::Search { .. }
        );
        !self.0
    }
}

/// Whether the instruction says the same of every player: it does not read
/// the loop player, and each number in it is printed. A number that reads an
/// earlier result is one player's own.
pub(super) fn holds_for_all(instruction: &ir::Instruction, binding: u32) -> bool {
    let mut visitor = ForAll {
        binding,
        holds: true,
    };
    instruction.walk(&mut visitor);
    visitor.holds
}

struct ForAll {
    binding: u32,
    holds: bool,
}

impl Visitor for ForAll {
    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        self.holds &= !matches!(player, ir::PlayerRef::Bound(id) if id.0 == self.binding);
        self.holds
    }

    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.holds &= matches!(expr, ir::Expr::Constant(_));
        self.holds
    }

    /// A "which players" condition inside the loop's own set binds its own
    /// player under the same number.
    fn player_set(&mut self, players: &ir::PlayerSet) -> bool {
        !matches!(players, ir::PlayerSet::Matching { binding, .. } if binding.0 == self.binding)
    }
}
