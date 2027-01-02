//! Owner of `Operation::GameEffect`: a rule of the game that changes for a
//! time. Each form of the term is one rule. A form lowers to the engine part
//! of that rule, or names the part that the engine lacks.
//!
//! Work: one test of the term.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation};

use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::{continuous, planar_rules, temporary_requirement};

fn refuse(lowering: &mut Lowering, operation: &ir::Operation, gap: &'static str) -> Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &ir::Operand,
    until: &ir::Duration,
) -> Lowered<()> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = effect
    else {
        return Err(refuse(lowering, operation, "game rule that is not a term"));
    };
    if family != "GameEffect" {
        return Err(refuse(lowering, operation, "game rule of another family"));
    }
    let gap = match form.as_str() {
        "DamageCantBePrevented" => {
            return damage_cant_be_prevented(lowering, scope, operation, operands, until);
        }
        "DefendingPlayersChooseCreaturesToDefendAttackersAtRandom" => {
            return random_block_piles(lowering, scope, operation, operands, until);
        }
        "PermanentCantPhaseIn" | "PermanentsCantPhaseIn" => {
            return cant_phase_in(lowering, scope, operation, operands, until);
        }
        "SpellsAndAbilitiesCantTargetPermanents" => {
            return kept_from_opponents(lowering, scope, operation, operands, until);
        }
        "PermanentsTappedByPlayerForManaProduceColorlessInstead" => {
            "no timed replacement of the mana type outside its printed pair"
        }
        "CardsCantEnterTheBattlefieldFromExile" => "no entry prohibition of cards from exile",
        "PlanarDieBlanksRollsAreChaos" => {
            return planar_rules::blank_rolls_are_chaos(
                lowering, scope, operation, operands, until,
            );
        }
        "SchemesCantBeSetInMotion" => "no scheme deck",
        _ => "game rule of this form",
    };
    Err(refuse(lowering, operation, gap))
}

/// "... they can't phase in" for a duration: a rule that a resolving effect
/// keeps on the named permanents, which the continuous effect owner holds
/// (rules 101.2 and 611.2a).
fn cant_phase_in(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    operands: &[ir::Operand],
    until: &ir::Duration,
) -> Lowered<()> {
    let affected = match operands {
        [ir::Operand::Object(object)] => ir::ObjectSet::One(object.clone()),
        [ir::Operand::Objects(objects)] => objects.clone(),
        _ => {
            return Err(refuse(
                lowering,
                operation,
                "phase-in rule over other operands",
            ));
        }
    };
    let affected = ir::EffectSubjects::Objects(affected);
    let changes = [ir::Change::Rule(ir::RuleChange::Prohibit(
        ir::ObjectAction::PhaseIn,
    ))];
    continuous::create(
        lowering,
        scope,
        operation,
        &continuous::Effect {
            source: &ir::ObjectRef::Source,
            affected: &affected,
            changes: &changes,
            duration: until,
            evaluation: &ir::EffectEvaluation::Snapshot,
        },
    )
}

/// "Creatures you control can't be the targets of spells or abilities your
/// opponents control this turn" (rule 101.2). The effect changes a rule and no
/// characteristic, so it also applies to later members (rule 611.2c). It is
/// the targeting rule of a continuous effect, which has its own owner.
fn kept_from_opponents(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    operands: &[ir::Operand],
    until: &ir::Duration,
) -> Lowered<()> {
    let refused = "targeting rule over other operands";
    let [
        ir::Operand::Term {
            family,
            form,
            operands: sources,
        },
        ir::Operand::Objects(affected),
    ] = operands
    else {
        return Err(refuse(lowering, operation, refused));
    };
    let [ir::Operand::Players(players)] = sources.as_slice() else {
        return Err(refuse(lowering, operation, refused));
    };
    if family != "SpellsAndAbilities" || form != "ControlledByAPlayer" {
        return Err(refuse(lowering, operation, refused));
    }
    let rule = ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(affected.clone()),
        changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::BeTargeted(ir::ObjectFilter::ControlledBy(players.clone())),
        ))],
        duration: until.clone(),
        evaluation: ir::EffectEvaluation::LiveObjects,
    };
    temporary_requirement::create(lowering, scope, &rule)
        .unwrap_or_else(|| Err(refuse(lowering, operation, refused)))
}

/// "Damage can't be prevented this turn" (rule 615.12). The action makes one
/// effect that lasts until the cleanup step.
fn damage_cant_be_prevented(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    operands: &[ir::Operand],
    until: &ir::Duration,
) -> Lowered<()> {
    if !operands.is_empty() {
        return Err(refuse(lowering, operation, "unpreventable damage of a set"));
    }
    if !matches!(until, ir::Duration::EndOfTurn) {
        return Err(refuse(
            lowering,
            operation,
            "unpreventable damage for another time than this turn",
        ));
    }
    push(scope, ActionKind::ForbidDamagePreventionThisTurn);
    Ok(())
}

fn random_block_piles(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    operands: &[ir::Operand],
    until: &ir::Duration,
) -> Lowered<()> {
    if !operands.is_empty()
        || !matches!(until, ir::Duration::EndOfTurn)
        || scope.resolution != Resolution::Spell
    {
        return Err(refuse(
            lowering,
            operation,
            "random block piles outside a spell of this turn",
        ));
    }
    push(
        scope,
        ActionKind::CreateRandomPileBlockDeclarationReplacement,
    );
    Ok(())
}

/// An action of the game that the controller of the effect performs.
pub(super) fn push(scope: &mut Scope, kind: ActionKind) {
    let controller = scope.controller();
    scope.emitter.require(Capability::CoreAction(kind));
    scope.emitter.push(Operation::ApplyAction {
        kind,
        inputs: vec![controller],
        continuation_slot: None,
        item_bound: 1,
    });
}
