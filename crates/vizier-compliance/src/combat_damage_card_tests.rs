use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! case_source {
    ($path:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/",
            $path,
            ".mtg"
        ))
    };
}

pub(super) fn rejects_noncombat_targets(compiler: &CasePackCompiler) {
    let sources = [
        ("Cosmium Blast", case_source!("LCI/cosmium-blast")),
        ("Divine Arrow", case_source!("WAR/divine-arrow")),
        ("Gideon's Reproach", case_source!("BFZ/gideon-s-reproach")),
        ("Hamato Ninpō", case_source!("TMC/hamato-ninpo")),
        (
            "Wanderer's Intervention",
            case_source!("NEO/wanderer-s-intervention"),
        ),
        ("Arrows of Justice", case_source!("GTC/arrows-of-justice")),
    ];
    let names = sources
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect::<Vec<_>>();
    // The six fixtures have identical creature facts. Normalize only their
    // display names so one admitted pack can serve every Oracle spell.
    let first = sources[0].1.replace(
        &format!("Generic {}", sources[0].0),
        "Generic Combat Damage",
    );
    let parsed = parse_input(&first, "combat-damage.mtg").unwrap();
    let definitions = parsed.definitions.clone();
    let pack = compiler
        .compile_with_candidate_names(&definitions, &parsed.overlay_hash, &names)
        .unwrap();
    for (name, source) in sources {
        let source = source.replace(&format!("Generic {name}"), "Generic Combat Damage");
        for target in ["$attacker", "$bystander", "B"] {
            let source = source.replace(
                "targeting $attacker hold",
                &format!("targeting {target} hold"),
            );
            let parsed = parse_input(&source, "combat-damage.mtg").unwrap();
            assert_eq!(parsed.definitions, definitions);
            let input = elaborate_input(parsed, &pack).unwrap();
            let fixture = build_fixture(&input, pack.clone()).unwrap();
            let executed = execute_fixture(fixture, &input).unwrap();
            let legal = target == "$attacker";
            assert_eq!(
                executed.report.category,
                if legal {
                    CaseCategory::Legal
                } else {
                    CaseCategory::Illegal
                },
                "{name}: {target}"
            );
            // The rejected command must be the attempted cast, after all combat
            // setup succeeds; another setup rejection cannot prove targeting.
            assert_eq!(
                executed.report.outcomes.len(),
                input.actions.len() - usize::from(!legal),
                "{name}: {target}"
            );
            let outcomes = &executed.report.outcomes;
            assert!(
                outcomes[..outcomes.len() - 1]
                    .iter()
                    .all(|o| o.result() == proto::ActionResult::Committed)
            );
            assert_eq!(
                outcomes.last().unwrap().result(),
                if legal {
                    proto::ActionResult::Committed
                } else {
                    proto::ActionResult::Rejected
                }
            );
            if legal {
                assert!(executed.report.replay_checked);
            }
        }
    }
}
