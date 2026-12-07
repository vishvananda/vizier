//! Bounded stateful discovery through the production engine and `PlayerView`.
//! Build once with compiler,performance-harness, then pass packs and seeds as data.
use serde_json::json;
use std::{error::Error, fs};
use vizier_magic::CardPack;

#[path = "support/discovery_artifact.rs"]
mod artifact;
#[path = "support/discovery_audit.rs"]
mod audit;
#[path = "support/discovery_command.rs"]
mod command;
#[path = "support/discovery_config.rs"]
mod config;
#[path = "support/discovery_game.rs"]
mod game;
#[path = "support/discovery_payment.rs"]
mod payment;
#[path = "support/discovery_replay.rs"]
mod replay;
#[path = "support/discovery_report.rs"]
mod report;
#[path = "support/discovery_setup.rs"]
mod setup;

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::args().nth(1).as_deref() == Some("--identity") {
        println!(
            "{}",
            json!({"contract": config::CONTRACT, "source_commit": config::SOURCE})
        );
        return Ok(());
    }
    let config = config::Config::parse()?;
    let pack_bytes = fs::read(&config.pack)?;
    let pack = match CardPack::from_artifact(&pack_bytes) {
        Ok(pack) => pack,
        Err(error) if config.replay.is_some() && artifact::unsupported_pack_version(&error) => {
            return replay::stale_pack(&config, &error);
        }
        Err(error) => return Err(error.into()),
    };
    let mut report = report::Report::new(&config.output)?;
    if let Some(path) = &config.replay {
        return replay::run(&config, &pack, path, &mut report);
    }
    let focus = config
        .focus
        .iter()
        .map(|name| {
            pack.id_for_oracle(name)
                .or_else(|| pack.id_for_name(name))
                .ok_or_else(|| format!("unknown focus card {name}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let pool = setup::pool(&pack);
    report.event(&json!({"kind": "run", "contract": config::CONTRACT, "source_commit": config::SOURCE,
        "cardpack_hash": report::pack_hash(&pack),
        "seed": config.seed, "games": config.games, "steps": config.steps, "actions": config.actions,
        "work": config.work, "game_ms": config.game_ms, "profile": config.profile, "focus": config.focus,
        "replay": config.replay, "pool_cards": pool.len()}))?;
    for index in 0..config.games {
        let seed = config.seed.checked_add(index).ok_or("seed overflow")?;
        let engine = setup::game(&pack, &pool, &focus, seed, config.profile == "rich")?;
        game::play(&config, &pack, engine, seed, &mut report)?;
    }
    report.event(&json!({"kind": "summary", "failures": report.failures}))?;
    if report.failures != 0 {
        std::process::exit(1);
    }
    Ok(())
}
