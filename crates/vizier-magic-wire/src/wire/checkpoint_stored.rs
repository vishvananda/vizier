#[allow(
    clippy::wildcard_imports,
    reason = "private checkpoint codec shares its parent vocabulary"
)]
use super::*;

fn player_exists(state: &MagicState, player: vizier_core::PlayerId) -> bool {
    let value = state.serialization_record();
    value
        .instances
        .get(value.root_game)
        .is_some_and(|game| game.players.contains_key(&player))
}

pub(super) fn encode_stored(
    actor: ActorId,
    command_id: ClientCommandId,
    value: &DomainStoredOutcome,
) -> private::StoredCommand {
    let DomainStoredOutcome {
        meta,
        command,
        resumes,
        outcome,
    } = value;
    // The idempotency key supplies the actor and command id it was stored under.
    let crate::MagicCommandMeta {
        match_id,
        command_id: stored_command_id,
        actor: stored_actor,
        player,
        base_revision,
        origin,
    } = *meta;
    debug_assert_eq!(stored_actor, actor);
    debug_assert_eq!(stored_command_id, command_id);
    private::StoredCommand {
        meta: Some(core::CommandMeta {
            match_id: Some(core::MatchId {
                value: match_id.0.to_vec(),
            }),
            command_id: Some(core::ClientCommandId {
                value: command_id.0,
            }),
            actor: Some(core::ActorId { value: actor.0 }),
            player: Some(encode_player(player)),
            base_revision: Some(core::StateRevision {
                value: base_revision.0,
            }),
        }),
        command: Some(encode_stored_command(command)),
        outcome: Some(encode_outcome(outcome)),
        resumes: resumes
            .iter()
            .map(
                |crate::StoredResume { meta, command }| private::StoredResume {
                    meta: Some(in_flight::encode_command_meta(*meta)),
                    command: Some(encode_stored_command(command)),
                    origin: Some(encode_command_origin(meta.origin)),
                },
            )
            .collect(),
        origin: Some(encode_command_origin(origin)),
    }
}

pub(super) fn decode_stored(
    state: &MagicState,
    expected_match: MatchId,
    value: private::StoredCommand,
) -> Result<((ActorId, ClientCommandId), DomainStoredOutcome), WireError> {
    let meta = required(value.meta, "stored.meta")?;
    let match_id = decode_match_id(required(meta.match_id, "stored.meta.match_id")?)?;
    if match_id != expected_match {
        return Err(WireError::new(
            super::WireErrorKind::MatchMismatch,
            "stored.meta.match_id",
        ));
    }
    let actor = ActorId(required(meta.actor, "stored.meta.actor")?.value);
    let player = decode_player(required(meta.player, "stored.meta.player")?);
    if actor.0 == 0 || !player_exists(state, player) {
        return Err(WireError::new(
            super::WireErrorKind::ActorMismatch,
            "stored.meta.player",
        ));
    }
    let command_id = ClientCommandId(required(meta.command_id, "stored.meta.command_id")?.value);
    let command_meta = crate::MagicCommandMeta {
        match_id,
        command_id,
        actor,
        player,
        base_revision: StateRevision(
            required(meta.base_revision, "stored.meta.base_revision")?.value,
        ),
        origin: decode_command_origin(required(value.origin, "stored.origin")?)?,
    };
    if command_meta.base_revision > state.revision() {
        return Err(WireError::new(
            super::WireErrorKind::FutureRevision,
            "stored.meta.base_revision",
        ));
    }
    let resumes = value
        .resumes
        .into_iter()
        .map(|resume| {
            let meta = in_flight::decode_command_meta(
                required(resume.meta, "stored.resume.meta")?,
                expected_match,
                decode_command_origin(required(resume.origin, "stored.resume.origin")?)?,
            )?;
            if meta.match_id != expected_match
                || meta.command_id != command_id
                || meta.base_revision > state.revision()
                || !player_exists(state, meta.player)
            {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDomain,
                    "stored.resume.meta",
                ));
            }
            Ok(crate::StoredResume {
                meta,
                command: decode_stored_command(required(resume.command, "stored.resume.command")?)?,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok((
        (actor, command_id),
        DomainStoredOutcome {
            meta: command_meta,
            command: decode_stored_command(required(value.command, "stored.command")?)?,
            resumes,
            outcome: decode_outcome(required(value.outcome, "stored.outcome")?, expected_match)?,
        },
    ))
}
