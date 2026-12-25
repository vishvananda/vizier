//! Rules 314.4 and 904.8: the abilities of a scheme function while its card is
//! face up in the command zone. Each ability lowers as that of a permanent and
//! then moves to that zone. An ability that no observer of the zone reads
//! refuses, so that no ability of the card stays silent.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use crate::{
    AbilityKind, AbilitySpec, AbilityZone, CompiledCard, Layout, TriggerEventKind, TriggerSubject,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, ContributionKind, Operation, Program, ProposalKind, RegionKind, ValueType,
};

/// Moves the abilities of a scheme to the command zone, or names the first one
/// that does not function there.
pub(crate) fn place(card: &mut CompiledCard) -> Result<(), &'static str> {
    if card.card.layout != Layout::Scheme {
        return Ok(());
    }
    for ability in card
        .abilities
        .iter_mut()
        .filter(|ability| ability.intrinsic)
    {
        if ability.spec.active_zones != [AbilityZone::Battlefield] {
            return Err("an ability of a scheme that names another zone [engine:command zone]");
        }
        if !functions(&ability.spec, &ability.program) {
            return Err(
                "an ability of a scheme that no command zone observer reads [engine:command zone]",
            );
        }
        ability.spec.active_zones = vec![AbilityZone::Command];
    }
    Ok(())
}

fn functions(spec: &AbilitySpec, program: &Program) -> bool {
    match spec.kind {
        AbilityKind::Static => program.operations.iter().all(changes_characteristics),
        AbilityKind::Triggered => spec.trigger.as_ref().is_some_and(|trigger| {
            std::iter::once(trigger.event)
                .chain(trigger.additional_events.iter().copied())
                .all(|event| observed(event, trigger.subject))
        }),
        AbilityKind::Activated | AbilityKind::Spell => false,
    }
}

/// The static programs that the characteristics of permanents read from the
/// command zone. Rules of costs, damage, land plays and every other rule that
/// only permanents are asked for stay refused.
fn changes_characteristics(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness | ContributionKind::GrantKeyword,
                ..
            }
            | Operation::Return
    )
}

/// The events whose collectors read the sources of the command zone: zone
/// changes, casts, the beginning of a step, draws, watched damage and the acts
/// of a player.
fn observed(event: TriggerEventKind, subject: TriggerSubject) -> bool {
    matches!(subject, TriggerSubject::MatchingDamage(_))
        || matches!(
            event,
            TriggerEventKind::ZoneChange
                | TriggerEventKind::SpellCast
                | TriggerEventKind::StepOrPhase
                | TriggerEventKind::DrawCard
                | TriggerEventKind::PlayerAction(_)
        )
}

/// "Abandon this scheme" (rule 701.33) is a move of the source to the command
/// zone, where it already is: the engine turns a face-up ongoing scheme face
/// down on the bottom of its deck.
pub(super) fn abandon(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let gap = NodeCapability::Engine("abandon of a scheme by this player or without its source");
    let you = matches!(
        operation,
        ir::Operation::AbandonScheme {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        }
    );
    if !you {
        return Err(lowering.refuse("Operation", operation, gap));
    }
    let Some(source) = scope.source_object() else {
        return Err(lowering.refuse("Operation", operation, gap));
    };
    let target = scope.emitter.register(ValueType::Target);
    scope.emitter.push(Operation::AsTarget {
        out: target,
        input: source,
    });
    let region = super::movement::resolve_region(scope, RegionKind::Command, None);
    let controller = scope.controller();
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![target, region, controller],
    });
    Ok(())
}
