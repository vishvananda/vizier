#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! `vizier-table-host`: `magic-table/v1` Host Engine binary for Vizier.

use magic_table_transport::{FrameLimits, StdioNdjsonTransport};
use vizier_table::host::VizierTableHost;

fn main() {
    let mut host = match VizierTableHost::new() {
        Ok(h) => h,
        Err(err) => {
            eprintln!("vizier-table-host initialization error: {err}");
            std::process::exit(1);
        }
    };
    let mut transport = StdioNdjsonTransport::from_process_stdio(FrameLimits::host_to_runner());
    if let Err(err) = host.run_transport(&mut transport) {
        eprintln!("vizier-table-host runtime error: {err}");
        std::process::exit(1);
    }
}
