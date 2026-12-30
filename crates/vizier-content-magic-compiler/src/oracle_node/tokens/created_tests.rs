use super::*;
use crate::oracle_node::{Lowering, NodeAbility, frame};
use vizier_rules::{
    ActionKind, DurationKind, IntegerComparison, Operation, ProposalKind, ValueType,
};

fn created(receipt: u32) -> ir::ObjectSet {
    serde_json::from_value(serde_json::json!({"kind":"Created","args":receipt})).unwrap()
}

fn nested_creation() -> (Scope, Vec<Register>) {
    let mut scope = Scope::default();
    let inputs = vec![
        scope.emitter.register(ValueType::Definition),
        scope.emitter.register(ValueType::Player),
        scope.emitter.register(ValueType::Int),
    ];
    scope.emitter.open_block();
    scope.branch_blocks = 1;
    scope.result = Some(7);
    record(&mut scope, &inputs);
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs: inputs.clone(),
    });
    scope.result = None;
    scope.emitter.open_block();
    scope.branch_blocks = 2;
    (scope, inputs)
}

#[test]
fn a_nested_branch_reads_only_the_enclosing_creation_receipt() {
    let (mut scope, inputs) = nested_creation();
    let Objects::Set(receipt, _) =
        set(&mut Lowering::default(), &mut scope, &created(7), 7).unwrap()
    else {
        panic!("created set")
    };
    scope.emitter.close_block();
    let parent = scope.emitter.close_block();
    assert!(
        matches!(parent.as_slice(), [Operation::ProposeEventWithResult {
        out, kind: ProposalKind::CreateToken, inputs: actual,
    }] if *out == receipt && *actual == inputs)
    );
}

#[test]
fn group_sibling_and_unknown_receipts_are_not_admitted() {
    let (mut grouped, _) = nested_creation();
    grouped.emitter.enter_creation_group();
    assert!(set(&mut Lowering::default(), &mut grouped, &created(7), 7).is_err());
    grouped.emitter.leave_creation_group();

    let (mut unrelated, _) = nested_creation();
    assert!(set(&mut Lowering::default(), &mut unrelated, &created(8), 8).is_err());
    unrelated.emitter.close_block();
    unrelated.emitter.close_block();
    unrelated.emitter.open_block();
    unrelated.emitter.open_block();
    assert!(set(&mut Lowering::default(), &mut unrelated, &created(7), 7).is_err());

    let (mut non_branch, _) = nested_creation();
    non_branch.branch_blocks = 1;
    assert!(set(&mut Lowering::default(), &mut non_branch, &created(7), 7).is_err());
}

fn printed_ability() -> serde_json::Value {
    serde_json::from_str(r#"{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"cost":{"parts":[{"Mana":[{"Generic":1}]}]},"optional":true,"player":{"kind":"AbilityController"}},"kind":"PayCost"},"result":0},"kind":"Effect"},{"args":{"condition":{"args":0,"kind":"PaymentChosen"},"otherwise":{"instructions":[]},"then":{"instructions":[{"args":{"operation":{"args":{"entry":{"controller":null,"counters":[],"states":[],"tapped":false},"players":{"args":{"kind":"AbilityController"},"kind":"One"},"tokens":[{"amount":{"args":1,"kind":"Constant"},"recipe":{"Defined":{"abilities":[],"abilities_of":null,"card_types":["Creature"],"chosen_color":false,"chosen_creature_type":false,"colors":["Red"],"name":"FromSubtypes","power_toughness":[{"args":3,"kind":"Constant"},{"args":1,"kind":"Constant"}],"subtypes":["Elemental","Shaman"],"supertypes":[]}},"words":"CreatingEffect"}]},"kind":"CreateTokens"},"result":1},"kind":"Effect"},{"args":{"condition":{"args":"WonClash","kind":"Outcome"},"otherwise":{"instructions":[]},"then":{"instructions":[{"args":{"operation":{"args":{"affected":{"Objects":{"args":1,"kind":"Created"}},"changes":[{"args":{"kind":"Haste"},"kind":"GrantKeyword"}],"duration":"EndOfTurn","evaluation":"Snapshot","source":{"kind":"Source"}},"kind":"CreateContinuousEffect"},"result":4294967295},"kind":"Effect"}]}},"kind":"If"}]}},"kind":"If"}]},"event":{"Player":{"event":"Clashes","objects":null,"players":{"args":{"kind":"AbilityController"},"kind":"One"}}},"intervening_if":null,"limits":{"per_turn":null,"total":null},"resolution_exception":null},"kind":"Triggered"}"#).unwrap()
}

fn lower(value: serde_json::Value) -> Result<NodeAbility, crate::oracle_node::context::Refused> {
    let ability: ir::Ability = serde_json::from_value(value).unwrap();
    frame::lower_ability(&mut Lowering::default(), &ability)
}

#[test]
fn printed_clash_trigger_pays_before_creating_and_grants_only_the_receipt() {
    let NodeAbility::Triggered(triggered) = lower(printed_ability()).unwrap() else {
        panic!("triggered ability")
    };
    let payment = triggered.body.payment.as_ref().expect("optional payment");
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::Fixed(_)
    ));
    let operations = &triggered.body.program.operations;
    let (created_at, created) = operations
        .iter()
        .enumerate()
        .find_map(|(at, op)| {
            if let Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::CreateToken,
                ..
            } = op
            {
                Some((at, *out))
            } else {
                None
            }
        })
        .expect("creation returns the actual tokens");
    assert!(triggered.body.event_amount_read);
    let compares_one = |amount, one| {
        triggered.body.program.parameters.contains(amount)
            && operations.iter().any(|candidate| {
                matches!(candidate, Operation::ConstInt { out, value: 1 } if out == one)
            })
    };
    let win = operations
        .iter()
        .find_map(|op| {
            let Operation::CompareInt {
                out,
                left,
                right,
                comparison: IntegerComparison::Equal,
            } = op
            else {
                return None;
            };
            (compares_one(left, right) || compares_one(right, left)).then_some(*out)
        })
        .expect("captured event amount equals one");
    let guarded = operations[created_at + 1..]
        .iter()
        .find_map(|op| {
            let Operation::If {
                condition,
                then_operations,
                else_operations,
            } = op
            else {
                return None;
            };
            (*condition == win && else_operations.is_empty()).then_some(then_operations)
        })
        .expect("win branch");
    let effect = guarded
        .iter()
        .find_map(|op| {
            if let Operation::ForEach {
                collection,
                operations,
                ..
            } = op
            {
                (*collection == created).then_some(operations)
            } else {
                None
            }
        })
        .expect("grant iterates the created set");
    assert!(effect.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert!(effect.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert_eq!(triggered.body.tokens.len(), 1);
    assert_eq!(
        (
            triggered.body.tokens[0].power,
            triggered.body.tokens[0].toughness
        ),
        (3, 1)
    );
}

#[test]
fn printed_trigger_refuses_an_unrelated_creation_result() {
    let mut ability = printed_ability();
    ability["args"]["body"]["instructions"][1]["args"]["then"]["instructions"][1]["args"]["then"]
        ["instructions"][0]["args"]["operation"]["args"]["affected"]["Objects"]["args"] = 2.into();
    assert!(lower(ability).is_err());
}
