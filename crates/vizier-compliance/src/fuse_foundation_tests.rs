//! Fuse reuses typed face, mode, target and payment continuations. Each case
//! checks native replay, both serialized recipients and independent roots.
use crate::{CaseCategory, CasePackCompiler, ExecutionPath};

fn sources() -> String {
    format!(
        "{}{}",
        include_str!("../../../fixtures/cards/fuse-foundation.jsonl"),
        include_str!("../../../fixtures/cards/fuse-exemplars.jsonl")
    )
}

fn run(slug: &str) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let relative = if slug.starts_with("sets/") {
        slug.to_owned()
    } else {
        format!("foundation/02-casting/fuse-{slug}")
    };
    let source = std::fs::read_to_string(root.join(format!("{relative}.mtg"))).unwrap();
    let expected = std::fs::read_to_string(root.join(format!("{relative}.check"))).unwrap();
    run_source(slug, &source, &expected);
}

fn run_source(slug: &str, source: &str, expected: &str) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler =
        COMPILER.get_or_init(|| CasePackCompiler::for_oracle_sources(&sources()).unwrap());
    let parsed = crate::parse_input(source, slug).unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let category = if expected.starts_with("illegal;") {
        CaseCategory::Illegal
    } else {
        CaseCategory::Legal
    };
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let mut selected_input = input.clone();
        if path == ExecutionPath::Native
            && let Some(header) = selected_input.header.as_mut()
        {
            header
                .tags
                .retain(|tag| tag != "boundary:recipient-root-order");
        }
        let result = match crate::execute_fixture_with_path(
            crate::build_fixture(&selected_input, pack.clone()).unwrap(),
            &selected_input,
            path,
        ) {
            Ok(result) => result,
            Err(error)
                if path == ExecutionPath::PlayerView
                    && category == CaseCategory::Illegal
                    && error.kind() == crate::ComplianceErrorKind::RecipientRejected =>
            {
                continue;
            }
            Err(error) => panic!("{slug} {path:?}: {error:?}"),
        };
        assert_eq!(
            result.report.category, category,
            "{slug} {path:?}: {:?}",
            result.report
        );
        if category == CaseCategory::Legal {
            assert!(result.report.replay_checked);
            let text =
                crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
            for assertion in expected
                .lines()
                .filter(|line| !line.trim().is_empty() && *line != "legal;")
            {
                assert!(
                    text.lines().any(|line| line.trim() == assertion.trim()),
                    "{slug} {path:?}: missing {assertion}\n{text}"
                );
            }
            observations.push(text);
        }
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1], "{slug}");
    }
}

macro_rules! proof {
    ($name:ident, $slug:literal) => {
        fn $name() {
            run($slug);
        }
    };
}
proof!(both, "both");
proof!(left, "left");
proof!(right, "right");
proof!(targeted, "targeted");
proof!(mass, "mass");
proof!(without_keyword, "without-keyword");
proof!(combined_cost, "combined-cost");
// The public printed counterpart proves the outside-hand rule from exile.
// Keep the distinct library permission route until a printed provider is available.
#[test]
fn library_both() {
    run_source(
        "library-both",
        include_str!("testdata/fuse-library-both.mtg"),
        include_str!("testdata/fuse-library-both.check"),
    );
}
// The public printed counterpart proves the outside-hand rule from exile.
// Keep the distinct library permission route until a printed provider is available.
#[test]
fn library_left() {
    run_source(
        "library-left",
        include_str!("testdata/fuse-library-left.mtg"),
        include_str!("testdata/fuse-library-left.check"),
    );
}
proof!(sorcery, "sorcery");
proof!(sorcery_timing, "sorcery-timing");
proof!(expires, "expires");
proof!(one_spell, "one-spell");
proof!(partial_target, "partial-target");
proof!(all_targets, "all-targets");
proof!(wear_tear, "sets/DGM/wear-tear");
proof!(protect_serve, "sets/DGM/protect-serve");
proof!(profit_loss, "sets/DGM/profit-loss");

proof!(order, "order");
proof!(no_midspell_sba, "no-midspell-sba");

pub(crate) fn assert_half_selection() {
    both();
    left();
    right();
    without_keyword();
    wear_tear();
}

pub(crate) fn assert_targeted_bodies() {
    targeted();
    protect_serve();
    order();
    no_midspell_sba();
}

pub(crate) fn assert_mass_and_target_legality() {
    mass();
    profit_loss();
    partial_target();
    all_targets();
}

pub(crate) fn assert_cast_and_expiry() {
    one_spell();
    expires();
}

pub(crate) fn assert_cast_boundaries() {
    combined_cost();
    library_both();
    library_left();
    sorcery();
    sorcery_timing();
}
