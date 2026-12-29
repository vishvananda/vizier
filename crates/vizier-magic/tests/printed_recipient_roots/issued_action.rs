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
    let action = game
        .player_view_action_for_command(&mut projection, player, command)
        .expect("issued action");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&bytes).expect("action wire");
    assert_eq!(decoded, action);
    assert!(
        game.player_view_dispatch(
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
        .player_view_dispatch(&mut projection, &decoded, actor, ClientCommandId(*id))
        .expect("issued dispatch");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
        let repeated =
            game.player_view_dispatch(&mut projection, &decoded, actor, ClientCommandId(*id));
        if let Ok((fresh, repeated)) = repeated {
            // Visible references and empty combat declarations may
            // still translate. The command must fail on replay.
            assert!(matches!(
                command,
                MagicCommand::ActivateAbility { .. }
                    | MagicCommand::ActivateManaAbility { .. }
                    | MagicCommand::DeclareAttackers { .. }
                    | MagicCommand::DeclareBlockers { .. }
            ));
            assert_eq!(&repeated, command);
            let mut replay = game.clone();
            let before = replay.state().canonical_hash();
            let mut stale = meta;
            stale.command_id = ClientCommandId(*id + 1);
            assert!(matches!(
                replay.submit(stale, command.clone()),
                MagicOutcome::Rejected(vizier_magic_wire::CommandRejection::StaleRevision)
            ));
            assert_eq!(replay.state().canonical_hash(), before);
            assert!(matches!(
                replay.submit(fresh, repeated),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(replay.state().canonical_hash(), before);
        }
    }
    outcome
}
