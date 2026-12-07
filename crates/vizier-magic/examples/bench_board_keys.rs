//! Print the rules key of every bench board, as `fixtures/bench/board-keys.txt`
//! records them: one `name key` line per board, in [`bench_boards::NAMES`]
//! order. With a path argument the boards are built from that compiled cardpack
//! instead of the compiled-in supported pack, which is how
//! `scripts/bench_board_keys.py` tells a pack change from a key change.
//!
//! Run `cargo run -p vizier-magic --features bench-boards --example bench_board_keys -- [PACK.vzc]`.

use std::fmt::Write as _;
use std::process::ExitCode;

use vizier_magic::{CardPack, bench_boards};

fn main() -> ExitCode {
    let pack = match std::env::args_os().nth(1) {
        Some(path) => match std::fs::read(&path) {
            Ok(bytes) => match CardPack::from_artifact(&bytes) {
                Ok(pack) => pack,
                Err(error) => {
                    eprintln!("{}: {error}", std::path::Path::new(&path).display());
                    return ExitCode::FAILURE;
                }
            },
            Err(error) => {
                eprintln!("{}: {error}", std::path::Path::new(&path).display());
                return ExitCode::FAILURE;
            }
        },
        None => bench_boards::pack(),
    };
    for name in bench_boards::NAMES {
        let engine = bench_boards::engine(&pack, name);
        let key = engine.state().rules_key();
        let hex = key.0.iter().fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        });
        println!("{name} {hex}");
    }
    ExitCode::SUCCESS
}
