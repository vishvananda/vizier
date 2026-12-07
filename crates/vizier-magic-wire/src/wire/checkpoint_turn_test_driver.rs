use super::*;

pub(super) fn commit_test_command(
    engine: &mut MagicEngine,
    next_command: &mut u64,
    player: PlayerId,
    command: MagicCommand,
) {
    let outcome = engine.submit(player_meta(engine, player, *next_command), command);
    let outcome = auto_paid(engine, player, *next_command, outcome);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *next_command += 1;
}

/// Pays a payment the command opened with auto-pay, which takes floating
/// mana first: a payment spends floating mana only as chosen, and these
/// tests float the mana they mean to pay with.
pub(super) fn auto_paid(
    engine: &mut MagicEngine,
    _player: PlayerId,
    command: u64,
    mut outcome: MagicOutcome,
) -> MagicOutcome {
    while let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let auto = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        };
        let payer = payment.player;
        let next = engine.submit(player_meta(engine, payer, command), auto);
        if next == outcome {
            break;
        }
        outcome = next;
    }
    outcome
}

pub(super) fn finish_current_turn(engine: &mut MagicEngine, next_command: &mut u64) {
    let active = engine
        .project(PlayerId(1))
        .turn
        .active_player
        .expect("active player");
    while engine.project(PlayerId(1)).turn.active_player == Some(active) {
        let view = engine.project(PlayerId(1));
        if let Some(holder) = view.priority.holder {
            commit_test_command(engine, next_command, holder, MagicCommand::PassPriority);
            continue;
        }
        match view.turn.step {
            Some(StepKind::DeclareAttackers) => commit_test_command(
                engine,
                next_command,
                active,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: if active == PlayerId(1) {
                        PlayerId(2)
                    } else {
                        PlayerId(1)
                    },
                    bands: Vec::new(),
                },
            ),
            Some(StepKind::DeclareBlockers) => commit_test_command(
                engine,
                next_command,
                if active == PlayerId(1) {
                    PlayerId(2)
                } else {
                    PlayerId(1)
                },
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            ),
            step => panic!("unexpected unavailable priority at {step:?}"),
        }
    }
}
