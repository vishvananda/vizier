//! Review: the eight assigned set cases compose existing token creation,
//! hybrid/discard payments, bounded library search, combat landwalk and the
//! mana/next-untap restriction owners. No representation or recipient mapping
//! changes. Set cases observe resolution, zone departure, shuffle and untap;
//! this counterexample exercises the block decision with and without a Swamp.
//! Positive IDs: set.STX.elemental-masterpiece, set.MMQ.cateran-slaver,
//! set.CHK.cloudcrest-lake, set.CHK.lantern-lit-graveyard,
//! set.CHK.pinecrest-ridge, set.CHK.tranquil-garden, set.CHK.waterveil-cavern,
//! set.TMP.vec-townships. Existing owners include vizier-magic's `token_creation`
//! and `mana_next_untap` hooks. Negative proof IDs include
//! `foundation.combat.swampwalk_rejects_colorless_reach_blocker`,
//! foundation.effects.bounded-recruitment.too-expensive,
//! foundation.effects.bounded-recruitment.wrong-subtype,
//! foundation.effects.bounded-recruitment.nonpermanent,
//! `foundation.mana.colored_hybrid_near_miss`. No new suspension or view shape.
//! The accepted landwalk test runs these exact sources and their assertions
//! through `Native` and `PlayerView` in one compiled fixture session; it also
//! checks both explicit blocker scenarios through both execution paths.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture_with_path,
    parse_input,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

#[test]
fn cateran_slaver_swampwalk_refuses_only_the_matching_land_block() {
    let source = include_str!("../../../compliance/cases/sets/MMQ/cateran-slaver.mtg").replace(
        "A attack [$attacking_slaver] at B;\n  A pass priority; B pass priority;",
        "A attack [$attacking_slaver] at B hold;\n  B block [$reach_blocker -> $attacking_slaver];",
    );
    let compiler = CasePackCompiler::for_named_cards(&[
        "Arachnoid",
        "Cateran Slaver",
        "Forest",
        "Primeval Shambler",
        "Swamp",
        "Urza's Bauble",
    ])
    .expect("catalog compiler");
    for (source, expected) in [
        (source.clone(), CaseCategory::Illegal),
        (
            source.replace("\"Swamp\"", "\"Forest\""),
            CaseCategory::Legal,
        ),
    ] {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let parsed = parse_input(&source, "cateran-slaver-block-counterexample").unwrap();
            let pack = compiler.compile_fixture(&parsed).unwrap();
            let input = elaborate_input(parsed, &pack).unwrap();
            let executed =
                execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
                    .unwrap();
            assert_eq!(executed.report.category, expected, "{:?}", executed.report);
            assert_eq!(executed.report.outcomes.len(), input.actions.len());
            let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
            assert!(
                executed.report.outcomes[..preceding].iter().all(|outcome| {
                    matches!(
                        outcome.result(),
                        proto::ActionResult::Committed | proto::ActionResult::Suspended
                    )
                }),
                "{:?}",
                executed.report
            );
            if expected == CaseCategory::Legal {
                assert!(executed.report.replay_checked);
            }
        }
    }
}

pub(crate) fn exact_packet_cases_agree_through_player_view() {
    macro_rules! fixture {
        ($path:literal) => {
            (
                $path,
                include_bytes!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
                    .as_slice(),
                include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
            )
        };
    }
    let cases = [
        fixture!("STX/elemental-masterpiece"),
        fixture!("MMQ/cateran-slaver"),
        fixture!("CHK/cloudcrest-lake"),
        fixture!("CHK/lantern-lit-graveyard"),
        fixture!("CHK/pinecrest-ridge"),
        fixture!("CHK/tranquil-garden"),
        fixture!("CHK/waterveil-cavern"),
        fixture!("TMP/vec-townships"),
    ];
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, expected) in cases {
        let native = run(source, name, crate::ExecutionPath::Native);
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        for result in [&native, &recipient] {
            assert_eq!(
                result.code,
                0,
                "{name}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
        assert_eq!(native.output, recipient.output, "reconstructed {name}");
        let observation = String::from_utf8(native.output).unwrap();
        for fact in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            if let Some(field) = fact.strip_suffix(" = absent;") {
                let prefix = format!("{field} = ");
                assert!(
                    !observation.lines().any(|line| line.starts_with(&prefix)),
                    "{name}: expected absent {field} in {observation}"
                );
            } else {
                assert!(
                    observation.lines().any(|line| line == fact),
                    "{name}: missing {fact} in {observation}"
                );
            }
        }
    }
}
