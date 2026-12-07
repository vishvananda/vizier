//! `effect-templates TEMPLATES OUT`: Magic template documents.
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output] = args.as_slice() else {
        eprintln!("usage: effect-templates TEMPLATES OUT");
        return ExitCode::from(2);
    };
    let result = std::fs::read_to_string(input)
        .map_err(|error| format!("{input}: {error}"))
        .and_then(|text| vizier_effect_templates::export(&text).map_err(|error| error.to_string()))
        .and_then(|document| {
            serde_json::to_string_pretty(&document).map_err(|error| error.to_string())
        })
        .and_then(|json| {
            std::fs::write(output, json + "\n").map_err(|error| format!("{output}: {error}"))
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
