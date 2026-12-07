//! Recipient impact: `SecondMainPhase` composes the canonical tapped-source
//! trigger guard with life/counters, manifest dread and `RegionCardSelection`.
//! The latter now accepts hand-to-battlefield selection. Every generic case
//! executes both paths; recipient execution round-trips both `PlayerView` values and
//! independently rebuilds their roots at initialization, trigger placement,
//! pending choices, zone changes and resolution. Native checkpoints retain
//! the issued continuation and replay. Near misses prove first-main, current
//! controller, initial untapped state and the resolution-time intervening if.
use crate::ExecutionPath;

pub(crate) fn assert_survival_foundation() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/06-triggers"
    ));
    let slugs = [
        "phase-and-controller",
        "first-main-near-miss",
        "intervening-recheck",
        "late-tap-near-miss",
        "target-counter",
        "manifest-dread",
        "optional-permanent",
        "decline-permanent",
        "manifest-noncreature",
        "no-eligible-permanent",
    ];
    let sources = slugs
        .iter()
        .map(|slug| std::fs::read(root.join(format!("survival-{slug}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    let references = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&references).unwrap();
    for (slug, source) in slugs.into_iter().zip(sources) {
        let name = format!("survival-{slug}.mtg");
        let native = execute(&source, &name, ExecutionPath::Native);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let check = std::fs::read_to_string(root.join(format!("survival-{slug}.check"))).unwrap();
        let output = String::from_utf8_lossy(&native.output);
        for expected in check.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.lines().any(|line| line == expected),
                "{name}: missing {expected}\n{output}"
            );
        }
        let recipient = execute(&source, &name, ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "PlayerView {name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(
            recipient.output, native.output,
            "paired observations {name}"
        );
    }
}
