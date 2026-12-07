use std::collections::BTreeSet;

use vizier_core::{CheckedI64, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::{GameInstanceId, MagicEventKind, ManaKind};

#[test]
fn life_paid_mana_action_preserves_explicit_permission_operands() {
    let player = Register::new(0, ValueType::Player);
    let life_cost = Register::new(1, ValueType::Int);
    let mana_kind = Register::new(2, ValueType::Int);
    let mana_amount = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateLifePaidManaPermission,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: life_cost,
                value: 2,
            },
            Operation::ConstInt {
                out: mana_kind,
                value: 3,
            },
            Operation::ConstInt {
                out: mana_amount,
                value: 4,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfCombat,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateLifePaidManaPermission,
                inputs: vec![player, life_cost, mana_kind, mana_amount, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(
        ActionKind::CreateLifePaidManaPermission,
    ));
    let ruleset = builder.freeze().expect("life-paid mana ruleset");
    let player = PlayerId(3);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(player)],
        ),
        Ok(vec![ProgramEffect::CreateLifePaidManaPermission {
            player,
            life_cost: 2,
            mana_kind: ManaKind::Red,
            mana_amount: 4,
            duration: DurationKind::UntilEndOfCombat,
        }])
    );

    let game = GameInstanceId::from_index(0);
    let prior_payment = MagicEventKind::LifeChanged {
        game,
        player,
        before: CheckedI64::new(2),
        after: CheckedI64::new(1),
    };
    assert_eq!(
        crate::game::additional_cost::life_payment_mutation(
            CheckedI64::new(2),
            game,
            player,
            &[prior_payment],
            1,
        ),
        Some(MagicEventKind::LifeChanged {
            game,
            player,
            before: CheckedI64::new(1),
            after: CheckedI64::new(0),
        })
    );
    let exhausting_payment = MagicEventKind::LifeChanged {
        game,
        player,
        before: CheckedI64::new(1),
        after: CheckedI64::new(0),
    };
    assert_eq!(
        crate::game::additional_cost::life_payment_mutation(
            CheckedI64::new(1),
            game,
            player,
            &[exhausting_payment],
            1,
        ),
        None
    );
    assert_repeated_payments_cannot_escape_the_remaining_life(game, player);
}

/// Repeated activations pay different amounts from one life total. Each cost
/// reads the life the preceding payments left, and the remainder cannot fund a
/// payment larger than itself. A life change for another player or another game
/// is not this player's spend and leaves the remainder untouched.
fn assert_repeated_payments_cannot_escape_the_remaining_life(
    game: GameInstanceId,
    player: PlayerId,
) {
    let payment = |before: i64, after: i64| MagicEventKind::LifeChanged {
        game,
        player,
        before: CheckedI64::new(before),
        after: CheckedI64::new(after),
    };
    let spent = [payment(9, 7), payment(7, 4)];
    assert_eq!(
        crate::game::additional_cost::life_payment_mutation(
            CheckedI64::new(9),
            game,
            player,
            &spent,
            4,
        ),
        Some(payment(4, 0))
    );
    // One life more than the remainder leaves no payable total.
    assert_eq!(
        crate::game::additional_cost::life_payment_mutation(
            CheckedI64::new(9),
            game,
            player,
            &spent,
            5,
        ),
        None
    );
    // A stale opening total that the recorded spends do not continue cannot
    // reopen the remainder.
    assert_eq!(
        crate::game::additional_cost::life_payment_mutation(
            CheckedI64::new(20),
            game,
            player,
            &spent,
            1,
        ),
        None
    );
    let other_player = MagicEventKind::LifeChanged {
        game,
        player: PlayerId(player.0 + 1),
        before: CheckedI64::new(3),
        after: CheckedI64::new(1),
    };
    assert_eq!(
        crate::game::additional_cost::life_payment_mutation(
            CheckedI64::new(2),
            game,
            player,
            &[other_player],
            2,
        ),
        Some(payment(2, 0))
    );
}
