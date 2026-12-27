//! Owner of the static rules about when players cast spells (rules 101.2,
//! 307.5 and 601.3b). A flash permission is a standing `ChangeSpell` rule.
//! A limit on the time of a cast is an `EmitProhibition`, so it wins over
//! each permission (rule 101.2).

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    NextSpell, Operation, Program, ProgramKind, ProhibitedAct, ProhibitedPlayers, SpellChange,
    SpellFrequency, StandingSpan, StandingSpells, history_predicate,
};

use super::prohibition::{described, prohibited};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};

const TYPE: &str = "PlayerRule";

fn refuse(lowering: &mut Lowering, rule: &ir::PlayerRule, gap: &'static str) -> Refused {
    lowering.refuse(TYPE, rule, NodeCapability::Engine(gap))
}

/// The spells that a flash permission names, and how often it gives it.
fn frequency<'a>(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    spells: &'a ir::ObjectFilter,
) -> Lowered<(&'a ir::ObjectFilter, SpellFrequency)> {
    let ir::ObjectFilter::NthCast {
        ordinal,
        spells: described,
        by,
        scope,
    } = spells
    else {
        return Ok((spells, SpellFrequency::Every));
    };
    // The engine counts the spells that the caster cast this turn.
    let caster_counts = matches!(
        (players, by),
        (
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    );
    let this_turn = match scope {
        ir::CastScope::Turn => true,
        ir::CastScope::Game => false,
    };
    if caster_counts && this_turn && matches!(ordinal, ir::Expr::Constant(1)) {
        Ok((described.as_ref(), SpellFrequency::FirstEachTurn))
    } else {
        Err(refuse(
            lowering,
            rule,
            "no spell timing rule for this ordinal of a spell",
        ))
    }
}

fn flash(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    named: ProhibitedPlayers,
    rule: &ir::PlayerRule,
    spells: &ir::ObjectFilter,
) -> Lowered<Program> {
    let (spells, frequency) = frequency(lowering, players, rule, spells)?;
    let mut scope = Scope::default();
    let (predicate, inputs) = described(lowering, &mut scope, spells, |lowering| {
        refuse(
            lowering,
            rule,
            "no flash permission reads this spell filter",
        )
    })?;
    // A recorded cast keeps fewer facts than the spell that is cast.
    if frequency == SpellFrequency::FirstEachTurn
        && !predicate.as_ref().is_none_or(history_predicate)
    {
        return Err(refuse(
            lowering,
            rule,
            "no spell timing rule reads this filter of a first spell",
        ));
    }
    scope.emitter.push(Operation::ChangeSpell {
        inputs,
        next: Some(NextSpell {
            predicate,
            this_turn: false,
            standing: Some(StandingSpells {
                players: named,
                frequency,
                origin: None,
                span: StandingSpan::Static,
            }),
            origin: None,
        }),
        changes: vec![SpellChange::AsThoughFlash],
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

fn limit(
    lowering: &mut Lowering,
    act: ProhibitedAct,
    rule: &ir::PlayerRule,
    spells: &ir::ObjectFilter,
) -> Lowered<Program> {
    let mut scope = Scope::default();
    let (predicate, inputs) = described(lowering, &mut scope, spells, |lowering| {
        refuse(lowering, rule, "no timed spell rule reads this filter")
    })?;
    scope.emitter.push(Operation::EmitProhibition {
        act,
        predicate,
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    spells: &ir::ObjectFilter,
    timing: &ir::SpellTiming,
) -> Lowered<Program> {
    let Some(named) = prohibited(players) else {
        return Err(refuse(
            lowering,
            rule,
            "no spell timing rule for this set of players",
        ));
    };
    lowering.field("SpellTiming", |lowering| match timing {
        ir::SpellTiming::Flash => flash(lowering, players, named, rule, spells),
        ir::SpellTiming::SorceryOnly => limit(
            lowering,
            ProhibitedAct::CastSpellOutsideSorceryTiming(named),
            rule,
            spells,
        ),
        ir::SpellTiming::OwnTurnOnly => limit(
            lowering,
            ProhibitedAct::CastSpellOutsideOwnTurn(named),
            rule,
            spells,
        ),
    })
}
