use std::env;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use vizier_compliance::{
    ComplianceErrorKind, ExecutionPath, MAXIMUM_INPUT_BYTES, ability_list_in_oracle_pack,
    capabilities, check_published_oracle_pack, execute_source_in_match_pack,
    execute_source_in_oracle_pack, expand_source_in_oracle_pack, run_batch_in_match_pack,
    run_batch_in_oracle_pack,
};
use vizier_content_magic::content_parts::supported_playtest_pack;

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err((code, message)) => {
            let _ = io::stdout().write_all(message.as_bytes());
            ExitCode::from(code)
        }
    }
}

fn run() -> Result<u8, (u8, String)> {
    let mut arguments = env::args().skip(1).collect::<Vec<_>>();
    let path = if let Some(index) = arguments.iter().position(|arg| arg == "--player-view") {
        arguments.remove(index);
        ExecutionPath::PlayerView
    } else {
        ExecutionPath::Native
    };
    let paired = if let Some(index) = arguments
        .iter()
        .position(|arg| arg == "--paired-boundaries")
    {
        arguments.remove(index);
        true
    } else {
        false
    };
    let oracle_pack = if let Some(index) = arguments.iter().position(|arg| arg == "--oracle-pack") {
        if index + 1 == arguments.len() {
            return Err((2, "--oracle-pack requires a path".to_owned()));
        }
        let pack = arguments.remove(index + 1);
        arguments.remove(index);
        Some(PathBuf::from(pack))
    } else {
        None
    };
    let match_pack = if let Some(index) = arguments.iter().position(|arg| arg == "--match-pack") {
        arguments.remove(index);
        true
    } else {
        false
    };
    let Some(command) = arguments.first().map(String::as_str) else {
        return Err((2, "missing adapter command".to_owned()));
    };
    if paired && (path == ExecutionPath::PlayerView || !matches!(command, "batch" | "capabilities"))
    {
        return Err((
            2,
            "paired boundaries require a native batch command".to_owned(),
        ));
    }
    if match_pack && !matches!(command, "batch" | "run" | "capabilities") {
        return Err((2, "--match-pack requires a run or batch command".to_owned()));
    }
    if command == "capabilities" && arguments.len() == 1 {
        return write_capabilities(&capabilities());
    }
    let pack = oracle_pack.unwrap_or_else(supported_playtest_pack);
    run_oracle_pack(&arguments, path, paired, match_pack, &pack)
}

fn run_oracle_pack(
    arguments: &[String],
    path: ExecutionPath,
    paired: bool,
    match_pack: bool,
    pack: &Path,
) -> Result<u8, (u8, String)> {
    let execute = if match_pack {
        execute_source_in_match_pack
    } else {
        execute_source_in_oracle_pack
    };
    match arguments {
        [command] if command == "check-published-pack" && path == ExecutionPath::Native => {
            check_published_oracle_pack(pack).map_err(|error| map_error(&error))?;
            Ok(0)
        }
        [command] if command == "run" => {
            let source = read_stdin().map_err(|error| (4, error))?;
            write_result(&execute(&source, "<stdin>", path, pack))
        }
        [command] if command == "batch" => {
            let run_batch = if match_pack {
                run_batch_in_match_pack
            } else {
                run_batch_in_oracle_pack
            };
            run_batch(
                &mut io::BufReader::new(io::stdin().lock()),
                &mut io::BufWriter::new(io::stdout().lock()),
                path,
                paired,
                pack,
            )
            .map_err(|error| map_error(&error))?;
            Ok(0)
        }
        [command] if command == "expand" => {
            let source = read_stdin().map_err(|error| (4, error))?;
            let output = expand_source_in_oracle_pack(&source, "<stdin>", pack)
                .map_err(|error| map_error(&error))?;
            io::stdout()
                .write_all(&output)
                .map_err(|error| (4, format!("write expansion: {error}")))?;
            Ok(0)
        }
        [command, name] if command == "abilities" => {
            let output =
                ability_list_in_oracle_pack(name, pack).map_err(|error| map_error(&error))?;
            io::stdout()
                .write_all(&output)
                .map_err(|error| (4, format!("write abilities: {error}")))?;
            Ok(0)
        }
        _ => Err((
            2,
            format!("invalid adapter command: {}", arguments.join(" ")),
        )),
    }
}

fn write_capabilities(
    capabilities: &vizier_compliance::AdapterCapabilities,
) -> Result<u8, (u8, String)> {
    let output = serde_json::to_vec(capabilities)
        .map_err(|error| (4, format!("encode capabilities: {error}")))?;
    io::stdout()
        .write_all(&output)
        .and_then(|()| io::stdout().write_all(b"\n"))
        .map_err(|error| (4, format!("write capabilities: {error}")))?;
    Ok(0)
}

fn write_result(result: &vizier_compliance::AdapterResult) -> Result<u8, (u8, String)> {
    io::stdout()
        .write_all(&result.output)
        .map_err(|error| (4, format!("write result: {error}")))?;
    Ok(result.code)
}

fn read_stdin() -> Result<Vec<u8>, String> {
    let maximum = u64::try_from(MAXIMUM_INPUT_BYTES)
        .map_err(|_| "input limit does not fit u64".to_owned())?;
    let mut source = Vec::new();
    io::stdin()
        .take(maximum + 1)
        .read_to_end(&mut source)
        .map_err(|error| format!("read standard input: {error}"))?;
    if source.len() > MAXIMUM_INPUT_BYTES {
        return Err("standard input exceeds the byte limit".to_owned());
    }
    Ok(source)
}

fn map_error(error: &vizier_compliance::ComplianceError) -> (u8, String) {
    let code = match error.kind() {
        ComplianceErrorKind::RecipientRejected => 1,
        ComplianceErrorKind::Invalid => 2,
        ComplianceErrorKind::Unsupported => 3,
        ComplianceErrorKind::EngineFault | ComplianceErrorKind::Io => 4,
    };
    (code, error.to_string())
}
