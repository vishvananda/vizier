#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! `vizier-table-host`: a `magic-table/v1` host engine on standard input and
//! output.

use std::error::Error;
use std::process::ExitCode;

use magic_table_transport::{FrameLimits, StdioNdjsonTransport};
use vizier_table::host::VizierTableHost;
use vizier_table::native::{load_default_pack, run_host};

fn run() -> Result<(), Box<dyn Error>> {
    let mut host = VizierTableHost::with_pack(load_default_pack()?);
    let mut transport = StdioNdjsonTransport::from_process_stdio(FrameLimits::host_to_runner());
    run_host(&mut host, &mut transport)?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vizier-table-host: {error}");
            ExitCode::FAILURE
        }
    }
}
