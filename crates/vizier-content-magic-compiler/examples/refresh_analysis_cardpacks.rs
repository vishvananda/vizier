//! Refresh analysis packs and the captured observation's content pin.
use std::{error::Error, fmt::Write, fs, path::Path};
use vizier_content_magic_compiler::{OracleGrammarCompiler, default_ruleset, draft_evidence};

fn retain(path: &Path, bytes: &[u8], check: bool) -> Result<(), Box<dyn Error>> {
    if check {
        if fs::read(path)? != bytes {
            return Err(format!("stale analysis fixture: {}", path.display()).into());
        }
    } else {
        fs::write(path, bytes)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let check = match std::env::args().nth(1).as_deref() {
        Some("verify") => true,
        Some("build") => false,
        _ => return Err("expected build or verify".into()),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/analysis");
    let compiler = OracleGrammarCompiler::load()?;
    let ruleset = default_ruleset()?;
    for name in [
        "fixed-tap-damage",
        "mixed-mana",
        "printed-combat",
        "targeted-spells",
    ] {
        let source = fs::read_to_string(root.join(format!("{name}.jsonl")))?;
        let cards = source
            .lines()
            .map(|line| compiler.compile_json_line(line, &ruleset))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|coverage| format!("{coverage:?}"))?;
        let evidence = draft_evidence(&cards)?;
        let artifact = compiler.compile_cardpack_artifact(&source, &evidence)?;
        retain(
            &root.join(format!("{name}.evidence")),
            evidence.to_text().as_bytes(),
            check,
        )?;
        retain(&root.join(format!("{name}.vzc")), &artifact, check)?;
        if name == "targeted-spells" {
            let path = root.join("root-budget-428-observation.txt");
            let snapshot = fs::read_to_string(&path)?;
            let start = snapshot
                .find("    cardpack_hash: Hash256(\n")
                .ok_or("missing snapshot content pin")?;
            let end = start
                + snapshot[start..]
                    .find("    ),\n")
                    .ok_or("unterminated snapshot content pin")?
                + "    ),\n".len();
            let mut pin = String::from("    cardpack_hash: Hash256(\n        [\n");
            for byte in vizier_content_magic_compiler::artifact_hash(&artifact).0 {
                writeln!(pin, "            {byte},")?;
            }
            pin.push_str("        ],\n    ),\n");
            let refreshed = format!("{}{}{}", &snapshot[..start], pin, &snapshot[end..]);
            retain(&path, refreshed.as_bytes(), check)?;
        }
    }
    Ok(())
}
