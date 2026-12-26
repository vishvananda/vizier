//! Created damage effects that change the amount or the recipient, both sides
//! of prevented damage and the counters of a static damage rule (rules 614.1a,
//! 614.9 and 615).

use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_content_magic::{CounterKind, StaticRestriction};
use vizier_rules::{
    ActionKind, DamageChange, DamageCounterCount, DamageCounters, DamageSideForm, Operation,
    PreventedDamage, Program, ProgramKind, ProtectedPlayers, Register, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::context::Lowering;
use super::tests::probe_source;
use crate::gather::Gather as _;

/// The actions that the damage effect lowers to, or `None` when it is
/// refused. Target slot 3 is bound.
fn lowered(json: Value) -> Option<Vec<ActionKind>> {
    let operation: ir::Operation = serde_json::from_value(json).expect("operation");
    let ir::Operation::CreateReplacement {
        event,
        limit,
        duration,
        body,
    } = &operation
    else {
        panic!("replacement")
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        extent: Extent::Whole,
        final_step: true,
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(3, 0, target, true);
    super::replacement::create(
        &mut Lowering::default(),
        &mut scope,
        &operation,
        event,
        limit,
        duration,
        body,
    )
    .ok()?;
    let program = scope.emitter.finish(ProgramKind::Resolution);
    Some(
        program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ApplyAction { kind, .. } = operation {
                    Some(*kind)
                } else {
                    None
                }
            })
            .collect(),
    )
}

/// Each created damage effect of a program, in order: the constant integer of
/// each input (`None` for another input) and the input registers.
pub(super) fn damage_effects(program: &Program) -> Vec<(Vec<Option<i64>>, Vec<Register>)> {
    fn visit<'a>(operations: &'a [Operation], found: &mut Vec<&'a Operation>) {
        for operation in operations {
            found.push(operation);
            for block in vizier_rules::register_flow::blocks(operation) {
                visit(block, found);
            }
        }
    }
    let mut operations = Vec::new();
    visit(&program.operations, &mut operations);
    let constant = |register: Register| {
        operations.iter().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && *out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::CreateDamageEffect,
                inputs,
                ..
            } = operation
            {
                let values = inputs.iter().map(|input| constant(*input)).gather();
                Some((values, inputs.clone()))
            } else {
                None
            }
        })
        .gather()
}

/// One effect protects only its controller, from the damage of `source`.
pub(super) fn assert_protects_controller_from(program: &Program, source: Register) {
    let effects = damage_effects(program);
    let [(values, inputs)] = effects.as_slice() else {
        panic!("{program:?}");
    };
    assert_eq!(
        [values[3], values[8], values[9], values[10]],
        [
            Some(ProtectedPlayers::Controller.tag()),
            Some(DamageSideForm::Bound.tag()),
            Some(DamageSideForm::Any.tag()),
            Some(DamageSideForm::Any.tag())
        ]
    );
    assert_eq!(inputs[11..], [source]);
}

/// One effect prevents all damage to `object`, and one the combat damage that
/// it deals.
pub(super) fn assert_to_and_by(program: &Program, object: Register) {
    let effects = damage_effects(program);
    let [(to, to_inputs), (by, by_inputs)] = effects.as_slice() else {
        panic!("{program:?}");
    };
    let any = Some(DamageSideForm::Any.tag());
    let bound = Some(DamageSideForm::Bound.tag());
    assert_eq!(
        [to[0], to[8], to[9], to[10]],
        [Some(PreventedDamage::All.tag()), any, bound, any]
    );
    assert_eq!(to_inputs[11..], [object]);
    assert_eq!(
        [by[0], by[8], by[9], by[10]],
        [Some(PreventedDamage::Combat.tag()), bound, any, any]
    );
    assert_eq!(by_inputs[11..], [object]);
}

fn damage(sources: &Value, source_kind: &str, recipients: &Value) -> Value {
    json!({"Damage":{"grouping":"SourceRecipient","kind":"Any",
        "recipients":recipients,"source_kind":source_kind,"sources":sources,
        "subject":"Recipient"}})
}

fn creation(event: &Value, limit: &Value, change: &Value) -> Value {
    json!({"kind":"CreateReplacement","args":{
        "event":event,"limit":limit,"duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{"result":8,
            "operation":{"kind":"ModifyEvent","args":{"change":change}}}}]}
    }})
}

fn creatures() -> Value {
    json!({"kind":"CardType","args":"Creature"})
}

fn target_creature() -> Value {
    json!({"Objects":{"kind":"SameObject",
        "args":{"kind":"Target","args":{"slot":3,"index":0}}}})
}

fn double() -> Value {
    json!({"SetAmount":{"kind":"Multiply","args":[
        {"kind":"EventAmount"},{"kind":"Constant","args":2}]}})
}

fn redirect_to_target() -> Value {
    json!({"RedirectDamage":{"amount":"All",
        "recipients":{"kind":"Target","args":{"slot":3,"index":0}}}})
}

fn one_effect() -> Vec<ActionKind> {
    vec![ActionKind::CreateDamageEffect]
}

#[test]
fn described_sources_and_recipients_are_one_effect() {
    let both = damage(&creatures(), "Permanent", &json!({"Objects":creatures()}));
    let prevent = json!({"PreventDamage":"All"});
    let base = creation(&both, &json!("UntilExpired"), &prevent);
    assert_eq!(lowered(base.clone()), Some(one_effect()));
    // A next occurrence names one source or the damage of one recipient.
    let mut next = base.clone();
    next["args"]["limit"] = json!("NextOccurrence");
    assert_eq!(lowered(next), None);
    // A first damage each turn has no stored form.
    let mut first = base;
    first["args"]["limit"] = json!({"FirstDamageEachTurn":{"kind":"Constant","args":3}});
    assert_eq!(lowered(first), None);
}

#[test]
fn an_amount_change_has_no_amount_to_spend_and_no_rider() {
    let any = damage(&json!({"kind":"Any"}), "Any", &json!("Any"));
    let base = creation(&any, &json!("UntilExpired"), &double());
    assert_eq!(lowered(base.clone()), Some(one_effect()));
    let mut shared = base.clone();
    shared["args"]["limit"] = json!({"TotalDamage":{"kind":"Constant","args":3}});
    assert_eq!(lowered(shared), None);
    let mut followed = base.clone();
    let instructions = followed["args"]["body"]["instructions"]
        .as_array_mut()
        .expect("instructions");
    instructions.push(json!({"kind":"Effect","args":{"result":9,
        "operation":{"kind":"GainLife","args":{
            "players":{"kind":"One","args":{"kind":"AbilityController"}},
            "amount":{"kind":"Constant","args":1}}}}}));
    assert_eq!(lowered(followed), None);
    // The effect can also set the amount to a fixed number.
    let mut fixed = base;
    fixed["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"] =
        json!({"SetAmount":{"kind":"Constant","args":1}});
    assert_eq!(lowered(fixed), Some(one_effect()));
}

#[test]
fn redirection_takes_a_shared_amount_or_the_next_damage() {
    let event = damage(&json!({"kind":"Any"}), "Any", &target_creature());
    let redirect = redirect_to_target();
    for limit in [
        json!("UntilExpired"),
        json!("NextOccurrence"),
        json!({"TotalDamage":{"kind":"Constant","args":1}}),
    ] {
        assert_eq!(
            lowered(creation(&event, &limit, &redirect)),
            Some(one_effect()),
            "{limit}"
        );
    }
    let mut partial = creation(&event, &json!("UntilExpired"), &redirect);
    partial["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["RedirectDamage"]
        ["amount"] = json!({"UpTo":{"kind":"Constant","args":1}});
    assert_eq!(lowered(partial), None);
    let chosen = creation(
        &event,
        &json!("UntilExpired"),
        &json!({"RedirectDamage":{"amount":"All","recipients":{"kind":"Chosen"}}}),
    );
    assert_eq!(lowered(chosen), None);
}

#[test]
fn prevention_of_damage_to_and_by_one_creature_is_two_effects() {
    let to = damage(&json!({"kind":"Any"}), "Any", &target_creature());
    let by = damage(
        &json!({"kind":"SameObject","args":{"kind":"Target","args":{"slot":3,"index":0}}}),
        "Permanent",
        &json!("Any"),
    );
    let either = json!({"Either":[to, by]});
    let prevent = json!({"PreventDamage":"All"});
    let base = creation(&either, &json!("UntilExpired"), &prevent);
    assert_eq!(
        lowered(base),
        Some(vec![
            ActionKind::CreateDamageEffect,
            ActionKind::CreateDamageEffect
        ])
    );
    // Two effects would each double the damage that both events describe.
    assert_eq!(
        lowered(creation(&either, &json!("UntilExpired"), &double())),
        None
    );
}

/// The change and the counters of the one damage rule of a creature with this
/// text, or `None` when the card does not compile to one.
fn counter_rule(text: &str) -> Option<(DamageChange, Option<DamageCounters>)> {
    let mut source = probe_source("Creature — Hydra", text);
    source.power = Some("2".to_owned());
    source.toughness = Some("2".to_owned());
    let compiler = crate::OracleGrammarCompiler::shared().expect("compiler");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let (_, card) = compiler.compile_with_path(&source, &ruleset);
    card.ok()?.abilities.iter().find_map(|ability| {
        match crate::decode_static_restriction(&ability.program) {
            Ok(StaticRestriction::DamageRule(rule)) => Some((rule.change, rule.counters)),
            Ok(_) | Err(_) => None,
        }
    })
}

fn plus_one(remove: bool, count: DamageCounterCount) -> DamageCounters {
    DamageCounters {
        kind: CounterKind::PlusOnePlusOne.runtime_tag(),
        remove,
        count,
    }
}

#[test]
fn counters_of_the_source_change_with_the_replaced_damage() {
    assert_eq!(
        counter_rule(
            "If damage would be dealt to this creature, prevent that damage. \
             Remove a +1/+1 counter from this creature."
        ),
        Some((
            DamageChange::PreventAll,
            Some(plus_one(true, DamageCounterCount::Once(1)))
        ))
    );
    assert_eq!(
        counter_rule(
            "If damage would be dealt to this creature, \
             put that many +1/+1 counters on it instead."
        ),
        Some((
            DamageChange::Cancel,
            Some(plus_one(false, DamageCounterCount::Damage))
        ))
    );
    assert_eq!(
        counter_rule(
            "If a creature would deal combat damage to this creature, prevent that damage \
             and put a +1/+1 counter on this creature."
        ),
        Some((
            DamageChange::PreventAll,
            Some(plus_one(false, DamageCounterCount::EachSource(1)))
        ))
    );
    // "A source" makes the damage of each source an event of its own.
    assert_eq!(
        counter_rule(
            "If a source would deal damage to you, prevent that damage and put a +1/+1 \
             counter on this creature."
        ),
        Some((
            DamageChange::PreventAll,
            Some(plus_one(false, DamageCounterCount::EachSource(1)))
        ))
    );
    // Damage that cannot be prevented puts no counter, so a body counts what
    // the effect prevented (rule 615.12).
    assert_eq!(
        counter_rule(
            "If damage would be dealt to this creature, prevent that damage. Put a +1/+1 \
             counter on this creature for each 1 damage prevented this way."
        ),
        Some((DamageChange::PreventAllForBody, None))
    );
}

/// "Damage that would be dealt to white creatures" is one effect whose set of
/// recipients is read again when damage would be dealt (rules 609.7b and
/// 615.1).
#[test]
fn prevention_for_described_recipients_stores_their_predicate() {
    use vizier_rules::ObjectPredicate;
    let text = "Prevent all damage that would be dealt to white creatures this turn.";
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&probe_source("Instant", text), &ruleset)
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let program = &card.abilities[0].program;
    let effects = damage_effects(program);
    let [(values, _)] = effects.as_slice() else {
        panic!("{program:?}");
    };
    // The sources, the recipients and the destination of the effect.
    assert_eq!(
        values[8..11],
        [
            Some(DamageSideForm::Any.tag()),
            Some(DamageSideForm::Described.tag()),
            Some(DamageSideForm::Any.tag())
        ]
    );
    let predicates: Vec<_> = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::SelectMatching { predicate, .. } = operation {
                Some(predicate)
            } else {
                None
            }
        })
        .gather();
    let [ObjectPredicate::All(members)] = predicates.as_slice() else {
        panic!("{program:?}");
    };
    // White, as a color bit.
    assert_eq!(members.len(), 2, "{members:?}");
    assert!(members.contains(&ObjectPredicate::Colors(1)), "{members:?}");
    assert!(
        members.contains(&ObjectPredicate::CardTypes(
            crate::PermanentType::Creature.runtime_bit()
        )),
        "{members:?}"
    );
}

/// The destination is the controller of the targeted spell, which deals the
/// damage (CR 614.9).
#[test]
fn a_spell_that_deals_damage_to_its_controller_is_bound() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let grammar = crate::OracleGrammarCompiler::shared().expect("grammar");
    let text = "All damage that would be dealt this turn by target sorcery spell is dealt to that spell's controller instead.";
    let card = grammar
        .compile(&probe_source("Instant", text), &ruleset)
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let program = &card.abilities[0].program;
    let effects = damage_effects(program);
    let [(values, _)] = effects.as_slice() else {
        panic!("{program:?}");
    };
    assert_eq!(
        values[8..11],
        [
            Some(DamageSideForm::Bound.tag()),
            Some(DamageSideForm::Any.tag()),
            Some(DamageSideForm::SourceController.tag())
        ]
    );
}
