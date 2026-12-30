//! Emit a choice from a legal target group and act on its two captured sets.

use vizier_rules::{
    ActionKind, Capability, ChoosingPlayers, IntegerComparison, IterationAuthority, Operation,
    ProposalKind, QueryKind, ValueType,
};

use super::super::bindings::Scope;
use super::super::each_player_choice::{self, Bound};
use super::super::{operation, values};

/// The legal members (rule 608.2b) of this group have one
/// controller. Each player's domain contains only that player's
/// permanents, and a player with no candidates receives no prompt.
/// The other target is determined by the choice, before any move.
pub(in super::super) fn emit(
    scope: &mut Scope,
    slot: u16,
    amount: u16,
    kind: crate::CounterKind,
) -> Option<()> {
    let (_, count) = scope.bindings.fixed_group(slot)?;
    let group = scope.bindings.group(slot)?;
    if count != 2
        || group.maximum != count
        || !group.permanent
        || !scope.bindings.shared_controller_groups.contains(&slot)
    {
        return None;
    }
    let chooser = scope.controller();
    let candidates = group.objects;
    let (chosen, unchosen) = each_player_choice::select_by_players_bounded(
        scope,
        chooser,
        ChoosingPlayers::All,
        candidates,
        false,
        (Bound::Fixed(1), Bound::Fixed(1)),
    );
    let chosen_count = values::query_int(scope, QueryKind::ObjectSetSize, chosen);
    let one = scope.emitter.constant(1);
    let exactly_one = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: exactly_one,
        left: chosen_count,
        right: one,
        comparison: IntegerComparison::Equal,
    });

    scope.emitter.open_block();
    operation::apply(scope, ActionKind::BatchSacrifice, vec![chosen], count);
    let counter = scope.emitter.constant(kind.runtime_tag());
    let amount = scope.emitter.constant(i64::from(amount));
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(kind));
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let target = super::super::objects::as_target(scope, item);
    operation::propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[target, counter, amount],
    );
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: unchosen,
        item,
        maximum: count,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    let then_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: exactly_one,
        then_operations,
        else_operations: Vec::new(),
    });
    Some(())
}
