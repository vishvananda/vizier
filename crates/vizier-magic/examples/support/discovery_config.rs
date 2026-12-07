use std::{error::Error, path::PathBuf};

pub const CONTRACT: &str = "player-view-discovery-v1";
pub const SOURCE: &str = match option_env!("VIZIER_DISCOVERY_SOURCE") {
    Some(source) => source,
    None => "unbound",
};

pub struct Config {
    pub pack: PathBuf,
    pub output: PathBuf,
    pub replay: Option<PathBuf>,
    pub seed: u64,
    pub games: u64,
    pub steps: u64,
    pub actions: usize,
    pub work: u32,
    pub game_ms: u64,
    pub profile: String,
    pub focus: Vec<String>,
}

impl Config {
    pub fn parse() -> Result<Self, Box<dyn Error>> {
        let mut config = Self {
            pack: PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cardpacks/supported-playtest.vzc"
            )),
            output: PathBuf::from("discovery-output"),
            replay: None,
            seed: 1,
            games: 4,
            steps: 200,
            actions: 32,
            work: 20_000,
            game_ms: 2000,
            profile: "rich".into(),
            focus: Vec::new(),
        };
        let mut args = std::env::args().skip(1);
        while let Some(flag) = args.next() {
            let value = args.next().ok_or("each option requires a value")?;
            match flag.as_str() {
                "--pack" => config.pack = value.into(),
                "--output" => config.output = value.into(),
                "--replay" => config.replay = Some(value.into()),
                "--seed" => config.seed = value.parse()?,
                "--games" => config.games = value.parse()?,
                "--steps" => config.steps = value.parse()?,
                "--actions" => config.actions = value.parse()?,
                "--work" => config.work = value.parse()?,
                "--game-ms" => config.game_ms = value.parse()?,
                "--profile" => config.profile = value,
                "--focus" => config.focus.push(value),
                _ => return Err(format!("unknown option {flag}").into()),
            }
        }
        if !(1..=10_000).contains(&config.games)
            || !(1..=10_000).contains(&config.steps)
            || !(1..=1024).contains(&config.actions)
            || !(1..=1_000_000).contains(&config.work)
            || !(1..=60_000).contains(&config.game_ms)
            || config.focus.len() > 7
            || !["rich", "normal"].contains(&config.profile.as_str())
        {
            return Err("discovery configuration exceeds its bounds".into());
        }
        Ok(config)
    }
}
