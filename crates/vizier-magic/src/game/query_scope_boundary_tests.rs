use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn query_consumers_cannot_access_the_match_or_replace_the_flow_context() {
    let source = include_str!("query_context.rs");
    let start = source
        .find("pub(in crate::game) struct RulesQuery")
        .unwrap();
    let end = source[start..].find("\n}").unwrap() + start + 2;
    let declaration = &source[start..end];
    // Compile the production field declaration in its real module topology.
    // Unit aliases isolate visibility from the engine's dependency/build graph.
    for (field, allowed) in [("pack", true), ("state", false), ("context", false)] {
        let probe = format!(
            r"
            #![allow(dead_code)]
            mod state {{
                pub(crate) struct PaymentRecord;
            }}
            mod game {{
                mod cost_query_regions {{
                    pub(crate) struct CostQueryRegions;
                }}
                pub(crate) mod in_flight {{
                    pub(crate) struct RuleReplacementSelection;
                }}
                mod query {{
                    mod context {{
                        type MagicState = ();
                        type ObjectId = ();
                        type PlayerId = ();
                        type FlowContext<'a> = &'a ();
                        type CardPack = ();
                        type CharacteristicRules = ();
                        type TextWordSubstitution = ();
                        {declaration}
                    }}
                    pub(super) use context::RulesQuery;
                }}
                fn inspect(query: query::RulesQuery<'_>) {{ let _ = query.{field}; }}
            }}
            ",
        );
        let mut compiler =
            Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
                .args([
                    "--edition=2024",
                    "--crate-name=rules_query_field_probe",
                    "--crate-type=lib",
                    "--emit=metadata",
                    "-o",
                    "-",
                    "-",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .expect("installed Rust compiler");
        compiler
            .stdin
            .take()
            .unwrap()
            .write_all(probe.as_bytes())
            .unwrap();
        let output = compiler.wait_with_output().unwrap();
        let diagnostics = String::from_utf8(output.stderr).unwrap();
        assert_eq!(
            output.status.success(),
            allowed,
            "field {field}: {diagnostics}"
        );
        if !allowed {
            assert!(
                diagnostics.contains("E0616"),
                "field privacy error: {diagnostics}"
            );
            assert!(
                diagnostics.contains(&format!("field `{field}`")),
                "wrong field: {diagnostics}"
            );
        }
    }
}
