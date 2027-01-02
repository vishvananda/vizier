use super::{A, B};
use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, ViewerProjection};

/// Dispatch the acting player's encoded choice and check the other seat.
pub(crate) fn issued(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let other = if player == A { B } else { A };
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let fence = game.player_view_fence();
    let action = game
        .player_view_action_for_command(&mut projection, player, command)
        .expect("issued action");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&bytes).expect("action wire");
    assert_eq!(decoded, action);
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(other, 7),
            &decoded,
            ActorId(100 + u64::from(other.0)),
            ClientCommandId(*id)
        )
        .is_err(),
        "wrong recipient"
    );
    let actor = ActorId(100 + u64::from(player.0));
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &decoded,
            actor,
            ClientCommandId(*id),
        )
        .expect("issued dispatch");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
        // A scalar answer can also be offered by the next decision. The
        // position issued with this action must reject it before rebinding.
        let after = game.state().canonical_hash();
        assert!(
            game.player_view_dispatch_at(
                &fence,
                &mut projection,
                &decoded,
                actor,
                ClientCommandId(*id)
            )
            .is_err()
        );
        assert_eq!(game.state().canonical_hash(), after);
        let repeated =
            game.player_view_dispatch(&mut projection, &decoded, actor, ClientCommandId(*id));
        if let Ok((fresh, repeated)) = repeated {
            // A visible reference or an encoded decision can still translate.
            // Neither a stale nor a freshly bound replay may change the game.
            assert!(matches!(
                command,
                MagicCommand::ActivateAbility { .. }
                    | MagicCommand::ActivateManaAbility { .. }
                    | MagicCommand::DeclareAttackers { .. }
                    | MagicCommand::DeclareBlockers { .. }
                    | MagicCommand::ChooseValue { .. }
                    | MagicCommand::ChooseTargets { .. }
                    | MagicCommand::CastSpell { .. }
            ));
            if let (
                MagicCommand::ChooseValue {
                    decision_id,
                    decision_revision,
                    value,
                },
                MagicCommand::ChooseValue {
                    decision_id: next,
                    decision_revision: revision,
                    value: choice,
                },
            ) = (command, &repeated)
            {
                assert_ne!((decision_id, decision_revision), (next, revision));
                assert_eq!(value, choice);
            } else if let (
                MagicCommand::ChooseTargets {
                    decision_id,
                    decision_revision,
                    groups,
                },
                MagicCommand::ChooseTargets {
                    decision_id: next,
                    decision_revision: revision,
                    groups: choices,
                },
            ) = (command, &repeated)
            {
                // A second trigger can ask for the same target at once.
                assert_ne!((decision_id, decision_revision), (next, revision));
                assert_eq!(groups, choices);
            } else {
                assert_eq!(&repeated, command);
            }
            let mut replay = game.clone();
            let before = replay.state().canonical_hash();
            let mut stale = meta;
            stale.command_id = ClientCommandId(*id + 1);
            // A decision resumes its original transaction. A fresh command
            // ID has no suspended command, even with the earlier revision.
            let expected = if matches!(
                command,
                MagicCommand::ChooseValue { .. } | MagicCommand::ChooseTargets { .. }
            ) {
                vizier_magic_wire::CommandRejection::NoPendingCommand
            } else {
                vizier_magic_wire::CommandRejection::StaleRevision
            };
            let result = replay.submit(stale, command.clone());
            assert!(
                matches!(&result, MagicOutcome::Rejected(reason) if *reason == expected),
                "stale action: {result:?}"
            );
            assert_eq!(replay.state().canonical_hash(), before);
            assert!(matches!(
                replay.submit(fresh, command.clone()),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(replay.state().canonical_hash(), before);
        }
    }
    outcome
}
