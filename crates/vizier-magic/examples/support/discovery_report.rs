use serde_json::{Value, json};
use std::{
    error::Error,
    fs::{self, File},
    io::Write,
    path::Path,
};
use vizier_magic::{
    CardPack, MagicCommand, MagicCommandMeta, MagicEngine, PlayerView, SimulationAction,
};

use super::config::{CONTRACT, SOURCE};

#[derive(Debug)]
pub struct Failure {
    pub stage: &'static str,
    pub error: String,
    pub subject: Option<String>,
    pub source_card: Option<String>,
    pub player: Option<u32>,
    pub action: Option<Box<SimulationAction>>,
    pub view: Option<Box<PlayerView>>,
    pub command: Option<Box<(MagicCommandMeta, MagicCommand)>>,
}

impl Failure {
    pub fn new(stage: &'static str, error: impl std::fmt::Debug) -> Self {
        Self {
            stage,
            error: format!("{error:?}"),
            subject: None,
            source_card: None,
            player: None,
            action: None,
            view: None,
            command: None,
        }
    }
}

pub struct Report {
    output: std::path::PathBuf,
    pub file: File,
    pub failures: u64,
}

impl Report {
    pub fn new(output: &Path) -> Result<Self, Box<dyn Error>> {
        fs::create_dir(output)?;
        Ok(Self {
            output: output.to_owned(),
            file: File::create(output.join("events.jsonl"))?,
            failures: 0,
        })
    }

    pub fn event(&mut self, value: &Value) -> Result<(), Box<dyn Error>> {
        let line = serde_json::to_string(value)?;
        println!("{line}");
        writeln!(self.file, "{line}")?;
        self.file.flush()?;
        Ok(())
    }

    pub fn failure(
        &mut self,
        engine: &MagicEngine,
        failure: &Failure,
        seed: u64,
        step: u64,
    ) -> Result<(), Box<dyn Error>> {
        let prefix = format!("{seed}-{step}-{}", self.failures);
        let checkpoint = format!("{prefix}.checkpoint.pb");
        fs::write(
            self.output.join(&checkpoint),
            vizier_magic_wire::encode_checkpoint_bytes(engine),
        )?;
        let action = failure
            .action
            .as_ref()
            .map(|action| {
                let name = format!("{prefix}.action.pb");
                fs::write(
                    self.output.join(&name),
                    vizier_magic_wire::encode_recipient_action(action),
                )
                .map(|()| name)
            })
            .transpose()?;
        let view = failure
            .view
            .as_ref()
            .map(|view| {
                let name = format!("{prefix}.view.pb");
                let bytes = vizier_magic_wire::encode_player_view(view)
                    .map_err(|error| format!("capture view: {error:?}"))?;
                fs::write(self.output.join(&name), bytes).map_err(|error| error.to_string())?;
                Ok::<_, String>(name)
            })
            .transpose()?;
        let (command, command_error) = match failure.command.as_ref() {
            Some(stored) => match super::command::encode(&stored.1) {
                Ok(bytes) => {
                    let name = format!("{prefix}.command.pb");
                    fs::write(self.output.join(&name), bytes)?;
                    (Some(name), None)
                }
                Err(error) => (None, Some(error.to_string())),
            },
            None => (None, None),
        };
        let case = json!({
            "contract": CONTRACT, "kind": "failure", "source_commit": SOURCE,
            "seed": seed, "step": step, "stage": failure.stage, "error": failure.error,
            "subject": failure.subject, "source_card": failure.source_card, "player": failure.player,
            "checkpoint": checkpoint, "action": action, "view": view,
            "command": command, "command_error": command_error, "command_codec": super::command::CODEC,
            "command_meta": failure.command.as_ref().map(|stored| { let (meta, _) = stored.as_ref(); json!({
                "actor": meta.actor.0, "player": meta.player.0, "command_id": meta.command_id.0,
            })}),
            "cardpack_hash": pack_hash(engine.card_pack()),
            "native_stage": engine.serialization_record().in_flight.map(|cursor| format!("{:?}", cursor.stage)),
        });
        fs::write(
            self.output.join(format!("{prefix}.case.json")),
            serde_json::to_vec_pretty(&case)?,
        )?;
        self.failures += 1;
        self.event(&case)
    }
}

pub fn pack_hash(pack: &CardPack) -> String {
    use std::fmt::Write as _;
    let mut result = String::with_capacity(64);
    for byte in pack.canonical_hash().0 {
        write!(result, "{byte:02x}").expect("string write");
    }
    result
}
