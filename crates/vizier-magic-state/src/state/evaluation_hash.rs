#[path = "evaluation_miracle_hash.rs"]
mod miracle;
use vizier_core::{CanonicalEncode, CanonicalHasher};
use vizier_rules::{DurationKind, DurationPlayer};

use super::hash::hash_len;

/// A register marks what holds the counters; `tag(0)` is nothing.
fn hash_counter_register(hash: &mut CanonicalHasher, source: super::CounterHolder) {
    match source {
        super::CounterHolder::Object(object) => {
            hash.tag(1);
            hash.value(&object);
        }
        super::CounterHolder::Player(player) => {
            hash.tag(2);
            hash.value(&player);
        }
    }
}

/// A request writes an object as its plain value and marks a player.
fn hash_counter_request(hash: &mut CanonicalHasher, source: super::CounterHolder) {
    match source {
        super::CounterHolder::Object(object) => hash.value(&object),
        super::CounterHolder::Player(player) => {
            hash.bytes(b"counter-player-v1");
            hash.value(&player);
        }
    }
}
use super::hash_entity::{hash_duration_condition, hash_location};
use super::{
    EvaluatedProposal, EvaluatedZoneMove, EvaluationBranch, EvaluationContinuation,
    EvaluationGroup, EvaluationValue,
};

impl super::EvaluationWork {
    #[must_use]
    pub fn calculate_hash(&self) -> vizier_core::Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-evaluated-boundary-work-v1");
        hash.value(&self.object);
        hash.value(&self.evaluation);
        hash.u64(self.initial_remaining_work);
        hash.u64(self.initial_clash_replenished_work);
        hash.u64(self.credit);
        if let Some(revision) = self.last_decision_revision {
            hash.tag(1);
            hash.u64(revision.0);
        } else {
            hash.tag(0);
        }
        hash.finish()
    }
}

impl CanonicalEncode for super::ProgramEvaluation {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.u32(self.program.index());
        if let Some(ordinal) = self.splice_ordinal {
            hash.tag(0xBC);
            hash.u32(ordinal);
        }
        hash.u32(self.mode_ordinal.unwrap_or(0));
        hash.u64(self.completed_mode_credit);
        hash.u64(self.clash_replenished_work);
        if let Some(vote) = &self.completed_vote {
            hash.bytes(b"completed-public-ballots-v1");
            hash.value(vote.as_ref());
        }
        if !self.entry_copy_answers.is_empty() {
            hash.bytes(b"prospective-entry-copy-prefix-v1");
            hash_len(hash, self.entry_copy_answers.len());
            for answer in &self.entry_copy_answers {
                hash.bool(answer.is_some());
                if let Some(object) = answer {
                    hash.value(object);
                }
            }
        }
        if self.awaits_discard_placement {
            hash.bytes(b"held-discard-placement-v1");
        }
        hash.value(&self.continuation);
        hash_len(hash, self.requests.len());
        for request in &self.requests {
            hash.value(request);
        }
        if let Some(caller) = &self.caller {
            hash.bytes(b"event-body-caller-v1");
            hash.value(&caller.object);
            hash.bool(caller.since.is_some());
            if let Some(since) = caller.since {
                hash.u64(since.0);
            }
            hash.bool(caller.draw_floor.is_some());
            if let Some(floor) = caller.draw_floor {
                hash.u32(floor);
            }
            hash.value(&caller.evaluation);
        }
    }
}

/// The draws that each player chose up to a limit, with what is still to do.
fn hash_bounded_draws(hash: &mut CanonicalHasher, request: &super::BoundedDrawBatch) {
    hash.bytes(b"bounded-player-draws-v1");
    hash.u32(request.controller.0);
    hash.u32(u32::from(request.terms.maximum));
    hash.bool(request.terms.other_players_only);
    hash.u32(u32::from(request.terms.life_per_undrawn_card));
    hash.u32(u32::from(request.progress.next_choice));
    hash.u32(u32::from(request.progress.next_draw));
    hash.bool(request.progress.payoff_index.is_some());
    if let Some(index) = request.progress.payoff_index {
        hash.u32(u32::from(index));
    }
    hash_len(hash, request.progress.participants.len());
    for row in &request.progress.participants {
        hash.u32(row.player.0);
        hash.bool(row.chosen.is_some());
        if let Some(chosen) = row.chosen {
            hash.u32(u32::from(chosen));
        }
        hash.u32(u32::from(row.processed));
        hash.i64(row.drawn);
        hash.i64(row.draws_before);
        hash.bool(row.payoff.is_some());
        if let Some(payoff) = row.payoff {
            hash.u32(u32::from(payoff.count));
            hash.u32(u32::from(payoff.processed));
            hash.i64(payoff.drawn);
        }
    }
}

impl CanonicalEncode for super::EvaluationRequest {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::ObjectSelection(request) => {
                hash.tag(if request.library_owner.is_some() {
                    34
                } else {
                    32
                });
                hash.value(request);
            }
            Self::Bidding(request) => {
                hash.bytes(b"ascending-bidding-v1");
                hash.value(&request.controller);
                hash.bool(request.fixed_zero);
                hash_len(hash, request.turns.len());
                for turn in &request.turns {
                    hash.value(&turn.player);
                    match turn.action {
                        super::BidAction::Offer(value) => {
                            hash.tag(1);
                            hash.i64(value);
                        }
                        super::BidAction::Pass => hash.tag(2),
                        super::BidAction::Leave => hash.tag(3),
                    }
                }
            }
            Self::BoundedPlayerDraws(request) => hash_bounded_draws(hash, request),
            Self::PublicLibraryPiles(request) => {
                hash.bytes(b"public-library-piles-v1");
                hash.value(request);
            }
            Self::CounterDistribution(request) => {
                hash.bytes(b"resolution-counter-distribution-v1");
                hash.value(&request.chooser);
                hash.u32(request.counter.0);
                hash.i64(request.total);
                hash_len(hash, request.candidates.len());
                for object in &request.candidates {
                    hash.value(object);
                }
            }
            Self::StackCopy(request) => {
                hash.bytes(b"resolution-stack-copy-v1");
                hash.value(&request.source);
                hash.value(&request.controller);
                hash.u32(u32::from(request.count));
                hash.bool(request.loyalty_x);
                hash.bool(request.may_choose_new_targets);
                hash.bool(request.exceptions.is_some());
                if let Some(definition) = request.exceptions {
                    hash.u32(definition.index());
                }
                hash.bool(request.permanent_exceptions);
            }
            Self::Retarget(request) => {
                hash.bytes(b"resolution-retarget-v1");
                hash.value(&request.controller);
                hash.value(&request.target);
                hash.bool(request.chooser.is_some());
                if let Some(chooser) = request.chooser {
                    hash.value(&chooser);
                }
                hash.i64(request.rule.operand());
                hash.bool(request.named.is_some());
                if let Some(named) = &request.named {
                    hash.value(named);
                }
            }
            Self::CounterChoice(request) => hash_resolution_counter_choice(hash, request),
            Self::SimultaneousSacrifice(request) => {
                hash.bytes(b"resolution-simultaneous-sacrifice-v1");
                hash.value(request);
            }
            Self::PlayersObjectSelection(request) => {
                hash.bytes(b"resolution-players-object-selection-v1");
                hash.value(request);
            }
            Self::Vote(request) => {
                hash.bytes(b"public-vote-v1");
                hash.value(request.as_ref());
            }
            Self::AttackingCopies(request) => {
                hash.tag(23);
                hash.value(request);
            }
            Self::OutsideCard(request) => {
                hash.tag(25);
                hash.u32(request.player.0);
                hash.u64(request.candidates.len() as u64);
                for component in &request.candidates {
                    hash.value(component);
                }
                hash.bool(request.reveal);
                hash.bool(request.top_of_library);
            }
            Self::Clash(request) => {
                hash.tag(15);
                hash_clash_request(hash, request);
            }
            Self::Discover(request) => {
                hash.tag(16);
                hash.u32(request.player.0);
                hash.i64(request.limit);
            }
            Self::CounterPayment(request) => {
                hash.tag(33);
                hash.value(&request.target);
                hash.u32(request.player.0);
                hash.i64(request.amount.get());
            }
            Self::AdjustExistingCounters(request) => {
                hash.bytes(b"adjust-existing-counters-v1");
                hash.value(&request.target);
                hash.u32(request.player.0);
                hash.u32(u32::from(request.maximum));
                hash.bool(request.current_kind.is_some());
                if let Some(kind) = request.current_kind {
                    hash.u32(kind.0);
                }
                hash_len(hash, request.add.len());
                for answer in &request.add {
                    hash.bool(*answer);
                }
            }
            Self::ManaPayment(request) => hash_mana_payment(hash, request),
            Self::EntryDevour(request) => {
                hash.tag(28);
                hash.value(request);
            }
            Self::EntryInteger(request) => {
                hash.tag(18);
                hash.value(request);
            }
            Self::RegionCardMove(request) => hash_region_card_move(hash, request),
            Self::BasicLandSearch(request) => {
                hash.tag(14);
                hash.u32(request.player.0);
                hash.bool(request.tapped);
            }
            Self::PerformBlight(request) => {
                hash.tag(19);
                hash.u32(request.controller.0);
                hash.u32(u32::from(request.amount));
            }
            Self::CloakSubset(player) => {
                hash.tag(29);
                hash.u32(player.0);
            }
            Self::Populate(request) => {
                hash.tag(15);
                hash.u32(request.controller.0);
                hash.i64(request.remaining);
            }
            Self::ResourcePayment(request) => {
                hash.tag(21);
                hash.u32(request.player.0);
                hash.tag(request.resource.tag());
                hash.i64(request.life_loss);
                hash.bool(request.optional);
            }
            Self::Venture(request) => {
                hash.tag(20);
                hash.u32(request.player.0);
                match request.entrance {
                    super::dungeon::DungeonEntrance::Ordinary => hash.tag(0),
                    super::dungeon::DungeonEntrance::Undercity => hash.tag(1),
                }
            }
            Self::Proliferate(request) => {
                hash.tag(10);
                hash.u32(request.controller.0);
                hash.i64(request.remaining);
                hash.i64(request.completed);
            }
            Self::CalledCoinSeries(request) => {
                hash.bytes(b"resolution-called-coins-v2");
                hash.value(&request.player);
                hash.u64(request.wins);
                if let Some(event) = request.last_win {
                    hash.tag(1);
                    hash.u64(event.0);
                } else {
                    hash.tag(0);
                }
            }
            Self::LibraryMillWalk(request) => {
                hash.bytes(b"resolution-library-mill-walk-v1");
                hash.value(&request.player);
                hash.i64(request.maximum_arrivals);
                hash.u64(request.visits);
                hash.i64(request.arrivals);
                if let Some(creature) = request.creature {
                    hash.tag(1);
                    hash.value(&creature);
                } else {
                    hash.tag(0);
                }
            }
            Self::ObjectCoinFlips(request) => {
                hash.bytes(b"resolution-object-coin-flips-v1");
                hash.value(&request.player);
                hash.bool(request.regeneration_allowed);
                hash.u32(u32::from(request.next));
                for objects in [&request.objects, &request.tails] {
                    hash_len(hash, objects.len());
                    for object in objects {
                        hash.value(object);
                    }
                }
            }
            Self::RandomHandLife(request) => {
                hash.tag(8);
                hash.u32(request.player.0);
            }
            Self::LibraryTopChoice(request) => {
                hash.tag(7);
                hash.u32(request.player.0);
                hash.i64(request.count);
            }
            Self::Scry(request) => {
                hash.tag(9);
                hash.u32(request.player.0);
                hash.i64(request.count);
                match &request.bottom {
                    Some(bottom) => {
                        hash.tag(1);
                        hash_len(hash, bottom.len());
                        for object in bottom {
                            hash.value(object);
                        }
                    }
                    None => hash.tag(0),
                }
            }
            Self::ValueChoice(request) => {
                hash.tag(5);
                hash.u32(request.player.0);
                hash.tag(request.domain.tag());
                if let vizier_rules::ScalarChoiceKind::CardTypeSubset(mask) = request.domain {
                    hash.u32(u32::from(mask));
                } else if let vizier_rules::ScalarChoiceKind::NumberRange { min, max } =
                    request.domain
                {
                    hash.u32(u32::from(min));
                    hash.u32(u32::from(max));
                } else if let vizier_rules::ScalarChoiceKind::NumberPair { first, second } =
                    request.domain
                {
                    hash.u32(u32::from(first));
                    hash.u32(u32::from(second));
                } else if let vizier_rules::ScalarChoiceKind::PlayerSubset(mask) = request.domain {
                    hash.u32(u32::from(mask));
                }
                hash.u32(u32::from(request.result));
                if let Some(source) = request.counter_source {
                    hash_counter_request(hash, source);
                }
            }

            Self::Damage(request) => hash_damage_request(hash, request),
            Self::SourceChoice(request) => {
                hash.tag(3);
                hash.value(request);
            }
            Self::Discard(discard) => {
                hash.tag(2);
                hash.u32(discard.player.0);
                hash.u32(discard.chooser.0);
                hash.i64(discard.count);
                hash.bool(discard.only_if_drawn);
                if let Some(filter) = discard.revealed_spell_types {
                    hash.bytes(b"revealed-spell-discard-v1");
                    hash.i64(filter.operand());
                }
            }
            Self::ConniveDiscard(request) => {
                hash.tag(11);
                hash.u32(request.player.0);
                hash.value(&request.creature);
                hash.i64(request.count);
            }
            Self::ConniveCounter(request) => {
                hash.tag(12);
                hash.value(&request.creature);
                hash.i64(request.count);
            }
            Self::PhaseOutSubset(request) => {
                hash.tag(13);
                hash.u32(request.player.0);
                hash_len(hash, request.candidates.len());
                for candidate in &request.candidates {
                    hash.value(candidate);
                }
            }
            Self::DrawCast(request) => {
                hash.tag(22);
                hash.value(request);
            }
            Self::MiracleReveal { card, remainder } => miracle::encode(hash, *card, *remainder),
            Self::Draw(draw) => {
                hash.tag(1);
                hash.u32(draw.player.0);
                hash.i64(draw.count);
                match draw.observation {
                    None => hash.tag(0),
                    Some(super::DrawObservation::RevealOnly) => hash.tag(2),
                    Some(super::DrawObservation::RetainCard) => hash.tag(3),
                    Some(super::DrawObservation::RevealAndDiscardUnlessCardTypes {
                        allowed_type_mask,
                        discard_nonmatching,
                    }) => {
                        hash.tag(1);
                        hash.tag(allowed_type_mask);
                        hash.bool(discard_nonmatching);
                    }
                }
            }
            Self::CoordinatedLandSelection(request) => {
                hash_coordinated_land_selection(hash, request);
            }
        }
    }
}

fn hash_resolution_counter_choice(
    hash: &mut CanonicalHasher,
    request: &super::CounterChoiceInstruction,
) {
    hash.bytes(b"resolution-counter-choice-v1");
    hash.value(&request.player);
    hash_len(hash, request.holders.len());
    for object in &request.holders {
        hash.value(object);
    }
    hash.bool(request.destination.is_some());
    if let Some(object) = &request.destination {
        hash.value(object);
    }
    hash.u32(request.minimum);
    hash.u32(request.maximum);
    hash_len(hash, request.picks.len());
    for pick in &request.picks {
        hash.u32(u32::from(pick.holder));
        hash.u32(pick.kind.0);
        hash.u32(u32::from(pick.number));
        hash.bool(pick.more);
    }
    if let Some(kind) = request.kind {
        hash.bytes(b"resolution-counter-choice-kind-v1");
        hash.u32(kind.0);
    }
    if let Some(donor) = &request.donor {
        hash.bytes(b"resolution-counter-choice-donor-v1");
        hash.value(donor);
    }
}

fn hash_coordinated_land_selection(
    hash: &mut CanonicalHasher,
    request: &super::CoordinatedLandSelectionInstruction,
) {
    hash.tag(6);
    hash.u32(request.controller.0);
    hash_len(hash, request.players.len());
    for player in &request.players {
        hash.u32(player.0);
    }
    match request.phase {
        super::CoordinatedLandSelectionPhase::Tap { player } => {
            hash.tag(1);
            hash.u32(player);
        }
        super::CoordinatedLandSelectionPhase::ChoosePlains { player, creature } => {
            hash.tag(2);
            hash.u32(player);
            hash.u32(creature);
        }
    }
    hash_len(hash, request.tapped.len());
    for tapped in &request.tapped {
        hash.u32(tapped.player.0);
        hash.value(&tapped.creature);
    }
    hash_len(hash, request.chosen_plains.len());
    for object in &request.chosen_plains {
        hash.value(object);
    }
}

impl CanonicalEncode for super::ChosenSourceFilter {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::Any => hash.tag(0),
            Self::Color(mask) => {
                hash.tag(1);
                hash.tag(*mask);
            }
            Self::PermanentTypes(mask) => {
                hash.tag(2);
                hash.tag(*mask);
            }
        }
    }
}

impl CanonicalEncode for super::SourceChoiceInstruction {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::Prevention(filter) => {
                hash.tag(1);
                hash.value(filter);
            }
            Self::Bind(filter) => {
                hash.tag(7);
                hash.value(filter);
            }
            Self::HalfPrevention => hash.tag(6),
            Self::Redirection(target) => {
                hash.tag(2);
                hash.value(target);
            }
            Self::GainLife => hash.tag(3),
            Self::Reflection => hash.tag(4),
            Self::UnblockedCombat { unprevented } => {
                hash.tag(5);
                hash.i64(*unprevented);
            }
        }
    }
}

impl CanonicalEncode for EvaluationValue {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::CardName(value) => {
                hash.tag(20);
                hash.u32(value.index());
            }
            Self::Color(value) => {
                hash.tag(21);
                hash.value(&super::TypedValue::Color(*value));
            }
            Self::BasicLandType(value) => {
                hash.tag(24);
                hash.value(&super::TypedValue::BasicLandType(*value));
            }
            Self::DecisionOptions(value) => {
                hash.tag(22);
                hash.tag(value.tag());
            }
            Self::CounterKind(value) => {
                hash.tag(32);
                hash.u32(value.0);
            }
            Self::CounterKindOptions(source) => {
                hash.tag(33);
                match source {
                    Some(source) => hash_counter_register(hash, *source),
                    None => hash.tag(0),
                }
            }
            Self::PendingChoice(value) => {
                hash.tag(23);
                hash.tag(value.tag());
            }

            Self::Bool(value) => {
                hash.tag(1);
                hash.bool(*value);
            }
            Self::Int(value) => {
                hash.tag(2);
                hash.i64(*value);
            }
            Self::Player(value) => {
                hash.tag(3);
                hash.u32(value.0);
            }
            Self::Ability(value) => {
                hash.tag(4);
                hash.u32(value.index());
            }
            Self::Object(value) => {
                hash.tag(5);
                hash.value(value);
            }
            Self::Region(value) => {
                hash.tag(6);
                hash_location(hash, *value);
            }
            Self::TokenDefinition(value) => {
                hash.tag(7);
                hash.u32(value.index());
            }
            Self::Duration(value) => {
                hash.tag(8);
                hash_program_duration(hash, value);
            }
            Self::ScheduleBoundary(value) => {
                hash.tag(9);
                hash.tag(value.tag());
            }
            Self::VoteDomain(value) => {
                hash.tag(30);
                hash.value(value);
            }
            Self::EntryValueDomain(value) => {
                hash.tag(10);
                hash.tag(value.tag());
            }
            Self::CapturedRule(value) => {
                hash.tag(11);
                hash.tag(value.tag());
            }
            Self::CombatMembership(value) => {
                hash.tag(12);
                hash.tag(value.tag());
            }
            Self::Target(value) => {
                hash.tag(13);
                hash.value(value);
            }
            Self::TargetSet(values) => {
                hash.tag(14);
                hash_len(hash, values.len());
                for value in values {
                    hash.value(value);
                }
            }
            Self::ObjectSet(values) => {
                hash.tag(15);
                hash_len(hash, values.len());
                for value in values {
                    hash.value(value);
                }
            }
            Self::PlayerSet(values) => {
                hash.tag(16);
                hash_len(hash, values.len());
                for value in values {
                    hash.u32(value.0);
                }
            }
            Self::PlayerColors(values) => {
                hash.tag(35);
                hash_len(hash, values.len());
                for value in values {
                    hash.value(&super::TypedValue::Color(*value));
                }
            }
            Self::CreatureTypes(values) => {
                hash.tag(34);
                hash_len(hash, values.len());
                for value in values {
                    hash.u32(value.index());
                }
            }
            Self::CreatureType(value) => {
                hash.tag(25);
                hash.u32(value.index());
            }
            Self::Subtype(value) => {
                hash.tag(17);
                hash.bytes(value.as_bytes());
            }
            Self::DamageResult(value) => {
                hash.tag(18);
                hash.u32(u32::from(*value));
            }
            Self::ResolvedDamage(value) => {
                hash.tag(19);
                hash.i64(value.total);
                hash_len(hash, value.recipients.len());
                for recipient in &value.recipients {
                    hash.value(&recipient.target);
                    hash.i64(recipient.amount);
                    hash.i64(recipient.bound);
                    hash.i64(recipient.excess);
                }
            }
        }
    }
}

fn hash_mana_requirements(hash: &mut CanonicalHasher, requirements: &[super::ManaRequirement]) {
    hash_len(hash, requirements.len());
    for requirement in requirements {
        super::hash_entity::hash_mana_requirement(hash, *requirement);
    }
}

fn hash_mana_payment(hash: &mut CanonicalHasher, request: &super::ManaPaymentInstruction) {
    match request.settlement {
        // A waterbend cost is one generic amount; its encoding predates the
        // other costs.
        super::ManaPaymentSettlement::WaterbendOrDiscard(discard_count) => {
            hash.tag(17);
            hash.u32(request.player.0);
            hash.u32(request.generic_amount());
            hash.u32(u32::from(discard_count));
        }
        super::ManaPaymentSettlement::Answer(register) => {
            hash.bytes(b"resolution-mana-payment-v1");
            hash.u32(request.player.0);
            hash_mana_requirements(hash, &request.cost);
            hash.u32(u32::from(register));
        }
    }
}

fn hash_program_duration(hash: &mut CanonicalHasher, value: &DurationKind) {
    match value {
        DurationKind::UntilEndOfTurn => hash.tag(1),
        DurationKind::UntilEndOfCombat => hash.tag(2),
        DurationKind::WhileSource => hash.tag(3),
        DurationKind::WhileSourceRemainsTapped => hash.tag(4),
        DurationKind::WhileConditions(conditions) => {
            hash.tag(5);
            hash_len(hash, conditions.len());
            for condition in conditions {
                hash_duration_condition(hash, *condition);
            }
        }
        DurationKind::UntilNextStep { player, step } => {
            hash.tag(6);
            hash.tag(match player {
                DurationPlayer::EffectController => 1,
                DurationPlayer::PermittedPlayer => 2,
            });
            hash.tag(step.tag());
        }
        DurationKind::UntilNextTurn { player } => {
            hash.tag(8);
            hash.tag(match player {
                DurationPlayer::EffectController => 1,
                DurationPlayer::PermittedPlayer => 2,
            });
        }
        DurationKind::Permanent => hash.tag(7),
        DurationKind::UntilOccurrence(event) => {
            hash.tag(29);
            hash.tag(event.tag());
        }
        DurationKind::DuringNextTurn { capture } => {
            hash.tag(9);
            hash.u32(u32::from(*capture));
        }
    }
}

impl CanonicalEncode for EvaluatedProposal {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::CounterChange {
                target,
                counter_kind,
                amount,
            } => {
                hash.tag(6);
                hash.value(target);
                hash.i64(*counter_kind);
                hash.i64(*amount);
            }
            Self::CounterChangeBatch { changes } => {
                hash.tag(7);
                hash_len(hash, changes.len());
                for (target, counter_kind, amount) in changes {
                    hash.value(target);
                    hash.i64(*counter_kind);
                    hash.i64(*amount);
                }
            }
            Self::Damage { target, amount } => {
                hash.tag(4);
                hash.value(target);
                hash.i64(*amount);
            }
            Self::DamageBatch { recipients } => {
                hash.tag(5);
                hash_len(hash, recipients.len());
                for (target, amount) in recipients {
                    hash.value(target);
                    hash.i64(*amount);
                }
            }
            Self::Draw { player, count } => {
                hash.tag(1);
                hash.u32(player.0);
                hash.i64(*count);
            }
            Self::ZoneMove(movement) => {
                hash.tag(2);
                hash.value(movement);
            }
            Self::ZoneMoveBatch { moves } => {
                hash.tag(3);
                hash_len(hash, moves.len());
                for movement in moves {
                    hash.value(movement);
                }
            }
            Self::LifeChange { player, amount } => {
                hash.tag(8);
                hash.u32(player.0);
                hash.i64(*amount);
            }
            Self::CreateToken(creation) => {
                hash.tag(9);
                hash.u32(creation.definition.index());
                hash.bool(creation.creation_x.is_some());
                if let Some(x) = creation.creation_x {
                    hash.i64(x);
                }
                // Present only for two numbers, so other hashes stay.
                if let Some(toughness) = creation.creation_toughness {
                    hash.tag(1);
                    hash.i64(toughness);
                }
                hash.u32(creation.controller.0);
                hash.u32(u32::from(creation.count));
                hash.bool(creation.tapped);
            }
            Self::CopyTokens(copy) => {
                hash.tag(11);
                hash.value(&copy.copied);
                hash.u32(copy.definition.index());
                hash.u32(copy.controller.0);
                hash.u32(u32::from(copy.count));
                hash.bool(copy.tapped);
            }
            Self::LoseGame(player) => {
                hash.tag(10);
                hash.u32(player.0);
            }
        }
    }
}

impl CanonicalEncode for EvaluatedZoneMove {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.value(&self.target);
        hash_location(hash, self.destination);
        hash.u32(self.controller.0);
        hash.bool(self.enters_tapped);
    }
}

impl CanonicalEncode for EvaluationGroup {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        let effects = match self {
            Self::Simultaneous { maximum, effects } => {
                hash.tag(1);
                hash.u32(u32::from(*maximum));
                effects
            }
            Self::ZoneMoveThen { movement, effects } => {
                hash.tag(2);
                hash.value(movement);
                effects
            }
        };
        hash_len(hash, effects.len());
        for effect in effects {
            hash.value(effect);
        }
    }
}

impl CanonicalEncode for EvaluationContinuation {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.bytes(b"vizier-evaluation-continuation-v1");
        hash_len(hash, self.registers.values.len());
        for value in &self.registers.values {
            if let Some(value) = value {
                hash.tag(1);
                hash.value(value);
            } else {
                hash.tag(0);
            }
        }
        for set in [
            &self.state.validated_targets,
            &self.state.invalid_registers,
            &self.state.invalid_captures,
        ] {
            hash_len(hash, set.len());
            for index in set {
                hash.u32(u32::from(*index));
            }
        }
        hash_len(hash, self.state.captures.len());
        for (tag, value) in &self.state.captures {
            hash.u32(u32::from(*tag));
            hash.value(value);
        }
        hash.u64(self.state.remaining_work);
        hash.u32(self.cursor.root_next);
        hash.bool(self.cursor.complete);
        hash_len(hash, self.cursor.frames.len());
        for frame in &self.cursor.frames {
            hash_len(hash, frame.path.len());
            for step in &frame.path {
                hash.u32(step.instruction);
                hash.tag(match step.branch {
                    EvaluationBranch::Then => 1,
                    EvaluationBranch::Else => 2,
                    EvaluationBranch::Iteration => 3,
                    EvaluationBranch::Simultaneous => 4,
                    EvaluationBranch::ZoneMoveThen => 5,
                });
            }
            hash.u32(frame.next);
            if let Some(iteration) = &frame.iteration {
                hash.tag(1);
                hash.u32(u32::from(iteration.item));
                hash.u32(iteration.next);
                hash_len(hash, iteration.values.len());
                for value in &iteration.values {
                    hash.value(value);
                }
            } else {
                hash.tag(0);
            }
            if let Some(group) = &frame.group {
                hash.tag(1);
                hash.value(group);
            } else {
                hash.tag(0);
            }
        }
        hash.bool(self.failed);
    }
}

impl CanonicalEncode for super::DecisionValue {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        if let Self::LandType(value) = self {
            hash.tag(31);
            hash.tag(value.tag());
            return;
        }
        hash.value(&self.evaluation_value());
    }
}

fn hash_clash_request(hash: &mut CanonicalHasher, request: &super::ClashInstruction) {
    hash.u32(request.controller.0);
    hash.bool(request.repeat_process);
    match request.opponent {
        Some(player) => {
            hash.tag(1);
            hash.u32(player.0);
        }
        None => hash.tag(0),
    }
    hash.bool(request.revealed);
    hash_len(hash, request.cards.len());
    for card in &request.cards {
        hash.u32(card.player.0);
        hash.value(&card.object);
        hash.i64(card.mana_value);
        match card.bottom {
            Some(bottom) => {
                hash.tag(1);
                hash.bool(bottom);
            }
            None => hash.tag(0),
        }
    }
}

impl CanonicalEncode for super::DrawCastInstruction {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        if let Some(stage) = self.exile_play {
            hash.tag(match stage {
                super::ExilePlayStage::ExileTop => 2,
                super::ExilePlayStage::PlayArrivals => 3,
            });
        } else if let Some(copy) = &self.copy {
            hash.tag(1);
            hash.value(&copy.target);
            hash.value(&copy.convert_source);
        } else if let Some(offer) = &self.offer {
            hash.tag(4);
            hash.i64(offer.terms.code());
            hash.u32(offer.face.code());
            match &offer.subtype {
                Some(subtype) => {
                    hash.tag(1);
                    hash_len(hash, subtype.len());
                    hash.bytes(subtype.as_bytes());
                }
                None => hash.tag(0),
            }
            match offer.maximum_mana_value {
                Some(maximum) => {
                    hash.tag(1);
                    hash.i64(maximum);
                }
                None => hash.tag(0),
            }
            // An offer without the test keeps its bytes.
            if let Some(object) = &offer.shares_card_type {
                hash.tag(2);
                hash.value(object);
            }
        } else {
            hash.tag(0);
        }
        hash.u32(self.player.0);
        hash.u32(u32::from(self.count));
        hash_len(hash, self.drawn.len());
        for card in &self.drawn {
            hash.value(card);
        }
        if let Some(card) = self.selected {
            hash.tag(1);
            hash.value(&card);
        } else {
            hash.tag(0);
        }
    }
}

fn hash_damage_request(hash: &mut CanonicalHasher, request: &super::DamageInstruction) {
    hash.tag(4);
    hash_len(hash, request.targets.len());
    for (target, amount) in &request.targets {
        hash.value(target);
        hash.i64(*amount);
    }
    match request.result {
        Some(result) => {
            hash.tag(1);
            hash.u32(u32::from(result));
        }
        None => hash.tag(0),
    }
    match &request.progress {
        Some(progress) => {
            hash.tag(1);
            hash.value(progress.as_ref());
        }
        None => hash.tag(0),
    }
}

fn hash_region_card_move(hash: &mut CanonicalHasher, request: &super::RegionCardMoveInstruction) {
    hash.tag(24);
    hash.u32(request.player.0);
    hash_location(hash, request.source);
    hash_location(hash, request.destination);
    hash.tag(request.card_types);
    if let Some((look, counters)) = request.revealed_top {
        hash.bytes(b"reveal-creature-entry");
        hash.u32(u32::from(look));
        hash.u32(u32::from(counters));
    }
    match request.entering_aura {
        Some(aura) => {
            hash.tag(1);
            hash.value(&aura);
        }
        None => hash.tag(0),
    }
}

#[cfg(test)]
mod revealed_discard_tests {
    use super::super::{DiscardInstruction, EvaluationRequest};
    use vizier_core::{CanonicalHasher, PlayerId};
    use vizier_rules::RevealedHandSpellTypes;

    #[test]
    fn revealed_discard_hash_preserves_old_shape_and_binds_each_filter() {
        let request = DiscardInstruction {
            player: PlayerId(2),
            chooser: PlayerId(1),
            count: 1,
            only_if_drawn: false,
            revealed_spell_types: None,
        };
        let digest = |request| {
            let mut hash = CanonicalHasher::new(b"revealed-discard-test");
            hash.value(&EvaluationRequest::Discard(request));
            hash.finish()
        };
        let mut prior = CanonicalHasher::new(b"revealed-discard-test");
        prior.tag(2);
        prior.u32(2);
        prior.u32(1);
        prior.i64(1);
        prior.bool(false);
        assert_eq!(digest(request), prior.finish());
        let hashes = [
            None,
            Some(RevealedHandSpellTypes::Instant),
            Some(RevealedHandSpellTypes::Sorcery),
            Some(RevealedHandSpellTypes::InstantOrSorcery),
        ]
        .map(|filter| {
            digest(DiscardInstruction {
                revealed_spell_types: filter,
                ..request
            })
        });
        for (index, hash) in hashes.iter().enumerate() {
            assert!(!hashes[..index].contains(hash));
        }
    }
}

#[cfg(test)]
mod counter_choice_kind_tests {
    use super::super::{CounterChoiceInstruction, CounterKindId, EvaluationRequest};
    use vizier_core::{CanonicalHasher, PlayerId};

    #[test]
    fn counter_choice_hash_binds_kind_and_preserves_unrestricted_encoding() {
        let mut request = CounterChoiceInstruction {
            player: PlayerId(1),
            holders: vec![],
            destination: None,
            donor: None,
            kind: None,
            minimum: 0,
            maximum: 4,
            picks: vec![],
        };
        let digest = |request: &CounterChoiceInstruction| {
            let mut hash = CanonicalHasher::new(b"counter-choice-kind-test");
            hash.value(&EvaluationRequest::CounterChoice(request.clone()));
            hash.finish()
        };
        let unrestricted = digest(&request);
        let mut prior = CanonicalHasher::new(b"counter-choice-kind-test");
        prior.bytes(b"resolution-counter-choice-v1");
        prior.value(&request.player);
        super::hash_len(&mut prior, 0);
        prior.bool(false);
        prior.u32(0);
        prior.u32(4);
        super::hash_len(&mut prior, 0);
        assert_eq!(unrestricted, prior.finish());
        request.kind = Some(CounterKindId(1));
        let first = digest(&request);
        request.kind = Some(CounterKindId(2));
        assert_ne!(unrestricted, first);
        assert_ne!(first, digest(&request));
        let removal = digest(&request);
        request.donor = Some(vizier_core::ObjectId::from_parts(34, 1));
        let divided = digest(&request);
        assert_ne!(removal, divided);
        request.donor = Some(vizier_core::ObjectId::from_parts(34, 2));
        assert_ne!(divided, digest(&request));
    }
}
