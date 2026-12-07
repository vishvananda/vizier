//! Recipient impact: a new typed selector reads the sacrificed Aura's attachment
//! and the current or last-known host's creature types. `kinship` owns type
//! intersection; `query_context_runtime` owns exact attachment information.
//! These positive and negative foundation fixtures exercise both recipients at
//! initial state, payment, departure, resolution and cleanup, using the adapter's
//! wire view round trip, independent roots and issued action/payment handles.
//! Positive IDs: `foundation.effects.attached_type_pump_departed_host`,
//! `foundation.effects.attached_type_pump_typeless_host`,
//! `foundation.effects.attached_type_pump_expires`,
//! `foundation.effects.attached_type_pump_locked_set`, and
//! `foundation.effects.granted_keyword_sacrifice_expires`, and
//! `foundation.effects.granted_keyword_sacrifice_self`.
//! Negative IDs: `foundation.effects.granted_keyword_sacrifice_ground_block`
//! and `foundation.effects.granted_keyword_sacrifice_opponent`.
//! Publication admission is unverified without a source-bound report from the
//! unified integration checkout.

macro_rules! pair {
    ($name:literal) => {
        (
            include_bytes!(concat!(
                "../../../compliance/cases/foundation/05-effects/",
                $name,
                ".mtg"
            ))
            .as_slice(),
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/",
                $name,
                ".check"
            )),
        )
    };
}
pub(super) fn assert_type_boundaries() {
    run(&[
        pair!("attached-type-pump-departed-host"),
        pair!("attached-type-pump-typeless-host"),
        pair!("attached-type-pump-locked-set"),
    ]);
}

pub(super) fn assert_keyword_cost_boundaries() {
    run(&[
        pair!("attached-type-pump-expires"),
        pair!("granted-keyword-sacrifice-ground-block"),
        pair!("granted-keyword-sacrifice-opponent"),
        pair!("granted-keyword-sacrifice-expires"),
        (
            include_bytes!("testdata/granted-keyword-sacrifice-expires-original.mtg").as_slice(),
            include_str!("testdata/granted-keyword-sacrifice-expires-original.check"),
        ),
        pair!("granted-keyword-sacrifice-self"),
    ]);
}

fn run(cases: &[(&[u8], &str)]) {
    let sources = cases.iter().map(|(source, _)| *source).collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for &(source, check) in cases {
        let negative = check.trim() == "illegal;";
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source, "attached-type-and-granted-sacrifice", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(
                result.code,
                u8::from(negative),
                "{path:?}: {output}\n{}",
                String::from_utf8_lossy(source)
            );
            if negative {
                assert_ne!(output.trim(), "no_priority", "negative must reach its rule");
            } else {
                for fact in check.lines().filter(|line| !line.is_empty()) {
                    assert!(
                        output.lines().any(|line| line == fact),
                        "{path:?}: missing {fact}\n{output}"
                    );
                }
            }
        }
    }
}
