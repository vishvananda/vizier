//! Canonical structural program traversal, preserving the established Magic bytes.
//! Query and contribution encodings belong to the selected game vocabulary.
use crate::{OperationIr as Operation, ProgramAction, ProgramIr as Program, ProgramKind, Register};
use vizier_core::{CanonicalEncode, CanonicalHasher};
fn hash_len(hash: &mut CanonicalHasher, length: usize) {
    hash.u64(length as u64);
}
#[path = "program_hash_kinds.rs"]
mod ir;
pub use ir::*;

pub fn hash_programs<
    'a,
    Q: Copy + CanonicalEncode + 'a,
    A: ProgramAction + 'a,
    C: Copy + CanonicalEncode + 'a,
>(
    hash: &mut CanonicalHasher,
    programs: impl IntoIterator<Item = &'a Program<Q, A, C>, IntoIter: ExactSizeIterator>,
) {
    let programs = programs.into_iter();
    hash_len(hash, programs.len());
    for program in programs {
        hash.u32(u32::from(program.version));
        hash.u32(u32::from(program.continuation_version));
        hash_program_kind(hash, program.kind);
        hash_registers(hash, &program.parameters);
        hash_len(hash, program.captures.len());
        for capture in &program.captures {
            hash.u32(u32::from(capture.tag));
            hash_capture_kind(hash, capture.kind);
            hash_value_type(hash, capture.value_type);
        }
        hash_len(hash, program.required_capabilities.len());
        for capability in &program.required_capabilities {
            hash_capability(hash, *capability);
        }
        hash_operations(hash, &program.operations);
    }
}

pub fn hash_operations<Q: Copy + CanonicalEncode, A: ProgramAction, C: Copy + CanonicalEncode>(
    hash: &mut CanonicalHasher,
    operations: &[Operation<Q, A, C>],
) {
    hash_len(hash, operations.len());
    for operation in operations {
        hash_operation(hash, operation);
    }
}

pub fn hash_operation<Q: Copy + CanonicalEncode, A: ProgramAction, C: Copy + CanonicalEncode>(
    hash: &mut CanonicalHasher,
    operation: &Operation<Q, A, C>,
) {
    match operation {
        Operation::ConstInt { out, value } => {
            hash.tag(1);
            hash_register(hash, *out);
            hash.i64(*value);
        }
        Operation::ConstBool { out, value } => {
            hash.tag(19);
            hash_register(hash, *out);
            hash.bool(*value);
        }
        Operation::ConstDuration { out, value } => {
            hash.tag(20);
            hash_register(hash, *out);
            hash_duration_kind(hash, value);
        }
        Operation::ConstScheduleBoundary { out, value } => {
            hash.tag(28);
            hash_register(hash, *out);
            hash_schedule_boundary_kind(hash, *value);
        }
        Operation::ConstSubtype { out, value } => hash_subtype_constant(hash, *out, value),
        operation @ (Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }) => ir::hash_rule_operand(hash, operation),
        Operation::LoadCapture { out, capture_tag } => {
            hash.tag(2);
            hash_register(hash, *out);
            hash.u32(u32::from(*capture_tag));
        }
        Operation::Query { out, kind, inputs } => {
            hash.tag(3);
            hash_register(hash, *out);
            hash_query_kind(hash, *kind);
            hash_registers(hash, inputs);
        }
        Operation::ResolveRegion { out, kind, owner } => {
            hash.tag(21);
            hash_register(hash, *out);
            hash_region_kind(hash, *kind);
            hash_option_register(hash, *owner);
        }
        Operation::Select {
            out,
            selector,
            inputs,
            maximum,
        } => {
            hash.tag(4);
            hash_register(hash, *out);
            hash_selector_kind(hash, *selector);
            hash_registers(hash, inputs);
            hash.u32(u32::from(*maximum));
        }
        Operation::SelectMatching {
            out,
            objects,
            predicate,
            inputs,
            maximum,
        } => {
            hash.tag(41);
            hash_register(hash, *out);
            hash_register(hash, *objects);
            hash_predicate(hash, predicate);
            hash_registers(hash, inputs);
            hash.u32(u32::from(*maximum));
        }
        Operation::SelectEntering {
            out,
            objects,
            predicate,
            inputs,
            maximum,
            owners_control,
        } => {
            hash.tag(56);
            hash.bool(*owners_control);
            hash_register(hash, *out);
            hash_register(hash, *objects);
            hash_predicate(hash, predicate);
            hash_registers(hash, inputs);
            hash.u32(u32::from(*maximum));
        }
        operation @ Operation::CountMoves { .. } => hash_move_count(hash, operation),
        Operation::AggregateObjects {
            out,
            objects,
            measure,
            reduction,
            maximum,
        } => {
            hash.tag(42);
            hash_register(hash, *out);
            hash_register(hash, *objects);
            hash.tag(measure.tag());
            if let Some(operand) = measure.operand() {
                hash.tag(operand);
            }
            hash.tag(reduction.tag());
            hash.u32(u32::from(*maximum));
        }
        Operation::ValidateTarget {
            target,
            target_spec,
        } => {
            hash.tag(5);
            hash_register(hash, *target);
            hash.u32(*target_spec);
        }
        Operation::CalculateCost { out, base, payer } => {
            hash.tag(6);
            hash_registers(hash, &[*out, *base, *payer]);
        }
        Operation::PayCost { out, cost, payer } => hash_payment(hash, [*out, *payer], cost),
        Operation::ChooseOutsideCard {
            player,
            predicate,
            inputs,
            also,
            top_of_library,
            reveal,
            continuation_slot,
        } => {
            hash.tag(55);
            hash_register(hash, *player);
            hash_predicate(hash, predicate);
            hash_registers(hash, inputs);
            hash.bool(also.is_some());
            if let Some(also) = also {
                hash_register(hash, *also);
            }
            hash.bool(*top_of_library);
            hash.bool(*reveal);
            hash.u32(u32::from(*continuation_slot));
        }
        Operation::Choose {
            out,
            player,
            options,
            kind,
            continuation_slot,
            maximum,
        } => {
            hash.tag(8);
            hash_registers(hash, &[*out, *player, *options]);
            hash_decision_kind(hash, *kind);
            hash.u32(u32::from(*continuation_slot));
            hash.u32(u32::from(*maximum));
        }
        Operation::Capture { capture_tag, value } => {
            hash.tag(9);
            hash.u32(u32::from(*capture_tag));
            hash_register(hash, *value);
        }
        operation @ (Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }) => hash_checked_arithmetic(hash, operation),
        Operation::AsTarget { out, input } => hash_as_target(hash, *out, *input),
        Operation::IntegerFunction {
            out,
            function,
            inputs,
        } => {
            hash.tag(57);
            hash_registers(hash, &[*out]);
            hash.tag(function.tag());
            hash_registers(hash, inputs);
        }
        Operation::ProposeEvent { kind, inputs } => {
            hash.tag(11);
            hash_proposal_kind(hash, *kind);
            hash_registers(hash, inputs);
        }
        Operation::ProposeEventWithResult { out, kind, inputs } => {
            hash_result_proposal(hash, *out, *kind, inputs);
        }
        Operation::ProposeZoneMoveThen { inputs, operations } => {
            hash.tag(35);
            hash_registers(hash, inputs);
            hash_operations(hash, operations);
        }
        Operation::ReplaceDamage {
            proposal,
            new_amount,
        } => {
            hash.tag(12);
            hash_registers(hash, &[*proposal, *new_amount]);
        }
        Operation::NativeCall {
            operation_id,
            inputs,
            output,
            item_bound,
        } => {
            hash.tag(13);
            hash.u32(*operation_id);
            hash_registers(hash, inputs);
            hash_option_register(hash, *output);
            hash.u32(u32::from(*item_bound));
        }
        Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot,
            item_bound,
        } => {
            hash.tag(18);
            hash_action_kind(hash, *kind);
            hash_registers(hash, inputs);
            match continuation_slot {
                Some(slot) => {
                    hash.bool(true);
                    hash.u32(u32::from(*slot));
                }
                None => hash.bool(false),
            }
            hash.u32(u32::from(*item_bound));
        }
        Operation::EmitContribution { kind, inputs } => {
            hash.tag(22);
            hash_contribution_kind(hash, *kind);
            hash_registers(hash, inputs);
        }
        Operation::EmitSpellCostAdjustment {
            payer,
            predicate,
            inputs,
            amount,
            increase,
        } => {
            hash.tag(43);
            hash.tag(payer.tag());
            hash.bool(predicate.is_some());
            if let Some(predicate) = predicate {
                hash_predicate(hash, predicate);
            }
            hash_registers(hash, inputs);
            hash.u32(*amount);
            hash.bool(*increase);
        }
        operation @ Operation::EmitProhibition { .. } => hash_prohibition(hash, operation),
        Operation::ChangeSpell {
            inputs,
            next,
            changes,
        } => {
            hash.tag(50);
            hash_registers(hash, inputs);
            hash_next_spell(hash, next.as_ref());
            hash.u32(u32::try_from(changes.len()).unwrap_or(u32::MAX));
            for change in changes {
                hash_spell_change(hash, change);
            }
        }
        Operation::EmitPlayPermission {
            permission,
            predicate,
            inputs,
        } => {
            hash.tag(47);
            for tag in permission.tags() {
                hash.tag(tag);
            }
            hash.bool(predicate.is_some());
            if let Some(predicate) = predicate {
                hash_predicate(hash, predicate);
            }
            hash_registers(hash, inputs);
        }
        Operation::EmitProtection { quality, inputs } => {
            hash.tag(44);
            hash_predicate(hash, quality);
            hash_registers(hash, inputs);
        }
        Operation::EmitGraveyardExile {
            predicate,
            inputs,
            cards_only,
            from_battlefield,
            counters,
        } => {
            hash.tag(51);
            hash.bool(predicate.is_some());
            if let Some(predicate) = predicate {
                hash_predicate(hash, predicate);
            }
            hash_registers(hash, inputs);
            hash.bool(*cards_only);
            hash.bool(*from_battlefield);
            if let Some((kind, count)) = counters {
                hash.tag(kind.tag());
                hash.tag(*count);
            }
        }
        Operation::EmitDamageRule { rule } => {
            hash.tag(49);
            hash_damage_rule(hash, rule);
        }
        Operation::EmitRestriction { kind, inputs } => {
            hash.tag(23);
            hash_restriction_kind(hash, *kind);
            hash_registers(hash, inputs);
        }
        Operation::If {
            condition,
            then_operations,
            else_operations,
        } => {
            hash.tag(14);
            hash_register(hash, *condition);
            hash_operations(hash, then_operations);
            hash_operations(hash, else_operations);
        }
        Operation::ForEach {
            collection,
            item,
            maximum,
            authority,
            operations,
        } => {
            hash.tag(15);
            hash_registers(hash, &[*collection, *item]);
            hash.u32(u32::from(*maximum));
            hash_iteration_authority(hash, *authority);
            hash_operations(hash, operations);
        }
        operation @ Operation::Simultaneous { .. } => hash_simultaneous(hash, operation),
        Operation::Return => hash.tag(16),
        Operation::Fail { code } => {
            hash.tag(17);
            hash.u32(u32::from(*code));
        }
    }
}

fn hash_checked_arithmetic<
    Q: Copy + CanonicalEncode,
    A: ProgramAction,
    C: Copy + CanonicalEncode,
>(
    hash: &mut CanonicalHasher,
    operation: &Operation<Q, A, C>,
) {
    match operation {
        Operation::CheckedSubtractFloorZero { out, left, right } => {
            hash.tag(10);
            hash_registers(hash, &[*out, *left, *right]);
        }
        Operation::CompareInt {
            out,
            left,
            right,
            comparison,
        } => {
            hash.tag(24);
            hash_registers(hash, &[*out, *left, *right]);
            hash.tag(comparison.tag());
        }
        Operation::CheckedDivide {
            out,
            dividend,
            divisor,
            rounding,
        } => {
            hash.tag(25);
            hash_registers(hash, &[*out, *dividend, *divisor]);
            hash.tag(rounding.tag());
        }
        Operation::CheckedNegate { out, input } => {
            hash.tag(26);
            hash_registers(hash, &[*out, *input]);
        }
        Operation::CheckedMultiply { out, left, right } => {
            hash.tag(32);
            hash_registers(hash, &[*out, *left, *right]);
        }
        Operation::CheckedAdd { out, left, right } => {
            hash.tag(33);
            hash_registers(hash, &[*out, *left, *right]);
        }
        Operation::CheckedSubtract { out, left, right } => {
            hash.tag(34);
            hash_registers(hash, &[*out, *left, *right]);
        }
        _ => unreachable!("checked arithmetic dispatcher only accepts arithmetic operations"),
    }
}

fn hash_move_count<Q: Copy + CanonicalEncode, A: ProgramAction, C: Copy + CanonicalEncode>(
    hash: &mut CanonicalHasher,
    operation: &Operation<Q, A, C>,
) {
    let Operation::CountMoves {
        out,
        moves,
        predicate,
        inputs,
    } = operation
    else {
        unreachable!("move count hasher")
    };
    if let Some((from, to)) = moves.plain_moves() {
        hash.tag(45);
        hash_register(hash, *out);
        hash.tag(from.map_or(0, crate::HistoryZone::tag));
        hash.tag(to.map_or(0, crate::HistoryZone::tag));
    } else {
        hash.tag(48);
        hash_register(hash, *out);
        for tag in moves.tags() {
            hash.tag(tag);
        }
    }
    match predicate {
        Some(predicate) => {
            hash.tag(1);
            hash_predicate(hash, predicate);
        }
        None => hash.tag(0),
    }
    hash_registers(hash, inputs);
}

fn hash_prohibition<Q: Copy + CanonicalEncode, A: ProgramAction, C: Copy + CanonicalEncode>(
    hash: &mut CanonicalHasher,
    operation: &Operation<Q, A, C>,
) {
    let Operation::EmitProhibition {
        act,
        predicate,
        inputs,
    } = operation
    else {
        unreachable!("prohibition hasher")
    };
    hash.tag(46);
    let (act, players) = act.tags();
    hash.tag(act);
    hash.tag(players);
    match predicate {
        Some(predicate) => {
            hash.tag(1);
            hash_predicate(hash, predicate);
        }
        None => hash.tag(0),
    }
    hash_registers(hash, inputs);
}

/// A payment states its tags after the mana cost, only when they apply.
fn hash_payment(
    hash: &mut CanonicalHasher,
    registers: [Register; 2],
    cost: &crate::ManaCostOperand,
) {
    hash.tag(7);
    hash_registers(hash, &registers);
    ir::hash_mana_cost(hash, cost);
    if cost.mandatory {
        hash.tag(52);
    }
    if let Some(of) = cost.of {
        hash.tag(53);
        hash_registers(hash, &[of]);
        hash.u32(cost.less);
    }
    if cost.any {
        hash.tag(54);
    }
    if cost.repeated {
        hash.tag(56);
    }
}

fn hash_result_proposal(
    hash: &mut CanonicalHasher,
    out: Register,
    kind: crate::ProposalKind,
    inputs: &[Register],
) {
    hash.tag(31);
    hash_register(hash, out);
    hash_proposal_kind(hash, kind);
    hash_registers(hash, inputs);
}

fn hash_subtype_constant(hash: &mut CanonicalHasher, out: Register, value: &str) {
    hash.tag(29);
    hash_register(hash, out);
    hash.bytes(value.as_bytes());
}

fn hash_simultaneous<Q: Copy + CanonicalEncode, A: ProgramAction, C: Copy + CanonicalEncode>(
    hash: &mut CanonicalHasher,
    operation: &Operation<Q, A, C>,
) {
    let Operation::Simultaneous {
        maximum,
        operations,
    } = operation
    else {
        unreachable!("simultaneous hasher")
    };
    hash.tag(30);
    hash.u32(u32::from(*maximum));
    hash_operations(hash, operations);
}

fn hash_as_target(hash: &mut CanonicalHasher, out: Register, input: Register) {
    hash.tag(27);
    hash_registers(hash, &[out, input]);
}

#[path = "program_hash_registers.rs"]
mod static_helpers;
#[allow(
    clippy::wildcard_imports,
    reason = "the private hashing shard preserves established module entry points"
)]
pub use static_helpers::*;

impl CanonicalEncode for crate::QueryKind {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.tag(self.tag());
    }
}
impl CanonicalEncode for crate::ContributionKind {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.tag(self.tag());
    }
}

fn hash_damage_rule(hash: &mut CanonicalHasher, rule: &crate::DamageRule<Register>) {
    let (change, value) = rule.change.tags();
    // The two high bits of the change tag say that counters follow the events
    // and that a threshold follows the value.
    hash.tag(
        change
            | if rule.counters.is_some() { 0x80 } else { 0 }
            | if rule.threshold.is_some() { 0x40 } else { 0 },
    );
    hash.u32(value);
    if let Some(threshold) = rule.threshold {
        let (form, bound) = threshold.tags();
        hash.tag(form);
        hash.u32(bound);
    }
    hash_len(hash, rule.events.len());
    for event in &rule.events {
        hash.i64(event.damage.tag());
        hash.tag(event.source_kind.tag());
        hash_damage_party(hash, &event.source);
        hash.i64(event.players.tag());
        hash.bool(event.objects.is_some());
        if let Some(objects) = &event.objects {
            hash_damage_party(hash, objects);
        }
    }
    if let Some(counters) = rule.counters {
        let (kind, remove, form, count) = counters.tags();
        hash.i64(kind);
        hash.tag(remove);
        hash.tag(form);
        hash.u32(count);
    }
}

fn hash_damage_party(hash: &mut CanonicalHasher, party: &crate::DamageParty<Register>) {
    match party {
        crate::DamageParty::Any => hash.tag(0),
        crate::DamageParty::Host => hash.tag(1),
        crate::DamageParty::OfThosePlayers => hash.tag(22),
        crate::DamageParty::Described { predicate, inputs } => {
            hash.tag(2);
            hash_predicate(hash, predicate);
            hash_registers(hash, inputs);
        }
    }
}

fn hash_next_spell(hash: &mut CanonicalHasher, next: Option<&crate::NextSpell>) {
    hash.bool(next.is_some());
    let Some(next) = next else {
        return;
    };
    hash.bool(next.predicate.is_some());
    if let Some(predicate) = &next.predicate {
        hash_predicate(hash, predicate);
    }
    // A tag above the two Boolean values marks a static rule, so the hash of
    // an awaiting effect does not change.
    if let Some(standing) = next.standing {
        hash.tag(standing.span.tag());
        hash.tag(standing.players.tag());
        hash.tag(standing.frequency.tag());
        hash.tag(standing.origin.map_or(0, crate::CastOrigin::tag));
    } else if let Some(origin) = next.origin {
        // Above the tags of the static rules.
        hash.tag(5);
        hash.bool(next.this_turn);
        hash.tag(origin.tag());
    } else {
        hash.bool(next.this_turn);
    }
}

fn hash_spell_change(hash: &mut CanonicalHasher, change: &crate::SpellChange) {
    hash.tag(change.tag());
    match change {
        crate::SpellChange::CantBeCounteredBySpells { colors } => hash.tag(*colors),
        crate::SpellChange::CantBeCountered
        | crate::SpellChange::AsThoughFlash
        | crate::SpellChange::OfferLifeByManaValue
        | crate::SpellChange::EntersTapped
        | crate::SpellChange::ReduceGenericRead => {}
        crate::SpellChange::ReduceGeneric(amount) | crate::SpellChange::IncreaseGeneric(amount) => {
            hash.u32(*amount);
        }
        crate::SpellChange::EntersWithCountersRead { kind } => hash.tag(kind.tag()),
        crate::SpellChange::EntersWithCounters { kind, count } => {
            hash.tag(kind.tag());
            hash.u32(u32::from(*count));
        }
        crate::SpellChange::GrantAbility(ability) => hash_spell_ability(hash, ability),
        crate::SpellChange::ResolvesInstead(crate::ResolveInstead::Plotted) => hash.tag(1),
        crate::SpellChange::ResolvesInstead(crate::ResolveInstead::Suspended(counters)) => {
            hash.tag(2);
            hash.u32(u32::from(*counters));
        }
        crate::SpellChange::ResolvesInstead(crate::ResolveInstead::Hand) => hash.tag(3),
        crate::SpellChange::ResolvesInstead(crate::ResolveInstead::Exiled) => hash.tag(4),
        crate::SpellChange::KeywordCost {
            cast,
            increase,
            amount,
        } => {
            hash.tag(cast.tag());
            hash.bool(*increase);
            hash.u32(*amount);
        }
    }
}

fn hash_spell_ability(hash: &mut CanonicalHasher, ability: &crate::SpellAbility) {
    hash.tag(ability.tag());
    match ability {
        crate::SpellAbility::Affinity(quality) => {
            hash.tag(quality.tag());
            match quality {
                crate::SpellAffinity::PermanentType(bit) => hash.tag(*bit),
                crate::SpellAffinity::Subtype(name) => {
                    hash.u32(u32::try_from(name.len()).unwrap_or(u32::MAX));
                    hash.bytes(name.as_bytes());
                }
                crate::SpellAffinity::Tokens => {}
            }
        }
        crate::SpellAbility::Convoke
        | crate::SpellAbility::Improvise
        | crate::SpellAbility::Undaunted
        | crate::SpellAbility::Cascade
        | crate::SpellAbility::Storm
        | crate::SpellAbility::Delve
        | crate::SpellAbility::Replicate
        | crate::SpellAbility::Emerge
        | crate::SpellAbility::Demonstrate
        | crate::SpellAbility::Ripple
        | crate::SpellAbility::Rebound => {}
        crate::SpellAbility::Casualty(power) => hash.u32(u32::from(*power)),
        crate::SpellAbility::Prowl(mana) | crate::SpellAbility::Freerunning(mana) => {
            hash.bytes(mana);
        }
    }
}

fn hash_shared_quality(hash: &mut CanonicalHasher, quality: crate::SharedQuality) {
    match quality {
        crate::SharedQuality::Of(quality) => {
            hash.tag(crate::ObjectMeasure::Quality(quality).tag());
        }
        crate::SharedQuality::CardTypeAmong(mask) => {
            hash.tag(crate::SHARED_CARD_TYPE_AMONG_TAG);
            hash.tag(mask);
        }
    }
}

pub fn hash_predicate(hash: &mut CanonicalHasher, predicate: &crate::ObjectPredicate) {
    use crate::ObjectPredicate;
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            hash.tag(if matches!(predicate, ObjectPredicate::All(_)) {
                1
            } else {
                2
            });
            hash_len(hash, members.len());
            for member in members {
                hash_predicate(hash, member);
            }
        }
        ObjectPredicate::Not(member) => {
            hash.tag(3);
            hash_predicate(hash, member);
        }
        ObjectPredicate::CardTypes(mask) => {
            hash.tag(4);
            hash.u32(u32::from(*mask));
        }
        ObjectPredicate::Supertype(tag) => {
            hash.tag(5);
            hash.i64(*tag);
        }
        ObjectPredicate::Subtype(input) => {
            hash.tag(6);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::Colors(mask) => {
            hash.tag(7);
            hash.u32(u32::from(*mask));
        }
        ObjectPredicate::Keyword(tag) => {
            hash.tag(8);
            hash.i64(*tag);
        }
        ObjectPredicate::ControlledBy(input) => {
            hash.tag(9);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::ControlledByOpponentOf(input) => {
            hash.tag(10);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::OwnedBy(input) => {
            hash.tag(11);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::OwnedByOpponentOf(input) => {
            hash.tag(45);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::SameObject(input) => {
            hash.tag(18);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::Token => hash.tag(12),
        ObjectPredicate::Tapped => hash.tag(13),
        ObjectPredicate::Attacking => hash.tag(14),
        ObjectPredicate::Blocking => hash.tag(15),
        ObjectPredicate::ControlledByMonarch => hash.tag(63),
        ObjectPredicate::CountsAsNamed(name) => {
            hash.tag(62);
            hash.bytes(&name.0);
        }
        ObjectPredicate::CardName(name) => {
            hash.tag(20);
            hash.bytes(&name.0);
        }
        ObjectPredicate::State(fact) => {
            hash.tag(23);
            hash.tag(fact.tag());
        }
        ObjectPredicate::CardProperty(property) => {
            hash.tag(50);
            hash.i64(property.runtime_tag());
        }
        ObjectPredicate::HasCardNameInput(input) => {
            hash.tag(51);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::HasCardTypeInput(input) => {
            hash.tag(90);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::ChosenBySource { kind, source } => {
            hash.tag(25);
            hash.tag(kind.tag());
            hash.u32(u32::from(*source));
        }
        ObjectPredicate::HasColorInput(input) => {
            hash.tag(26);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::AttachedTo(host) => {
            hash.tag(27);
            hash_predicate(hash, host);
        }
        // The name of one object keeps its own short encoding.
        ObjectPredicate::Shares {
            quality: crate::SharedQuality::Of(crate::ObjectQuality::Name),
            with: crate::SharedWith::Object,
            input,
        } => {
            hash.tag(28);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::Shares {
            quality,
            with,
            input,
        } => {
            hash.tag(29);
            hash_shared_quality(hash, *quality);
            hash.tag(with.tag());
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::KeywordFamily(family) => {
            hash.tag(30);
            hash.tag(family.tag());
        }
        ObjectPredicate::AttackingPlayer { defender, input } => {
            hash.tag(31);
            hash.tag(defender.tag());
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::BlockRelation { role, input } => {
            hash.tag(32);
            hash.tag(role.tag());
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::InSet { input } => {
            hash.tag(33);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::AttachedToPlayer { input } => {
            hash.tag(34);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::HasAttached(test) => {
            hash.tag(35);
            hash_predicate(hash, test);
        }
        ObjectPredicate::PairedWith(member) => {
            hash.tag(58);
            hash_predicate(hash, member);
        }
        ObjectPredicate::InBlockWith { role, member } => {
            hash.tag(57);
            hash.tag(role.tag());
            hash_predicate(hash, member);
        }
        ObjectPredicate::ActedWith { act, role, partner } => {
            hash.tag(59);
            hash.tag(act.tag());
            hash.tag(role.tag());
            hash_predicate(hash, partner);
        }
        ObjectPredicate::SharesWithExiled { quality, input } => {
            hash.tag(60);
            hash_shared_quality(hash, *quality);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::SharesWithPresent {
            quality,
            with,
            set,
            member,
        } => {
            hash.tag(180);
            hash_shared_quality(hash, *quality);
            hash.tag(with.tag());
            hash.tag(set.tag());
            hash_predicate(hash, member);
        }
        ObjectPredicate::ExtremeAmongPresent {
            number,
            highest,
            member,
        } => {
            hash.tag(181);
            hash.tag(number.tag());
            hash.tag(u8::from(*highest));
            hash_predicate(hash, member);
        }
        ObjectPredicate::ManaSpentFrom { activation, source } => {
            hash.tag(49);
            hash.tag(u8::from(*activation));
            hash_predicate(hash, source);
        }
        ObjectPredicate::ConvokedSource(input) => {
            hash.tag(110);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::DamagedThisTurnBy(input) => {
            hash.tag(43);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::NonManaActivatedAbility => hash.tag(48),
        ObjectPredicate::HasBasicLandType => hash.tag(56),
        ObjectPredicate::CountersPut { by, kind } => {
            hash.tag(201);
            hash.tag(u8::from(by.is_some()));
            hash.u32(u32::from(by.unwrap_or_default()));
            hash.tag(kind.map_or(0, crate::CounterKind::tag));
        }
        ObjectPredicate::DamagedPlayerThisTurn(input) => {
            hash.tag(44);
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::TargetsPermanent(test) => {
            hash.tag(40);
            hash_predicate(hash, test);
        }
        ObjectPredicate::TargetsPlayer(players) => {
            hash.tag(41);
            hash.tag(players.tag());
            if let Some(input) = players.input() {
                hash.u32(u32::from(input));
            }
        }
        ObjectPredicate::OnStack(fact) => {
            hash.tag(46);
            hash.tag(fact.tag());
        }
        ObjectPredicate::AbilityOf(source) => {
            hash.tag(47);
            hash_predicate(hash, source);
        }
        ObjectPredicate::CastFrom { zone, owner, by } => {
            hash.tag(42);
            hash.tag(zone.tag());
            hash.tag(owner.tag());
            if let crate::CastZoneOwner::Player(input) = owner {
                hash.u32(u32::from(*input));
            }
            hash.tag(u8::from(by.is_some()));
            if let Some(input) = by {
                hash.u32(u32::from(*input));
            }
        }
        ObjectPredicate::Colorless => hash.tag(16),
        ObjectPredicate::Modified => hash.tag(22),
        ObjectPredicate::HasCounter => hash.tag(21),
        ObjectPredicate::CounterCount {
            kind,
            comparison,
            value,
        } => {
            hash.tag(19);
            // No counter kind has the tag zero.
            hash.tag(kind.map_or(0, crate::CounterKind::tag));
            hash.tag(comparison.tag());
            hash.i64(*value);
        }
        ObjectPredicate::Compare {
            number,
            comparison,
            value,
        } => {
            hash.tag(17);
            hash.tag(number.tag());
            hash.tag(comparison.tag());
            hash.i64(*value);
        }
        ObjectPredicate::ParityInput { number, input } => {
            hash.tag(61);
            hash.tag(number.tag());
            hash.u32(u32::from(*input));
        }
        ObjectPredicate::CompareInput {
            number,
            comparison,
            input,
        } => {
            hash.tag(24);
            hash.tag(number.tag());
            hash.tag(comparison.tag());
            hash.u32(u32::from(*input));
        }
    }
}
