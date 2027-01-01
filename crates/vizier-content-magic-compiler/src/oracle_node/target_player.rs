//! A target player whom a printed test accepts, as "target opponent who
//! controls more lands than you". The test is a read-only program of the
//! source, the controller and the player in question. The engine runs it for
//! each player as the target is chosen and again as the ability resolves
//! (rules 601.2c and 608.2b).
//!
//! Work: one lowering of the player set, linear in its nodes.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::Walk as _;
use vizier_rules::{ProgramKind, ValueType};

use super::bindings::{Bindings, EventPlayer, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::players;
use crate::TargetSpecPredicate;
use crate::gather::Gather as _;

/// The predicate of a slot whose players the printed set narrows.
pub(super) fn lower(
    lowering: &mut Lowering,
    announcing: &mut Scope,
    target: &ir::TargetSpec,
    set: &ir::PlayerSet,
) -> Lowered<TargetSpecPredicate> {
    if let Some(plain) = tested_as_chosen(set) {
        let inner = lower(lowering, announcing, target, &plain)?;
        return Ok(TargetSpecPredicate::Related {
            relation: vizier_content_magic::TargetRelation::AtAnnouncement,
            inner: Box::new(inner),
        });
    }
    // Offering the players must not tell the chooser what a hidden card is.
    let mut hidden = super::limits::HiddenCardRead(false);
    set.walk(&mut hidden);
    let mut scope = Scope::default();
    scope.emitter.read_only();
    scope.bindings = Bindings::with_source();
    // "Than they do": the test can read the player of the event.
    scope.event_player = EventPlayer::Available;
    let source = scope.source_object();
    let controller = scope.controller();
    let candidate = scope.emitter.parameter(ValueType::Player);
    lowering.field("players", |lowering| {
        players::require(lowering, &mut scope, set, candidate)
    })?;
    let program = scope.emitter.finish(ProgramKind::TriggerCondition);
    let event = match scope.event_player {
        EventPlayer::Read(register) => Some(register),
        EventPlayer::Unavailable
        | EventPlayer::Available
        | EventPlayer::ManaActivator { .. }
        | EventPlayer::ManaRecipient(_)
        | EventPlayer::TurnPlayer
        | EventPlayer::SpellCaster(_)
        | EventPlayer::EntryActor
        | EventPlayer::DiscardCause(_)
        | EventPlayer::CaptureOnRead
        | EventPlayer::Requested
        | EventPlayer::Defender(_)
        | EventPlayer::GroupDefender(_)
        | EventPlayer::GroupAttacked(_) => None,
    };
    let expected = source
        .into_iter()
        .chain([controller, candidate])
        .chain(event)
        .gather::<Vec<_>>();
    if hidden.0 || program.parameters != expected {
        return Err(lowering.refuse(
            "TargetSpec",
            target,
            NodeCapability::Engine("a test of a target player that reads the announcing frame"),
        ));
    }
    if event.is_some() {
        // The announcing ability reads that player too, so it stores it.
        lowering.field("players", |lowering| {
            players::lower_player(lowering, announcing, &ir::PlayerRef::EventSubject)
        })?;
    }
    Ok(TargetSpecPredicate::PlayerHolding(Box::new(program)))
}

/// "Target opponent who controls more creatures than you do as you activate
/// this ability": the same set with its test in place, when the set is the
/// opponents and one test that is made at the announcement. The engine knows
/// no other set that a target keeps as the ability resolves.
fn tested_as_chosen(set: &ir::PlayerSet) -> Option<ir::PlayerSet> {
    let ir::PlayerSet::Intersection(parts) = set else {
        return None;
    };
    let [
        opponents @ ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        ir::PlayerSet::AtAnnouncement(test),
    ] = parts.as_slice()
    else {
        return None;
    };
    Some(ir::PlayerSet::Intersection(vec![
        opponents.clone(),
        test.as_ref().clone(),
    ]))
}
