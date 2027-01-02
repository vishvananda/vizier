//! Rules 311.4, 314.4, 315.5, 901.7 and 904.8: the abilities of a scheme, a
//! plane or a conspiracy function while its card is face up in the command
//! zone. Each ability lowers as that of a permanent and then moves to that
//! zone. An ability that no observer of the zone reads
//! refuses, so that no ability of the card stays silent.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use crate::{
    AbilityKind, AbilitySpec, AbilityZone, CompiledCard, Layout, TriggerEventKind, TriggerSubject,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, ContributionKind, Operation, Program, ProhibitedAct, ProposalKind, QueryKind,
    RegionKind, RestrictionKind, ValueType,
};

/// Moves the abilities of a scheme, a plane or a conspiracy to the command
/// zone, or names the first one that does not function there.
pub(crate) fn place(card: &mut CompiledCard) -> Result<(), &'static str> {
    let conspiracy = card.card.faces.iter().any(|face| {
        face.type_line
            .card_types
            .iter()
            .any(|kind| kind == "Conspiracy")
    });
    if !(conspiracy || matches!(card.card.layout, Layout::Scheme | Layout::Planar)) {
        return Ok(());
    }
    // A named card is linked only for a conjuring card, and the evidence of a
    // command zone card has no such card to link.
    if card.named_conjure_dependencies().next().is_some() {
        return Err("a command zone card that names another card [engine:named card]");
    }
    for ability in card
        .abilities
        .iter_mut()
        .filter(|ability| ability.intrinsic)
    {
        if ability.spec.active_zones != [AbilityZone::Battlefield] {
            return Err(
                "an ability of a command zone card that names another zone [engine:command zone]",
            );
        }
        if !functions(&ability.spec, &ability.program) {
            return Err(
                "an ability of a command zone card that no observer of the zone reads [engine:command zone]",
            );
        }
        ability.spec.active_zones = vec![AbilityZone::Command];
    }
    Ok(())
}

fn functions(spec: &AbilitySpec, program: &Program) -> bool {
    match spec.kind {
        // The cost rules are collected from the command zone too. The decoder
        // accepts the whole program or none of it.
        AbilityKind::Static => {
            vizier_content_magic::decode_static_cost_modifier(program).is_ok()
                || program.operations.iter().all(changes_characteristics)
        }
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
            | Operation::ConstBool { .. }
            | Operation::ConstSubtype { .. }
            // A value that each permanent counts for itself.
            | Operation::Query {
                kind: QueryKind::ObjectCharacteristicCount,
                ..
            }
            | Operation::CheckedMultiply { .. }
            | Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness
                    | ContributionKind::GrantKeyword
                    | ContributionKind::GrantAbility
                    | ContributionKind::SetColorSet
                    | ContributionKind::AddColorSet,
                ..
            }
            // The cost rules and the player rules are collected from the
            // command zone too, and so are the rules about damage and spells.
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::EmitDamageRule { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitRestriction {
                kind: RestrictionKind::SpellCostReduction
                    | RestrictionKind::UnlimitedLandPlays
                    | RestrictionKind::AdditionalLandPlays
                    | RestrictionKind::EachPlayerAdditionalLandPlays
                    | RestrictionKind::MaximumHandSize
                    | RestrictionKind::PlayersPlayWithTopCardsRevealed
                    | RestrictionKind::PlayersSkipUntapSteps
                    | RestrictionKind::CantAttack
                    | RestrictionKind::CantBlockAttackerPowerAtLeast
                    | RestrictionKind::AssignCombatDamageUsingToughness,
                ..
            }
            | Operation::EmitProhibition {
                act: ProhibitedAct::DeclaredAtMost(_)
                    | ProhibitedAct::CastSpell(_)
                    | ProhibitedAct::ReplaceCount
                    | ProhibitedAct::SpendAsAny(..)
                    | ProhibitedAct::UntapInOtherSteps,
                ..
            }
            | Operation::Return
    )
}

/// The events whose collectors read the sources of the command zone: zone
/// changes, casts, the beginning of a step, draws, watched damage, combat
/// damage of the controller's creatures, declarations of attackers,
/// activations and the acts of a player.
fn observed(event: TriggerEventKind, subject: TriggerSubject) -> bool {
    matches!(
        subject,
        TriggerSubject::MatchingDamage(_) | TriggerSubject::ControlledCreatureCombatDamage
    ) || matches!(
        event,
        TriggerEventKind::ZoneChange
            | TriggerEventKind::SpellCast
            | TriggerEventKind::StepOrPhase
            | TriggerEventKind::DrawCard
            | TriggerEventKind::AttackersDeclared
            | TriggerEventKind::AbilityActivated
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

/// "At the beginning of the first upkeep" and "your first upkeep" of a
/// conspiracy, as the upkeep trigger that triggers once. The card is in the
/// command zone when the game starts (rule 315.2) and stays the same object,
/// so the first upkeep that it sees is the first of the game. A permanent
/// comes later and would count from its own entry; "each other player's
/// first upkeep" is one use for each player. Both stay with the event, which
/// has no observer.
pub(super) fn first_upkeep(lowering: &Lowering, ability: &ir::Ability) -> Option<ir::Ability> {
    let conspiracy = lowering.printed_face.as_ref().is_some_and(|face| {
        face.card_types.iter().any(|kind| {
            matches!(
                kind,
                oracle_ir_grammar::model::mtg_types::CardType::Conspiracy
            )
        })
    });
    let ir::Ability::Triggered {
        event: ir::EventSpec::FirstEachGame(upkeep),
        intervening_if,
        limits,
        announcement,
        body,
        resolution_exception: None,
    } = ability
    else {
        return None;
    };
    let ir::EventSpec::Turn {
        point: ir::TurnPoint::UpkeepBegins,
        players: ir::PlayerSet::All | ir::PlayerSet::One(ir::PlayerRef::AbilityController),
    } = upkeep.as_ref()
    else {
        return None;
    };
    let unlimited = limits.total.is_none() && limits.per_turn.is_none();
    (conspiracy && unlimited).then(|| ir::Ability::Triggered {
        event: upkeep.as_ref().clone(),
        intervening_if: intervening_if.clone(),
        limits: ir::TriggerLimits {
            per_turn: None,
            total: Some(1),
        },
        announcement: announcement.clone(),
        body: body.clone(),
        resolution_exception: None,
    })
}
