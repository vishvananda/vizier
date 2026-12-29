//! Accepted readings of `ChangeSpell` and near misses that must refuse.

use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{
    Operation, Program, ProgramKind, SpellAbility, SpellAffinity, SpellChange, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering};
use super::event_subject::Role;
use super::next_spell;

fn run(scope: &mut Scope, subject: &Value, changes: &Value) -> Lowered<()> {
    let operation: ir::Operation = serde_json::from_value(json!({
        "kind": "ChangeSpell",
        "args": { "subject": subject, "changes": changes }
    }))
    .expect("change spell operation");
    let ir::Operation::ChangeSpell { subject, changes } = &operation else {
        panic!("change spell");
    };
    next_spell::lower(
        &mut Lowering::default(),
        scope,
        &operation,
        subject,
        changes,
    )
}

fn activated() -> Scope {
    Scope {
        resolution: Resolution::Activated,
        ..Scope::default()
    }
}

fn next(spells: &Value) -> Value {
    json!({ "Next": {
        "player": { "kind": "AbilityController" },
        "spells": spells,
        "this_turn": true,
        "from_hand": false
    } })
}

fn creature() -> Value {
    json!({ "kind": "CardType", "args": "Creature" })
}

fn grant(mechanic: &str, filter: &Value) -> Value {
    json!([{ "kind": "GrantAbility", "args": { "kind": "Mechanic", "args": {
        "mechanic": mechanic, "amount": null, "cost": null, "filter": filter } } }])
}

fn protection() -> Value {
    json!([{ "kind": "CantBeCountered" }])
}

fn reduction(color: &Value, amount: i64) -> Value {
    json!([{ "kind": "SpellCost", "args": { "Reduce": {
        "reductions": [{ "color": color, "amount": { "kind": "Constant", "args": amount } }],
        "spill_into_generic": false
    } } }])
}

fn verified(scope: Scope) -> Program {
    let program = scope.emitter.finish(ProgramKind::Resolution);
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default())
        .expect("valid program");
    program
}

fn changed(program: &Program) -> (bool, Vec<SpellChange>) {
    program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::ChangeSpell { next, changes, .. } = operation {
                Some((next.is_some(), changes.clone()))
            } else {
                None
            }
        })
        .expect("spell change")
}

#[test]
fn next_spell_protection_and_generic_reduction_lower() {
    let mut scope = activated();
    assert!(run(&mut scope, &next(&creature()), &protection()).is_ok());
    assert_eq!(
        changed(&verified(scope)),
        (true, vec![SpellChange::CantBeCountered])
    );

    let mut scope = activated();
    assert!(
        run(
            &mut scope,
            &next(&json!({ "kind": "Any" })),
            &reduction(&json!(null), 2)
        )
        .is_ok()
    );
    assert_eq!(
        changed(&verified(scope)),
        (true, vec![SpellChange::ReduceGeneric(2)])
    );
}

#[test]
fn next_spell_refuses_changes_it_does_not_apply() {
    for changes in [
        // A colored reduction and a zero reduction are not the generic one.
        reduction(&json!("Red"), 1),
        reduction(&json!(null), 0),
        // Delve is not an ability that a waiting effect gives, affinity
        // needs its quality and convoke has none.
        grant("Delve", &json!(null)),
        grant("Affinity", &json!(null)),
        grant("Convoke", &creature()),
        // One refused change refuses the whole list.
        json!([{ "kind": "CantBeCountered" }, { "kind": "RemoveAllAbilities" }]),
        json!([]),
    ] {
        assert!(run(&mut activated(), &next(&creature()), &changes).is_err());
    }
}

#[test]
fn next_spell_keeps_a_hand_restriction_and_refuses_a_static_scope() {
    let mut from_hand = next(&creature());
    from_hand["Next"]["from_hand"] = json!(true);
    let mut scope = activated();
    assert!(run(&mut scope, &from_hand, &protection()).is_ok());
    assert!(verified(scope).operations.iter().any(|operation| matches!(
        operation,
        Operation::ChangeSpell { next: Some(next), .. }
            if next.origin == Some(vizier_rules::CastOrigin::Hand)
    )));

    // A body without a frame has no resolution.
    assert!(run(&mut Scope::default(), &next(&creature()), &protection()).is_err());

    let mut mode = Scope {
        spell_mode: true,
        ..Scope::default()
    };
    assert!(run(&mut mode, &next(&creature()), &protection()).is_ok());
}

#[test]
fn next_spell_gains_the_abilities_of_its_cast() {
    for (mechanic, filter, ability) in [
        ("Convoke", json!(null), SpellAbility::Convoke),
        ("Improvise", json!(null), SpellAbility::Improvise),
        ("Undaunted", json!(null), SpellAbility::Undaunted),
        (
            "Affinity",
            json!({ "kind": "CardType", "args": "Artifact" }),
            SpellAbility::Affinity(SpellAffinity::PermanentType(
                crate::PermanentType::Artifact.runtime_bit(),
            )),
        ),
    ] {
        let mut scope = activated();
        assert!(run(&mut scope, &next(&creature()), &grant(mechanic, &filter)).is_ok());
        assert!(scope.scheduled.is_none());
        assert_eq!(
            changed(&verified(scope)),
            (true, vec![SpellChange::GrantAbility(ability)])
        );
    }
}

#[test]
fn a_granted_trigger_links_one_ability_of_one_keyword() {
    let mut scope = activated();
    let cascade = grant("Cascade", &json!(null));
    assert!(run(&mut scope, &next(&creature()), &cascade).is_ok());
    assert!(run(&mut scope, &next(&json!({ "kind": "Any" })), &cascade).is_ok());
    assert!(next_spell::granted_trigger_kept(&scope));
    assert!(scope.scheduled.is_some());
    assert!(
        run(
            &mut scope,
            &next(&creature()),
            &grant("Storm", &json!(null))
        )
        .is_err()
    );
}

#[test]
fn the_spell_of_a_cast_trigger_takes_entry_counters_but_no_cost() {
    let subject = json!({ "One": { "kind": "EventSubject" } });
    let counters = json!([{ "kind": "EntersWithCounters", "args": {
        "kind": { "PowerToughness": [1, 1] },
        "amount": { "kind": "Constant", "args": 1 }
    } }]);
    let mut scope = activated();
    scope.resolution = Resolution::Triggered;
    scope.subject_role = Role::CastSpell;
    assert!(run(&mut scope, &subject, &counters).is_ok());
    assert!(
        scope
            .cast_spell
            .is_some_and(|spell| spell.value_type == ValueType::Object)
    );
    assert_eq!(
        changed(&verified(scope)),
        (
            false,
            vec![SpellChange::EntersWithCounters {
                kind: vizier_rules::CounterKind::PlusOnePlusOne,
                count: 1,
            }]
        )
    );

    // A spell that is already cast has no cost to change.
    let mut scope = activated();
    scope.resolution = Resolution::Triggered;
    scope.subject_role = Role::CastSpell;
    assert!(run(&mut scope, &subject, &reduction(&json!(null), 1)).is_err());
    // Another event does not name a spell.
    assert!(run(&mut activated(), &subject, &counters).is_err());
}

#[test]
fn rebound_grants_are_bound_to_the_cast_spell() {
    let rebound = grant("Rebound", &json!(null));
    // A waiting change cannot grant just the cast marker and lose the
    // delayed trigger. In particular it must retain the hand restriction.
    let mut waiting = next(&json!({ "kind": "Any" }));
    waiting["Next"]["from_hand"] = json!(true);
    assert!(run(&mut activated(), &waiting, &rebound).is_err());

    // Even an exact cast-spell binding remains refused until recipient roots
    // can retain the cast origin needed by the rebound continuation.
    let mut resolving_trigger = Scope {
        resolution: Resolution::Triggered,
        subject_role: Role::CastSpell,
        ..Scope::default()
    };
    assert!(
        run(
            &mut resolving_trigger,
            &json!({ "One": { "kind": "EventSubject" } }),
            &rebound,
        )
        .is_err()
    );

    // An unrelated event cannot identify the spell, even after a failed change.
    let mut unrelated = activated();
    assert!(
        run(
            &mut unrelated,
            &json!({ "One": { "kind": "EventSubject" } }),
            &rebound
        )
        .is_err()
    );

    // An existing supported waiting grant remains available.
    let mut convoke = activated();
    assert!(
        run(
            &mut convoke,
            &next(&creature()),
            &grant("Convoke", &json!(null)),
        )
        .is_ok()
    );
    assert_eq!(
        changed(&verified(convoke)),
        (true, vec![SpellChange::GrantAbility(SpellAbility::Convoke)])
    );
}
