//! A resolving spell or ability that changes each described spell for a time:
//! "spells you cast this turn cost {1} less to cast" or "creature spells you
//! cast this turn can't be countered" (rules 601.2f, 611.2a and 611.2c). The
//! record is the one of a next spell, with a rule about each spell in the
//! place of the single use.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    NextSpell, Operation, ProhibitedPlayers, Register, SpellAbility, SpellChange, SpellFrequency,
    StandingSpan, StandingSpells,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::continuous::Effect;
use super::{next_spell, players, rule_change, values};

/// `None` is another effect.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
) -> Option<Lowered<()>> {
    let [change] = effect.changes else {
        return None;
    };
    let ir::Change::PlayerRule(rule) = change else {
        return None;
    };
    if let ir::PlayerRule::SpellCost { spells, modifier } = rule {
        return Some(cost_rule(lowering, scope, effect, change, spells, modifier));
    }
    // "Spells you control can't be countered": a copy is one of them.
    if let ir::PlayerRule::SpellsHaveAbilities {
        spells: ir::ObjectFilter::Any,
        from: None,
        nth_each_turn: None,
        abilities,
    } = rule
        && let ir::Operand::List(abilities) = &**abilities
        && let [
            ir::Operand::Term {
                family,
                form,
                operands,
            },
        ] = abilities.as_slice()
        && family == "SpellEffect"
    {
        let prohibition = match (form.as_str(), operands.as_slice()) {
            ("CantBeCountered", []) => SpellChange::CantBeCountered,
            ("CantBeCounteredBySpells", [ir::Operand::Filter(filter)]) => {
                let colors = rule_change::targeting::spell_colors(filter)?;
                SpellChange::CantBeCounteredBySpells { colors }
            }
            _ => return None,
        };
        return Some(uncounterable_rule(
            lowering,
            scope,
            effect,
            change,
            prohibition,
        ));
    }
    None
}

/// The span that the duration of a resolving rule gives.
fn span_of(duration: &ir::Duration) -> Option<StandingSpan> {
    if matches!(duration, ir::Duration::EndOfTurn) {
        Some(StandingSpan::ThisTurn)
    } else {
        matches!(
            duration,
            ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController)
        )
        .then_some(StandingSpan::UntilYourNextTurn)
    }
}

fn uncounterable_rule(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
    change: &ir::Change,
    prohibition: SpellChange,
) -> Lowered<()> {
    if !resolving(scope)
        || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        || !matches!(
            effect.affected,
            ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    {
        return Err(refuse(lowering, change, "spell rule of a resolution"));
    }
    let Some(span) = span_of(effect.duration) else {
        return Err(refuse(lowering, change, "duration of a spell rule"));
    };
    let player = scope.controller();
    let (predicate, words) = lowering.field("spells", |lowering| {
        next_spell::described(lowering, scope, &ir::ObjectFilter::Any)
    })?;
    let mut inputs = vec![player];
    inputs.extend(words);
    scope.emitter.push(Operation::ChangeSpell {
        inputs,
        next: Some(NextSpell {
            predicate,
            this_turn: false,
            standing: Some(StandingSpells {
                players: ProhibitedPlayers::Controller,
                frequency: SpellFrequency::EveryControlled,
                origin: None,
                span,
            }),
            origin: None,
        }),
        changes: vec![prohibition],
    });
    Ok(())
}

fn refuse(lowering: &mut Lowering, change: &ir::Change, gap: &'static str) -> Refused {
    lowering.refuse("PlayerRule", change, NodeCapability::Engine(gap))
}

fn cost_rule(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
    change: &ir::Change,
    spells: &ir::ObjectFilter,
    modifier: &ir::SpellCostModifier,
) -> Lowered<()> {
    // The record names its operation in a program of the ability.
    if !resolving(scope) || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects) {
        return Err(refuse(
            lowering,
            change,
            "spell cost rule outside a resolution",
        ));
    }
    let Some(span) = span_of(effect.duration) else {
        return Err(refuse(lowering, change, "duration of a spell cost rule"));
    };
    // A counted reduction of generic mana is read as the effect is created
    // (rule 608.2h).
    let counted = if let ir::SpellCostModifier::Reduce { reductions, .. } = modifier
        && let [
            ir::ManaReduction {
                color: None,
                amount,
            },
        ] = reductions.as_slice()
        && !matches!(amount, ir::Expr::Constant(_))
    {
        Some(amount)
    } else {
        None
    };
    let Some(change_made) = next_spell::generic_cost(modifier)
        .or_else(|| counted.map(|_| SpellChange::ReduceGenericRead))
    else {
        return Err(refuse(
            lowering,
            change,
            "amount of a timed spell cost rule",
        ));
    };
    let ir::EffectSubjects::Players(affected) = effect.affected else {
        return Err(refuse(lowering, change, "players of a spell cost rule"));
    };
    let (player, named) = if let ir::PlayerSet::One(player) = affected {
        let player = lowering.field("affected", |lowering| {
            players::lower_player(lowering, scope, player)
        })?;
        (player, ProhibitedPlayers::Controller)
    } else if matches!(affected, ir::PlayerSet::All) {
        (scope.controller(), ProhibitedPlayers::EachPlayer)
    } else if matches!(
        affected,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        (scope.controller(), ProhibitedPlayers::Opponents)
    } else {
        return Err(refuse(lowering, change, "players of a spell cost rule"));
    };
    let (spells, origin) =
        rule_change::split_origin(affected, spells, None).unwrap_or_else(|| (spells.clone(), None));
    let (predicate, words) = lowering.field("spells", |lowering| {
        next_spell::described(lowering, scope, &spells)
    })?;
    let read: Option<Register> = counted
        .map(|amount| {
            lowering.field("amount", |lowering| {
                values::lower_int(lowering, scope, amount)
            })
        })
        .transpose()?;
    let mut inputs = vec![player];
    inputs.extend(words);
    inputs.extend(read);
    scope.emitter.push(Operation::ChangeSpell {
        inputs,
        next: Some(NextSpell {
            predicate,
            this_turn: false,
            standing: Some(StandingSpells {
                players: named,
                frequency: SpellFrequency::Every,
                origin,
                span,
            }),
            origin: None,
        }),
        changes: vec![change_made],
    });
    Ok(())
}

/// "... spells you cast this turn ..." as an effect on each such spell. `None`
/// is another subject or another effect.
pub(super) fn each_spell(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
    until: Option<&ir::Duration>,
) -> Option<Lowered<()>> {
    let ir::EffectSubject::EachSpell(spells) = subject else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
    else {
        return None;
    };
    if family != "SpellEffect" {
        return None;
    }
    // Each cast of such a spell has the trigger (rules 702.40b and 702.85c).
    let trigger = match (form.as_str(), operands.as_slice()) {
        ("Cascade", []) => Some((SpellAbility::Cascade, ir::Mechanic::Cascade)),
        ("Storm", []) => Some((SpellAbility::Storm, ir::Mechanic::Storm)),
        _ => None,
    };
    let (change, amount) = match (form.as_str(), operands.as_slice()) {
        ("Cascade" | "Storm", []) => (SpellChange::GrantAbility(trigger.as_ref()?.0.clone()), None),
        ("CantBeCountered", []) => (SpellChange::CantBeCountered, None),
        ("DecreaseManaCost", [reduction]) => (generic_reduction(reduction)?, None),
        ("DecreaseManaCostX", [ir::Operand::List(symbols), ir::Operand::Number(amount)])
            if matches!(symbols.as_slice(), [ir::Operand::Vocabulary { family, form }]
                if family == "CostReductionSymbolX" && form == "CostReduceX") =>
        {
            (SpellChange::ReduceGenericRead, Some(amount))
        }
        _ => return None,
    };
    let span = if matches!(until, Some(ir::Duration::EndOfTurn)) {
        StandingSpan::ThisTurn
    } else if matches!(
        until,
        Some(ir::Duration::UntilNextTurn(
            ir::PlayerRef::AbilityController
        ))
    ) {
        StandingSpan::UntilYourNextTurn
    } else {
        return Some(Err(refuse_effect(
            lowering,
            operation,
            "duration of a spell rule",
        )));
    };
    let players = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let read = rule_change::cast_by_controller(spells)
        .and_then(|spells| rule_change::split_origin(&players, &spells, None))
        .map(|(spells, origin)| (spells, origin, SpellFrequency::Every))
        .or_else(|| {
            // "Spells you control can't be countered" names a copy too.
            (change == SpellChange::CantBeCountered)
                .then(|| controlled_by_controller(scope, spells))
                .flatten()
                .map(|spells| (spells, None, SpellFrequency::EveryControlled))
        });
    // A spell that its controller did not cast, such as a copy, is not one
    // whose cost this record reads.
    let Some((spells, origin, frequency)) = read else {
        return Some(Err(refuse_effect(
            lowering,
            operation,
            "spell rule over spells that another player can cast",
        )));
    };
    if let Some((_, mechanic)) = trigger {
        let granted = ir::Ability::Mechanic {
            mechanic,
            cost: None,
            amount: None,
            filter: None,
        };
        if let Err(refused) = next_spell::link_trigger(lowering, scope, &granted, mechanic) {
            return Some(Err(refused));
        }
    }
    Some(state_rule(
        lowering,
        scope,
        operation,
        &spells,
        (change, amount),
        StandingSpells {
            players: ProhibitedPlayers::Controller,
            frequency,
            origin,
            span,
        },
    ))
}

/// The description of "spells you control" without the words that name their
/// controller. `None` is another set. "Other spells" leaves out only the
/// resolving spell, which is gone when the rule is read.
fn controlled_by_controller(scope: &Scope, filter: &ir::ObjectFilter) -> Option<ir::ObjectFilter> {
    let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut rest = Vec::with_capacity(parts.len());
    let mut controlled = false;
    for part in parts {
        if matches!(
            part,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) {
            controlled = true;
        } else if !(scope.resolution == Resolution::Spell
            && matches!(part, ir::ObjectFilter::Not(inner)
                if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source))))
        {
            rest.push(part.clone());
        }
    }
    controlled.then(|| {
        if rest.len() > 1 {
            ir::ObjectFilter::AllOf(rest)
        } else {
            rest.pop().unwrap_or(ir::ObjectFilter::Any)
        }
    })
}

/// A constant reduction of generic mana.
fn generic_reduction(reduction: &ir::Operand) -> Option<SpellChange> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = reduction
    else {
        return None;
    };
    let [ir::Operand::Integer(amount)] = operands.as_slice() else {
        return None;
    };
    (family == "CostReductionSymbol" && form == "CostReduceGeneric")
        .then(|| u32::try_from(*amount).ok())
        .flatten()
        .filter(|amount| *amount > 0)
        .map(SpellChange::ReduceGeneric)
}

fn refuse_effect(lowering: &mut Lowering, operation: &ir::Operation, gap: &'static str) -> Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
}

fn state_rule(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    spells: &ir::ObjectFilter,
    (change, amount): (SpellChange, Option<&ir::Expr>),
    standing: StandingSpells,
) -> Lowered<()> {
    if !resolving(scope) {
        return Err(refuse_effect(
            lowering,
            operation,
            "spell change outside a resolution",
        ));
    }
    let player = lowering.field("player", |lowering| {
        players::lower_player(lowering, scope, &ir::PlayerRef::AbilityController)
    })?;
    let (predicate, words) = lowering.field("spells", |lowering| {
        next_spell::described(lowering, scope, spells)
    })?;
    // The number is read as the effect is created (rule 608.2h).
    let amount: Option<Register> = amount
        .map(|amount| {
            lowering.field("amount", |lowering| {
                values::lower_int(lowering, scope, amount)
            })
        })
        .transpose()?;
    let mut inputs = vec![player];
    inputs.extend(words);
    inputs.extend(amount);
    scope.emitter.push(Operation::ChangeSpell {
        inputs,
        next: Some(NextSpell {
            predicate,
            this_turn: false,
            standing: Some(standing),
            origin: None,
        }),
        changes: vec![change],
    });
    Ok(())
}

/// Whether the program is one that resolves, where the record can name its
/// operation.
fn resolving(scope: &Scope) -> bool {
    matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.spell_mode
        || scope.triggered_mode
}
