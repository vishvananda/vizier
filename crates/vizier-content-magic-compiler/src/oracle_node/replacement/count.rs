//! A permanent's replacement of counters about to be put, or of tokens about
//! to be created (rules 614.1a, 616.1, 122.6 and 111.2).
//!
//! The recipient of the counters, or the token that would be created, is the
//! shared object predicate. The change is a number or the tokens of the rule,
//! which the ability defines in the order that the rule reads them.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{RuleOperand, related_predicate_is_supported};
use vizier_rules::{
    CountChange, CountEvent, CountPlayers, CountRule, MAXIMUM_COUNT_RULE_AMOUNT, ObjectPredicate,
    Operation, Program, ProgramKind, ProhibitedAct, Register, ValueType,
};

use super::{Lowered, Lowering, NodeAbility, NodeCapability, modification};
use crate::TokenSpec;
use crate::gather::Gather as _;
use crate::oracle_node::bindings::{Scope, SourceBinding};
use crate::oracle_node::filter::{self, Input, Reads};
use crate::oracle_node::{
    NodeStatic, continuous, frame::NodeBody, group, group::PartRole, target_bound, tokens,
    vocabulary,
};

#[derive(Clone, Copy)]
pub(in crate::oracle_node) enum FirstGuard {
    Always,
    AttachedToCreature,
    YourTurn,
}

/// A first occurrence is counted for the creator, including creations
/// before an attachment became active (rules 111.2, 614.7 and 614.7a).
pub(in crate::oracle_node) fn first_tokens(
    lowering: &mut Lowering,
    first: &ir::ReplacementEvent,
    body: &ir::Program,
    guard: FirstGuard,
) -> Lowered<NodeAbility> {
    if !lowering.battlefield_only()
        || !matches!(
            first,
            ir::ReplacementEvent::Tokens {
                creators: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
                controllers: None,
                each: false,
                effect_only: false,
                tokens: ir::ObjectFilter::Any,
            }
        )
    {
        return Err(lowering.refuse("ReplacementEvent", first, super::gaps::event(first)));
    }
    let change = match guard {
        FirstGuard::YourTurn if optional_creature_copy(body) => CountChange::MayCopyOtherCreature,
        FirstGuard::Always | FirstGuard::AttachedToCreature if optional_host_copy(body) => {
            CountChange::MayCopyAttached {
                creature: matches!(guard, FirstGuard::AttachedToCreature),
            }
        }
        FirstGuard::Always | FirstGuard::AttachedToCreature | FirstGuard::YourTurn => {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("first token creation with a different replacement"),
            ));
        }
    };
    Ok(program(Stated {
        rule: CountRule {
            event: CountEvent::FirstTokens,
            change,
            effect_only: false,
            by: CountPlayers::You,
            players: None,
            permanents: false,
            counter: None,
        },
        scope: Scope::default(),
        inputs: Vec::new(),
        predicate: None,
        tokens: vec![crate::compiler_token_copy::creature_copy_token()],
        number: None,
    }))
}

/// Bind both receipts. The optional action must choose one permanent,
/// and only its result can provide the copiable values of the new tokens.
fn optional_creature_copy(body: &ir::Program) -> bool {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let [
        ir::Instruction::Effect {
            result: payment,
            operation:
                ir::Operation::PayCost {
                    player: PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
        },
        ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let [
        ir::CostPart::PlayerAction {
            player: PlayerRef::AbilityController,
            body: action,
        },
    ] = cost.parts.as_slice()
    else {
        return false;
    };
    let [
        ir::Instruction::Effect {
            result: chosen,
            operation:
                ir::Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
        },
    ] = action.instructions.as_slice()
    else {
        return false;
    };
    if paid.0 != payment.0 || chosen.0 == payment.0 || !constraints.is_empty() {
        return false;
    }
    let Some(Filter::AllOf(filters)) = objects.battlefield_filter() else {
        return false;
    };
    let [Filter::CardType(CardType::Creature), Filter::Not(excluded)] = filters.as_slice() else {
        return false;
    };
    let ([replace], [keep]) = (
        then.instructions.as_slice(),
        otherwise.instructions.as_slice(),
    ) else {
        return false;
    };
    let Some(ir::EventChange::ReplaceTokens { copies: 0, tokens }) = modification(replace) else {
        return false;
    };
    let [token] = tokens.as_slice() else {
        return false;
    };
    matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::Source))
        && matches!(token.amount, ir::Expr::EventAmount)
        && matches!(token.words, ir::TokenWords::CreatingEffect)
        && matches!(&token.recipe, ir::TokenRecipe::Copy {
            object: ObjectRef::Result { result, phase: ir::ObjectPhase::After, index: 0 },
            exceptions,
        } if result.0 == chosen.0 && exceptions.is_empty())
        && matches!(modification(keep),
            Some(ir::EventChange::ReplaceTokens { copies: 1, tokens }) if tokens.is_empty())
}

/// One branch leaves the event unchanged. The other replaces the whole
/// number with ordinary copies, with no changes to their copiable values.
fn optional_host_copy(body: &ir::Program) -> bool {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseAction {
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    options,
                    villainous: false,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let [ir::Operand::Program(replace), ir::Operand::Program(keep)] = options.as_slice() else {
        return false;
    };
    let ([replace], [keep]) = (
        replace.instructions.as_slice(),
        keep.instructions.as_slice(),
    ) else {
        return false;
    };
    let Some(ir::EventChange::ReplaceTokens { copies: 0, tokens }) = modification(replace) else {
        return false;
    };
    let [token] = tokens.as_slice() else {
        return false;
    };
    matches!(token.amount, ir::Expr::EventAmount)
        && matches!(token.words, ir::TokenWords::CreatingEffect)
        && matches!(&token.recipe, ir::TokenRecipe::Copy {
            object: ir::ObjectRef::AttachedTo(source),
            exceptions,
        } if matches!(source.as_ref(), ir::ObjectRef::Source) && exceptions.is_empty())
        && matches!(modification(keep),
            Some(ir::EventChange::ReplaceTokens { copies: 1, tokens }) if tokens.is_empty())
}

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::Mill,
        players: recipients,
    } = event
    {
        return milled(lowering, recipients, body);
    }
    if let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::LoseLife,
        players: recipients,
    } = event
    {
        return life_lost(lowering, recipients, body);
    }
    if let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::GetEnergy,
        players: recipients,
    } = event
    {
        return energy(lowering, recipients, body);
    }
    if let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::Scry,
        players: recipients,
    } = event
    {
        return scried(lowering, recipients, body);
    }
    if let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::Proliferate,
        players: recipients,
    } = event
    {
        return proliferated(lowering, recipients, body);
    }
    if let ir::ReplacementEvent::Caused {
        cause,
        event: caused,
    } = event
    {
        return modular(lowering, event, cause, caused, body);
    }
    let change = match body.instructions.as_slice() {
        [instruction] => modification(instruction),
        _ => None,
    };
    let Some(change) = change else {
        return Err(lowering.field("event", |lowering| {
            lowering.refuse("ReplacementEvent", event, super::gaps::event(event))
        }));
    };
    let rule = lowering.field("event", |lowering| stated(lowering, event, change))?;
    Ok(program(rule))
}

/// "If a modular triggered ability would put one or more +1/+1 counters on a
/// creature you control, that many plus one +1/+1 counters are put on it
/// instead" (rules 614.1a and 702.43a). No other cause has a rule.
fn modular(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    cause: &ir::ObjectFilter,
    caused: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let is_modular = matches!(
        cause,
        ir::ObjectFilter::AllOf(parts) if matches!(
            parts.as_slice(),
            [
                ir::ObjectFilter::OnStack(ir::StackTrait::Triggered),
                ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::Modular)),
            ]
        )
    );
    let change = if let [instruction] = body.instructions.as_slice() {
        modification(instruction)
    } else {
        None
    };
    let (true, Some(change), ir::ReplacementEvent::Counters { .. }) = (is_modular, change, caused)
    else {
        return Err(lowering.field("event", |lowering| {
            lowering.refuse("ReplacementEvent", event, super::gaps::event(event))
        }));
    };
    let mut rule = lowering.field("event", |lowering| stated(lowering, caused, change))?;
    rule.rule.event = CountEvent::ModularCounters;
    if !rule.rule.is_valid() {
        return Err(lowering.field("event", |lowering| {
            lowering.refuse("ReplacementEvent", event, super::gaps::event(event))
        }));
    }
    Ok(program(rule))
}

/// "They mill twice that many cards instead" (rules 614.1a and 701.17a). The
/// body cancels the mill and then mills the changed number.
fn milled(
    lowering: &mut Lowering,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let change = if let [cancel, ir::Instruction::Effect { operation, .. }] =
        body.instructions.as_slice()
        && matches!(modification(cancel), Some(ir::EventChange::Cancel))
        && let ir::Operation::Mill {
            players: ir::PlayerSet::One(ir::PlayerRef::Prior(ir::PriorPlayer::That)),
            amount,
        } = operation
        && let Some(change @ (CountChange::Times(_) | CountChange::Plus(_))) = amount_change(amount)
    {
        change
    } else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no mill replacement but a factor or an added number"),
        ));
    };
    let rule = CountRule {
        event: CountEvent::Mill,
        change,
        effect_only: false,
        by: CountPlayers::Any,
        players: Some(players(lowering, Some(recipients))?),
        permanents: false,
        counter: None,
    };
    Ok(program(Stated {
        rule,
        scope: Scope::default(),
        predicate: None,
        inputs: Vec::new(),
        tokens: Vec::new(),
        number: None,
    }))
}

/// "Scry that many cards plus one instead" and "draw that many cards
/// instead" (rules 614.1a and 701.22a). The body cancels the scry and then
/// scries the changed number or draws the same number.
fn scried(
    lowering: &mut Lowering,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let you =
        |set: &ir::PlayerSet| matches!(set, ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let change = if let [cancel, ir::Instruction::Effect { operation, .. }] =
        body.instructions.as_slice()
        && matches!(modification(cancel), Some(ir::EventChange::Cancel))
        && you(recipients)
    {
        if let ir::Operation::Scry { players, amount } = operation
            && you(players)
        {
            amount_change(amount).filter(|change| matches!(change, CountChange::Plus(_)))
        } else if let ir::Operation::Draw {
            players,
            amount: ir::Expr::EventAmount,
        } = operation
            && you(players)
        {
            Some(CountChange::Instead)
        } else {
            None
        }
    } else {
        None
    };
    let Some(change) = change else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no scry replacement but an added number or that many draws"),
        ));
    };
    let rule = CountRule {
        event: CountEvent::Scry,
        change,
        effect_only: false,
        by: CountPlayers::Any,
        players: Some(players(lowering, Some(recipients))?),
        permanents: false,
        counter: None,
    };
    Ok(program(Stated {
        rule,
        scope: Scope::default(),
        predicate: None,
        inputs: Vec::new(),
        tokens: Vec::new(),
        number: None,
    }))
}

/// "They lose twice that much life instead" (rules 119.3 and 614.1a). The
/// body cancels the loss and then has that player lose the changed number.
fn life_lost(
    lowering: &mut Lowering,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let change = if let [cancel, ir::Instruction::Effect { operation, .. }] =
        body.instructions.as_slice()
        && matches!(modification(cancel), Some(ir::EventChange::Cancel))
        && let ir::Operation::LoseLife {
            players: ir::PlayerSet::One(ir::PlayerRef::EventSubject),
            amount,
        } = operation
        && let Some(change @ CountChange::Times(_)) = amount_change(amount)
    {
        change
    } else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no life loss replacement but a factor"),
        ));
    };
    let rule = CountRule {
        event: CountEvent::LoseLife,
        change,
        effect_only: false,
        by: CountPlayers::Any,
        players: Some(players(lowering, Some(recipients))?),
        permanents: false,
        counter: None,
    };
    Ok(program(Stated {
        rule,
        scope: Scope::default(),
        predicate: None,
        inputs: Vec::new(),
        tokens: Vec::new(),
        number: None,
    }))
}

/// "If you would get {E}, you get twice that many instead" (rules 122.1 and
/// 614.1a). Energy is counters on a player, so this is a rule of counters.
fn energy(
    lowering: &mut Lowering,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let change = if let [cancel, ir::Instruction::Effect { operation, .. }] =
        body.instructions.as_slice()
        && matches!(modification(cancel), Some(ir::EventChange::Cancel))
        && let ir::Operation::Keyword {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            action: ir::KeywordAction::GainEnergy { amount },
        } = operation
        && matches!(
            recipients,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && let Some(change @ (CountChange::Times(_) | CountChange::Plus(_))) = amount_change(amount)
    {
        change
    } else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no energy replacement but a factor or an added number"),
        ));
    };
    let rule = CountRule {
        event: CountEvent::Counters,
        change,
        effect_only: false,
        by: CountPlayers::Any,
        players: Some(players(lowering, Some(recipients))?),
        permanents: false,
        counter: Some(vizier_rules::CounterKind::Energy.runtime_tag()),
    };
    Ok(program(Stated {
        rule,
        scope: Scope::default(),
        predicate: None,
        inputs: Vec::new(),
        tokens: Vec::new(),
        number: None,
    }))
}

/// "If you would proliferate, proliferate twice instead" (rules 614.1a and
/// 701.34a). The body cancels the proliferation and then proliferates again.
fn proliferated(
    lowering: &mut Lowering,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let factor = if let [cancel, ir::Instruction::Effect { operation, .. }] =
        body.instructions.as_slice()
        && matches!(modification(cancel), Some(ir::EventChange::Cancel))
        && let ir::Operation::Keyword {
            action:
                ir::KeywordAction::Proliferate {
                    times: Some(ir::Expr::Constant(times)),
                },
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } = operation
        && matches!(
            recipients,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && let Ok(factor) = u32::try_from(*times)
        && (2..=MAXIMUM_COUNT_RULE_AMOUNT).contains(&factor)
    {
        factor
    } else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no proliferate replacement but a number of times"),
        ));
    };
    let rule = CountRule {
        event: CountEvent::Proliferate,
        change: CountChange::Times(factor),
        effect_only: false,
        by: CountPlayers::Any,
        players: Some(players(lowering, Some(recipients))?),
        permanents: false,
        counter: None,
    };
    Ok(program(Stated {
        rule,
        scope: Scope::default(),
        predicate: None,
        inputs: Vec::new(),
        tokens: Vec::new(),
        number: None,
    }))
}

/// The same rule as a spell or ability creates it for this turn (rules
/// 611.2a and 614.1a).
pub(super) fn this_turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (event, body): (&ir::ReplacementEvent, &ir::Program),
) -> Lowered<()> {
    let ir::Operation::CreateReplacement {
        limit: ir::ReplacementLimit::UntilExpired,
        duration: ir::Duration::EndOfTurn,
        ..
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no count rule but one for this turn"),
        ));
    };
    let NodeAbility::Static(rule) = lower(lowering, event, body)? else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no count rule but a restriction"),
        ));
    };
    continuous::entry_rule_this_turn(
        lowering,
        scope,
        operation,
        &rule.program,
        &ir::Duration::EndOfTurn,
    )
}

/// "Each other creature you control enters with an additional +1/+1 counter
/// on it" (rules 614.1c and 614.12). `None` is another body.
///
/// The source is on the battlefield before the rule applies (rule 614.12),
/// so no entering permanent is the source and "other" leaves out nothing.
pub(super) fn entry(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    body: &ir::Program,
) -> Option<Lowered<NodeAbility>> {
    if let [instruction] = body.instructions.as_slice()
        && let Some(ir::EventChange::AddCounters { kind, amount }) = modification(instruction)
    {
        return Some(entry_rule(lowering, objects, kind, amount));
    }
    if let [instruction] = body.instructions.as_slice()
        && let Some(ir::EventChange::Entry(ir::BattlefieldState::CountersOf {
            object: ir::ObjectRef::Source,
            one_of_each: true,
        })) = modification(instruction)
    {
        return Some(kinds_rule(lowering, objects));
    }
    if let Some(rule) = form::rules(lowering, objects, body) {
        return Some(rule);
    }
    entry_rules_by_property(lowering, objects, body)
}

/// "... if its mana value is 4 or less. Otherwise, ...": one rule for each
/// number, over the objects with that property. `None` is another body.
fn entry_rules_by_property(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    body: &ir::Program,
) -> Option<Lowered<NodeAbility>> {
    let cases = body
        .instructions
        .iter()
        .map(|instruction| {
            let ir::Instruction::If {
                condition:
                    ir::Condition::ObjectMatches {
                        object: ir::ObjectRef::EventSubject,
                        filter,
                    },
                then,
                otherwise,
            } = instruction
            else {
                return None;
            };
            let [change] = then.instructions.as_slice() else {
                return None;
            };
            let ir::EventChange::AddCounters { kind, amount } = modification(change)? else {
                return None;
            };
            otherwise
                .instructions
                .is_empty()
                .then_some((filter, kind, amount))
        })
        .collect::<Option<Vec<_>>>()?;
    if cases.len() < 2 {
        return None;
    }
    let mut parts = Vec::with_capacity(cases.len());
    for (filter, kind, amount) in cases {
        let mut described = if let ir::ObjectFilter::AllOf(parts) = objects {
            parts.clone()
        } else {
            vec![objects.clone()]
        };
        described.push(filter.clone());
        let described = ir::ObjectFilter::AllOf(described);
        match entry_rule(lowering, &described, kind, amount) {
            Ok(rule) => parts.push(group::part(rule, PartRole::Printed)),
            Err(refusal) => return Some(Err(refusal)),
        }
    }
    Some(Ok(group::printed_parts(parts)))
}

#[path = "count_entry_form.rs"]
mod form;

/// "For each kind of counter on this permanent, ... enters with a counter of
/// that kind on it" (rules 122.6 and 614.12).
fn kinds_rule(lowering: &mut Lowering, objects: &ir::ObjectFilter) -> Lowered<NodeAbility> {
    let mut scope = Scope::default();
    let described = lowering.field("event", |lowering| {
        let others = without(objects, |object| matches!(object, ir::ObjectRef::Source));
        described(lowering, &mut scope, &others)
    });
    let (predicate, inputs) = described?;
    Ok(program(Stated {
        rule: CountRule {
            event: CountEvent::Entry,
            change: CountChange::KindsOfSource,
            effect_only: false,
            by: CountPlayers::Any,
            players: None,
            permanents: true,
            counter: None,
        },
        scope,
        predicate,
        inputs,
        tokens: Vec::new(),
        number: None,
    }))
}

/// A one-use rule lasts through the first matching group of entrants.
/// Its contribution captures the player, so the rule can outlive the spell.
pub(super) fn next_entry(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectFilter,
    body: &ir::Program,
) -> Lowered<()> {
    let [instruction] = body.instructions.as_slice() else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("a single change to the next entry"),
        ));
    };
    let Some(ir::EventChange::AddCounters {
        kind,
        amount: amount @ ir::Expr::Constant(_),
    }) = modification(instruction)
    else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("only a fixed addition of counters at the next entry"),
        ));
    };
    let mut stated = stated_entry(lowering, objects, kind, amount)?;
    stated.rule.event = CountEvent::NextEntry;
    let NodeAbility::Static(rule) = program(stated) else {
        unreachable!("count rules are static contributions")
    };
    continuous::entry_rule_this_turn(
        lowering,
        scope,
        operation,
        &rule.program,
        &ir::Duration::EndOfTurn,
    )
}

fn entry_rule(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    kind: &oracle_ir::counter::CounterKind,
    amount: &ir::Expr,
) -> Lowered<NodeAbility> {
    stated_entry(lowering, objects, kind, amount).map(program)
}

fn stated_entry(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    kind: &oracle_ir::counter::CounterKind,
    amount: &ir::Expr,
) -> Lowered<Stated> {
    let change = lowering.field("body", |lowering| entry_number(lowering, amount));
    let counter = lowering.field("body", |lowering| {
        vocabulary::counter_kind(lowering, kind).map(vizier_rules::CounterKind::runtime_tag)
    });
    let mut scope = Scope::default();
    let described = lowering.field("event", |lowering| {
        let others = without(objects, |object| matches!(object, ir::ObjectRef::Source));
        described(lowering, &mut scope, &others)
    });
    let ((change, number), counter, (predicate, inputs)) = (change?, counter?, described?);
    Ok(Stated {
        rule: CountRule {
            event: CountEvent::Entry,
            change,
            effect_only: false,
            by: CountPlayers::Any,
            players: None,
            permanents: true,
            counter: Some(counter),
        },
        scope,
        predicate,
        inputs,
        tokens: Vec::new(),
        number,
    })
}

/// The filter without "other than `object`".
fn without(filter: &ir::ObjectFilter, object: fn(&ir::ObjectRef) -> bool) -> ir::ObjectFilter {
    let excludes = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::Not(inner)
        if matches!(
            inner.as_ref(),
            ir::ObjectFilter::SameObject(excluded) if object(excluded)
        ))
    };
    if let ir::ObjectFilter::AllOf(parts) = filter {
        let mut rest: Vec<ir::ObjectFilter> = parts
            .iter()
            .filter(|part| !excludes(part))
            .cloned()
            .gather();
        return match (rest.len(), rest.pop()) {
            (0, Some(only)) => only,
            (_, Some(last)) => {
                rest.push(last);
                ir::ObjectFilter::AllOf(rest)
            }
            (_, None) => ir::ObjectFilter::Any,
        };
    }
    if excludes(filter) {
        return ir::ObjectFilter::Any;
    }
    filter.clone()
}

/// A fixed number, or the read-only program of the source and its controller
/// that computes the number as the rules are gathered (rule 614.12).
fn entry_number(
    lowering: &mut Lowering,
    amount: &ir::Expr,
) -> Lowered<(CountChange, Option<Program>)> {
    let stated = if let ir::Expr::Constant(value) = amount {
        u32::try_from(*value)
            .ok()
            .filter(|value| (1..=MAXIMUM_COUNT_RULE_AMOUNT).contains(value))
            .map(|value| (CountChange::Plus(value), None))
    } else {
        lowering
            .trial(|lowering| target_bound::counted(lowering, &already_here(amount)))
            .map(|value| {
                let change = CountChange::Computed {
                    register: value.register,
                };
                (change, Some(value.program))
            })
    };
    stated.ok_or_else(|| {
        lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Engine("this number of counters of an entry rule"),
        )
    })
}

/// "For each Angel you already control": the count without "other than the
/// entering permanent". That permanent is not on the battlefield when the
/// number is read, so the words leave out nothing (rule 614.12).
fn already_here(amount: &ir::Expr) -> ir::Expr {
    if let ir::Expr::CountObjects(set) = amount
        && let ir::ObjectSet::Zone {
            scope,
            kind,
            filter,
        } = set.as_ref()
    {
        return ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
            scope: scope.clone(),
            kind: kind.clone(),
            filter: without(filter, |object| {
                matches!(object, ir::ObjectRef::EventSubject)
            }),
        }));
    }
    amount.clone()
}

/// A rule with the parts that its program states.
struct Stated {
    rule: CountRule,
    scope: Scope,
    predicate: Option<ObjectPredicate>,
    inputs: Vec<Register>,
    tokens: Vec<TokenSpec>,
    /// The program that computes the number of the change.
    number: Option<Program>,
}

fn program(stated: Stated) -> NodeAbility {
    let Stated {
        rule,
        mut scope,
        predicate,
        mut inputs,
        tokens,
        number,
    } = stated;
    for operand in rule.operands() {
        inputs.push(scope.emitter.constant(operand));
    }
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::ReplaceCount,
        predicate,
        inputs,
    });
    let program = scope.emitter.finish(ProgramKind::ContinuousContribution);
    // The tokens of the rule are definitions of the ability, which its body
    // binds in order.
    // A rule names tokens or computes a number, never both.
    let computed = number.map(|program| Box::new(NodeBody::from_program(program)));
    let event_body = (!tokens.is_empty()).then(|| {
        let mut body = Scope::default();
        for _ in &tokens {
            body.emitter.parameter(ValueType::Definition);
        }
        Box::new(NodeBody {
            tokens,
            ..NodeBody::from_program(body.emitter.finish(ProgramKind::TriggerResolution))
        })
    });
    let event_body = event_body.or(computed);
    NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body,
    })
}

/// The players that a set names, seen from the controller of the rule.
fn players(lowering: &mut Lowering, set: Option<&ir::PlayerSet>) -> Lowered<CountPlayers> {
    let Some(set) = set else {
        return Ok(CountPlayers::Any);
    };
    if matches!(set, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) {
        return Ok(CountPlayers::You);
    }
    if matches!(
        set,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        return Ok(CountPlayers::Opponents);
    }
    if matches!(set, ir::PlayerSet::All) {
        return Ok(CountPlayers::Any);
    }
    Err(lowering.refuse(
        "PlayerSet",
        set,
        NodeCapability::Engine("a count rule of these players"),
    ))
}

/// The predicate of a filter with the inputs that it reads: subtype words and
/// the controller of the rule.
fn described(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<(Option<ObjectPredicate>, Vec<Register>)> {
    scope.bindings.source = SourceBinding::Available;
    let reads = Reads {
        source: true,
        ..Reads::default()
    };
    let lowered = filter::lower_reading(lowering, scope, reads, filter)?;
    let readable = lowered
        .inputs
        .iter()
        .all(|input| matches!(input, Input::Subtype(_) | Input::Controller | Input::Source));
    if !readable {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("a count rule whose filter reads a computed value"),
        ));
    }
    let operands: Vec<_> = lowered
        .inputs
        .iter()
        .filter_map(|input| match input {
            Input::Subtype(word) => Some(RuleOperand::Word(word.clone())),
            Input::Controller => Some(RuleOperand::You),
            Input::Source => Some(RuleOperand::Source),
            Input::Register(_)
            | Input::ChosenX
            | Input::Counted(_)
            | Input::EventPlayer
            | Input::DefendingPlayer
            | Input::ActivePlayer
            | Input::EventObject(_)
            | Input::ControllerGraveyardSize
            | Input::SourceSuccessor
            | Input::EventAmount
            | Input::EventSuccessor => None,
        })
        .gather();
    let predicate = lowered.predicate;
    if predicate
        .as_ref()
        .is_some_and(|predicate| !related_predicate_is_supported(predicate, &operands))
    {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("a count rule whose filter the rule cannot test"),
        ));
    }
    let inputs = filter::registers(lowering, scope, lowered.inputs)?;
    Ok((predicate, inputs))
}

/// The permanents that a filter of recipients describes: the filter itself,
/// or the filter of the battlefield set that it names.
fn permanent_filter(filter: &ir::ObjectFilter) -> &ir::ObjectFilter {
    if let ir::ObjectFilter::InSet(set) = filter
        && let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent | ir::ObjectKind::Any,
            filter,
        } = set.as_ref()
    {
        return filter;
    }
    filter
}

fn stated(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    change: &ir::EventChange,
) -> Lowered<Stated> {
    let mut scope = Scope::default();
    if let ir::ReplacementEvent::Counters {
        kind,
        objects,
        players: recipients,
        by,
        effect_only,
    } = event
    {
        let change = number_change(change).ok_or_else(|| {
            lowering.refuse(
                "EventChange",
                change,
                NodeCapability::Engine("this change of a number of counters"),
            )
        })?;
        let counter = kind
            .as_ref()
            .map(|kind| vocabulary::counter_kind(lowering, kind))
            .transpose()?
            .map(vizier_rules::CounterKind::runtime_tag);
        let permanents = !matches!(
            objects,
            ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Any)
        );
        let (predicate, inputs) = if permanents {
            described(lowering, &mut scope, permanent_filter(objects))?
        } else {
            (None, Vec::new())
        };
        let by = players(lowering, by.as_ref())?;
        let recipients = recipients
            .as_ref()
            .map(|set| players(lowering, Some(set)))
            .transpose()?;
        let rule = CountRule {
            event: CountEvent::Counters,
            change,
            effect_only: *effect_only,
            by,
            players: recipients,
            permanents,
            counter,
        };
        return Ok(Stated {
            rule,
            scope,
            predicate,
            inputs,
            tokens: Vec::new(),
            number: None,
        });
    }
    if let ir::ReplacementEvent::Tokens {
        tokens: filter,
        controllers,
        creators,
        effect_only,
        each,
    } = event
    {
        let (change, specs) = token_change(lowering, change, *each)?;
        let (predicate, inputs) = described(lowering, &mut scope, filter)?;
        // The engine creates each token under the player who creates it.
        let by = players(lowering, controllers.as_ref().or(creators.as_ref()))?;
        let rule = CountRule {
            event: CountEvent::Tokens,
            change,
            effect_only: *effect_only,
            by,
            players: None,
            permanents: false,
            counter: None,
        };
        return Ok(Stated {
            rule,
            scope,
            predicate,
            inputs,
            tokens: specs,
            number: None,
        });
    }
    Err(lowering.refuse("ReplacementEvent", event, super::gaps::event(event)))
}

/// The number that stands beside the amount of the event.
fn beside(left: &ir::Expr, right: &ir::Expr) -> Option<u32> {
    let other = if matches!(left, ir::Expr::EventAmount) {
        right
    } else if matches!(right, ir::Expr::EventAmount) {
        left
    } else {
        return None;
    };
    if let ir::Expr::Constant(value) = other {
        u32::try_from(*value)
            .ok()
            .filter(|value| (1..=MAXIMUM_COUNT_RULE_AMOUNT).contains(value))
    } else {
        None
    }
}

fn number_change(change: &ir::EventChange) -> Option<CountChange> {
    let ir::EventChange::SetAmount(amount) = change else {
        return None;
    };
    amount_change(amount)
}

/// The change that `amount` states of the number of the event.
fn amount_change(amount: &ir::Expr) -> Option<CountChange> {
    if let ir::Expr::Multiply(left, right) = amount {
        return beside(left, right)
            .filter(|factor| *factor > 1)
            .map(CountChange::Times);
    }
    if let ir::Expr::Add(left, right) = amount {
        return beside(left, right).map(CountChange::Plus);
    }
    if let ir::Expr::Divide {
        numerator,
        denominator,
        rounding: ir::Rounding::Down,
    } = amount
        && matches!(numerator.as_ref(), ir::Expr::EventAmount)
        && matches!(denominator.as_ref(), ir::Expr::Constant(2))
    {
        return Some(CountChange::Half);
    }
    None
}

/// The change of a token creation and the tokens that it names. A replacement
/// keeps a number of copies of each token and adds the tokens that it lists.
fn token_change(
    lowering: &mut Lowering,
    change: &ir::EventChange,
    each: bool,
) -> Lowered<(CountChange, Vec<TokenSpec>)> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "EventChange",
            change,
            NodeCapability::Engine("this change of a token creation"),
        )
    };
    let ir::EventChange::ReplaceTokens { copies, tokens } = change else {
        return match number_change(change) {
            Some(change @ CountChange::Times(_)) => Ok((change, Vec::new())),
            _ => Err(refuse(lowering)),
        };
    };
    if tokens.is_empty() {
        return if *copies > 1 && *copies <= MAXIMUM_COUNT_RULE_AMOUNT {
            Ok((CountChange::Times(*copies), Vec::new()))
        } else {
            Err(refuse(lowering))
        };
    }
    let as_many = tokens
        .iter()
        .all(|token| matches!(token.amount, ir::Expr::EventAmount));
    let one = tokens
        .iter()
        .all(|token| matches!(token.amount, ir::Expr::Constant(1)));
    let kind = if each && *copies == 0 && one {
        CountChange::Each
    } else if !each && tokens.len() == 1 && *copies == 1 && as_many {
        CountChange::Also
    } else if !each && tokens.len() == 1 && *copies == 1 && one {
        CountChange::AlsoFixed(1)
    } else if !each && tokens.len() == 1 && *copies == 0 && as_many {
        CountChange::Instead
    } else {
        return Err(refuse(lowering));
    };
    let specs = tokens
        .iter()
        .map(|token| {
            lowering.field("tokens", |lowering| {
                tokens::recipe(lowering, &token.words, &token.recipe)
            })
        })
        .collect::<Lowered<Vec<_>>>()?;
    Ok((kind, specs))
}

#[cfg(test)]
mod first_creation_tests {
    use super::{ir, optional_creature_copy};
    use serde_json::{Value, json};

    #[test]
    fn creature_copy_binds_both_receipts_and_rejects_other_filters() {
        let you = json!({"kind": "AbilityController"});
        let choose = json!({"kind": "ChooseObjects", "args": {
            "player": you, "constraints": [],
            "count": {"AsManyAsCan": {"kind": "Constant", "args": 1}},
            "objects": {"kind": "Zone", "args": {
                "scope": {"Shared": "Battlefield"}, "kind": "Permanent",
                "filter": {"kind": "AllOf", "args": [
                    {"kind": "CardType", "args": "Creature"},
                    {"kind": "Not", "args": {"kind": "SameObject", "args": {"kind": "Source"}}}
                ]}
            }}
        }});
        let program = |result: u32, operation: Value| {
            json!({"instructions": [
                {"kind": "Effect", "args": {"result": result, "operation": operation}}
            ]})
        };
        let change = |copies: u32, tokens: Value| {
            json!({"kind": "ModifyEvent", "args": {
                "change": {"ReplaceTokens": {"copies": copies, "tokens": tokens}}
            }})
        };
        let token = json!({
            "amount": {"kind": "EventAmount"}, "words": "CreatingEffect",
            "recipe": {"Copy": {"exceptions": [], "object": {"kind": "Result",
                "args": {"result": 17, "index": 0, "phase": "After"}
            }}}
        });
        let accepts = |operation: Value, paid: u32, recipe: Value| {
            let pay = json!({"kind": "PayCost", "args": {
                "optional": true, "player": you, "cost": {"parts": [
                    {"PlayerAction": {"player": you, "body": program(17, operation)}}
                ]}
            }});
            let body: ir::Program = serde_json::from_value(json!({"instructions": [
                {"kind": "Effect", "args": {"result": 18, "operation": pay}},
                {"kind": "If", "args": {
                    "condition": {"kind": "PaymentChosen", "args": paid},
                    "then": program(19, change(0, json!([recipe]))),
                    "otherwise": program(20, change(1, json!([])))
                }}
            ]}))
            .unwrap();
            optional_creature_copy(&body)
        };
        assert!(accepts(choose.clone(), 18, token.clone()));
        assert!(!accepts(choose.clone(), 17, token.clone()));
        let mut wrong = token.clone();
        wrong["recipe"]["Copy"]["object"]["args"]["result"] = 18.into();
        assert!(!accepts(choose.clone(), 18, wrong));
        let mut unrestricted = choose;
        unrestricted["args"]["objects"]["args"]["filter"] =
            json!({"kind": "CardType", "args": "Creature"});
        assert!(!accepts(unrestricted, 18, token));
    }
}
