//! Replay one captured boundary, not another random game from the checkpoint.
use super::{
    audit, command,
    config::{CONTRACT, Config},
    report::Report,
    setup::seed_bytes,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, error::Error, fs, path::Path};
use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::{
    CardPack, CardPackError, CommandOrigin, CommandRejection, HypotheticalPosition, MagicCommand,
    MagicCommandMeta, MagicOutcome, SimulationActionKind, SimulationError, SimulationTransition,
    ViewerProjection,
};

pub fn run(
    config: &Config,
    pack: &CardPack,
    path: &Path,
    report: &mut Report,
) -> Result<(), Box<dyn Error>> {
    let case: Value = serde_json::from_slice(&fs::read(path)?)?;
    let result = boundary(config, pack, path, &case);
    let (status, detail) = match result {
        Ok(()) => ("passed", String::new()),
        Err((status, detail)) => (status, detail),
    };
    report.event(
        &json!({"kind": "replay", "contract": CONTRACT, "source_commit": super::config::SOURCE,
        "status": status, "stage": case["stage"], "detail": detail}),
    )?;
    if status != "passed" {
        std::process::exit(1);
    }
    Ok(())
}

pub(super) fn stale_pack(config: &Config, error: &CardPackError) -> Result<(), Box<dyn Error>> {
    let path = config.replay.as_deref().ok_or("missing replay case")?;
    let case: Value = serde_json::from_slice(&fs::read(path)?)?;
    let mut report = Report::new(&config.output)?;
    report.event(&json!({
        "kind": "replay", "contract": CONTRACT, "source_commit": super::config::SOURCE,
        "status": "stale", "stage": case["stage"],
        "detail": format!("cardpack: {error:?}"),
    }))?;
    std::process::exit(1);
}

type Refusal = (&'static str, String);

fn boundary(config: &Config, pack: &CardPack, path: &Path, case: &Value) -> Result<(), Refusal> {
    let incompatible = |error: String| ("stale", error);
    if case["contract"] != CONTRACT {
        return Err(incompatible("unknown case contract".into()));
    }
    let hash = super::report::pack_hash(pack);
    if case["cardpack_hash"] != hash {
        return Err(incompatible("case belongs to another cardpack".into()));
    }
    let bytes = artifact(path, case, "checkpoint").map_err(incompatible)?;
    let mut engine = vizier_magic_wire::decode_checkpoint_bytes(&bytes, pack.clone())
        .map_err(|error| incompatible(format!("checkpoint: {error:?}")))?;
    let seed = seed_bytes(
        case["seed"]
            .as_u64()
            .ok_or_else(|| incompatible("missing seed".into()))?,
    );
    let stage = case["stage"]
        .as_str()
        .ok_or_else(|| incompatible("missing stage".into()))?;
    audit::audit(&engine, pack, &mut BTreeMap::new(), seed)
        .map_err(|failure| ("failure", format!("{}: {}", failure.stage, failure.error)))?;
    match stage {
        "cursor" | "deck_context" | "export" | "encode" | "decode" | "round_trip" => Ok(()),
        "hypothesis" | "root" | "sampled_root" | "root_export" | "root_round_trip" => {
            let view = vizier_magic_wire::decode_player_view(
                &artifact(path, case, "view").map_err(incompatible)?,
                pack,
            )
            .map_err(|error| incompatible(format!("view: {error:?}")))?;
            audit::rebuild(&engine, pack, &view, seed)
                .map(|_| ())
                .map_err(|failure| ("failure", format!("{}: {}", failure.stage, failure.error)))
        }
        "root_transition" | "root_work_limit" => {
            let view = vizier_magic_wire::decode_player_view(
                &artifact(path, case, "view").map_err(incompatible)?,
                pack,
            )
            .map_err(|error| incompatible(format!("view: {error:?}")))?;
            let action = vizier_magic_wire::decode_recipient_action(
                &artifact(path, case, "action").map_err(incompatible)?,
            )
            .map_err(|error| incompatible(format!("action: {error:?}")))?;
            let root = audit::rebuild(&engine, pack, &view, seed)
                .map_err(|failure| ("failure", format!("{}: {}", failure.stage, failure.error)))?;
            match root.fork_after(&action, config.work) {
                Ok(SimulationTransition::Complete { .. }) => Ok(()),
                Ok(SimulationTransition::WorkLimit { .. }) => {
                    Err(("budget", "root work limit".into()))
                }
                Ok(SimulationTransition::Illegal { .. }) => {
                    Err(("failure", "recipient refused native intent".into()))
                }
                Err(error) => Err(("failure", format!("root transition: {error:?}"))),
            }
        }
        "payment" => {
            // Rerun the sweep's whole-payment plan from the recorded actor view (`game::plan_payment`).
            let view = vizier_magic_wire::decode_player_view(
                &artifact(path, case, "view").map_err(incompatible)?,
                pack,
            )
            .map_err(|error| incompatible(format!("view: {error:?}")))?;
            let raw_seed = case["seed"]
                .as_u64()
                .ok_or_else(|| incompatible("missing seed".into()))?;
            let planned = super::game::plan_payment(pack, &view, raw_seed, config.work).map_err(
                |failure| {
                    if failure.stage == "payment_work_limit" {
                        ("budget", "payment work limit".to_owned())
                    } else {
                        ("failure", format!("{}: {}", failure.stage, failure.error))
                    }
                },
            )?;
            if planned.action.is_some() {
                return Ok(());
            }
            let actions = HypotheticalPosition::from_engine(engine.clone())
                .legal_actions(config.actions)
                .map_err(|error| ("failure", format!("enumeration: {error:?}")))?;
            if actions
                .actions
                .iter()
                .any(|action| action.kind == SimulationActionKind::CancelPayment)
            {
                Ok(())
            } else {
                Err((
                    "failure",
                    "payment: unpayable payment has no decline".into(),
                ))
            }
        }
        "action_binding" | "action_decode" | "dispatch" | "engine" | "work_limit" => {
            if case["command_codec"] != command::CODEC {
                return Err(incompatible("unknown private command codec".into()));
            }
            let native = command::decode(&artifact(path, case, "command").map_err(incompatible)?)
                .map_err(|error| incompatible(error.to_string()))?;
            let meta = metadata(&engine, case).map_err(incompatible)?;
            let mut projection = ViewerProjection::for_player_view(meta.player, 1);
            audit::capture(&engine, pack, meta.player, &mut projection)
                .map_err(|failure| ("failure", format!("{}: {}", failure.stage, failure.error)))?;
            let issued = match engine.player_view_action_for_command(
                &mut projection,
                meta.player,
                &native,
            ) {
                Ok(issued) => issued,
                Err(SimulationError::InvalidAction)
                    if stage == "engine"
                        && case["error"] == "Rejected(UnknownAbility)"
                        && matches!(&native, MagicCommand::ActivateAbility { .. }) =>
                {
                    // The repaired recipient no longer issues the frozen
                    // alternative-cost placeholder as an activation. Confirm
                    // the recorded host refusal still holds at this checkpoint.
                    let revision = engine.state().revision();
                    let outcome = command::submit(&mut engine, meta, native, config.work);
                    if matches!(
                        outcome,
                        MagicOutcome::Rejected(CommandRejection::UnknownAbility)
                    ) && engine.state().revision() == revision
                    {
                        return Ok(());
                    }
                    return Err((
                        "failure",
                        format!("unoffered command did not match native rejection: {outcome:?}"),
                    ));
                }
                Err(SimulationError::InvalidAction)
                    if stage == "engine"
                        && case["error"] == "Rejected(CannotPay)"
                        && matches!(
                            &native,
                            MagicCommand::CastSpell { .. } | MagicCommand::ActivateAbility { .. }
                        ) =>
                {
                    // The frozen command came from the old over-offer. After
                    // the recipient stops offering an impossible action, the
                    // binding refusal is correct only if native still rejects
                    // the same command for its recorded payment failure.
                    let outcome = command::submit(&mut engine, meta, native, config.work);
                    if matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)) {
                        return Ok(());
                    }
                    return Err((
                        "failure",
                        format!("unoffered command did not match native rejection: {outcome:?}"),
                    ));
                }
                Err(error) => return Err(("failure", format!("action binding: {error:?}"))),
            };
            let decoded = vizier_magic_wire::decode_recipient_action(
                &vizier_magic_wire::encode_recipient_action(&issued),
            )
            .map_err(|error| ("failure", format!("action decode: {error:?}")))?;
            let (bound_meta, bound) = engine
                .player_view_dispatch(&mut projection, &decoded, meta.actor, meta.command_id)
                .map_err(|error| ("failure", format!("dispatch: {error:?}")))?;
            if bound != native {
                return Err(("failure", "recipient intent changed".into()));
            }
            let outcome = command::submit(&mut engine, bound_meta, bound, config.work);
            if matches!(outcome, MagicOutcome::WorkYield(_)) {
                return Err(("budget", "native work limit".into()));
            }
            if !command::accepted(&outcome) {
                return Err(("failure", format!("engine: {outcome:?}")));
            }
            Ok(())
        }
        _ => Err(incompatible(format!(
            "{stage} needs a reduced regression; no exact replay codec"
        ))),
    }
}

fn artifact(path: &Path, case: &Value, key: &str) -> Result<Vec<u8>, String> {
    let name = case[key]
        .as_str()
        .ok_or_else(|| format!("missing {key} artifact"))?;
    if Path::new(name).components().count() != 1 || name.starts_with('.') {
        return Err("artifact must be a local filename".into());
    }
    let artifact = path.parent().ok_or("case directory")?.join(name);
    let meta = artifact
        .symlink_metadata()
        .map_err(|error| error.to_string())?;
    if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
        return Err("invalid artifact size or type".into());
    }
    fs::read(artifact).map_err(|error| error.to_string())
}

fn metadata(engine: &vizier_magic::MagicEngine, case: &Value) -> Result<MagicCommandMeta, String> {
    let value = &case["command_meta"];
    Ok(MagicCommandMeta {
        match_id: engine.match_id(),
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
        actor: ActorId(value["actor"].as_u64().ok_or("missing command actor")?),
        command_id: ClientCommandId(value["command_id"].as_u64().ok_or("missing command ID")?),
        player: PlayerId(
            u32::try_from(value["player"].as_u64().ok_or("missing command player")?)
                .map_err(|error| error.to_string())?,
        ),
    })
}
