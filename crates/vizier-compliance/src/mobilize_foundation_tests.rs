//! Exercise printed and hypothetical mobilize proofs through both boundaries.
use crate::ExecutionPath;

#[test]
fn mobilize_proofs_agree_through_player_view_and_checkpoints() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cases = [
        root.join("../../compliance/cases/foundation/mobilize"),
        root.join("src/testdata/mobilize"),
    ]
    .iter()
    .flat_map(|dir| std::fs::read_dir(dir).unwrap())
    .map(|entry| entry.unwrap().path())
    .filter(|path| path.extension().is_some_and(|extension| extension == "mtg"))
    .collect::<Vec<_>>();
    cases.sort();
    let sources = cases
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let borrowed = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&borrowed).unwrap();
    let mut failures = Vec::new();
    for (path, source) in cases.iter().zip(&sources) {
        let native = run(source, path.to_str().unwrap(), ExecutionPath::Native);
        let recipient = run(source, path.to_str().unwrap(), ExecutionPath::PlayerView);
        let output = String::from_utf8_lossy(&native.output);
        if native.code != 0 || recipient.code != 0 || native.output != recipient.output {
            failures.push(format!(
                "{}: native={} {}; PlayerView={} {}",
                path.display(),
                native.code,
                if native.code == 0 {
                    "observations differ".to_owned()
                } else {
                    output.to_string()
                },
                recipient.code,
                String::from_utf8_lossy(&recipient.output)
            ));
            continue;
        }
        for expected in std::fs::read_to_string(path.with_extension("check"))
            .unwrap()
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            if !output.lines().any(|line| line == expected) {
                let key = expected.split(" = ").next().unwrap();
                let actual = output
                    .lines()
                    .filter(|line| {
                        line.starts_with(key)
                            || line.starts_with("turn.")
                            || line.starts_with("stack.")
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                failures.push(format!("{}: missing {expected}\n{actual}", path.display()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
