//! Escape assertions are invoked by the accepted casting and cost test hooks.
use crate::ExecutionPath;
type Run = dyn FnMut(&[u8], &str, ExecutionPath) -> crate::AdapterResult;

fn compare(slugs: &[&str], expected: u8, run: &mut Run) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    for slug in slugs {
        let relative = format!("compliance/cases/foundation/02-casting/escape-{slug}.mtg");
        let source = std::fs::read(root.join(&relative)).unwrap();
        let native = run(&source, &relative, ExecutionPath::Native);
        assert_eq!(
            native.code,
            expected,
            "native {slug}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            expected,
            "recipient {slug}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected == 0 {
            assert_eq!(recipient.output, native.output, "{slug}");
        }
    }
}

pub(crate) fn escape_cases_agree_through_serialized_player_views_and_independent_roots(
    run: &mut Run,
) {
    compare(&["repeat", "countered"], 0, run);
}

pub(crate) fn escape_cost_variants_agree_through_player_view(run: &mut Run) {
    compare(&["normal", "creature"], 0, run);
}

pub(crate) fn escape_rejections_agree_through_player_view(run: &mut Run) {
    compare(
        &[
            "self-rejected",
            "foreign-rejected",
            "duplicate-rejected",
            "insufficient",
            "near-miss",
            "timing",
        ],
        1,
        run,
    );
}
