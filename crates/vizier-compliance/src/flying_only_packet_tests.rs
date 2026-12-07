//! Recipient impact: these cards compose existing Flying and `CanBlockOnlyFlying`
//! shapes owned by `compiler_static_flying_only` and `game/block_oracle`. Positive
//! `foundation.combat.flying-only-flyer-blocks-flyer` and negative
//! `foundation.combat.flying-only-rejects-reach-attacker` cover the restriction;
//! `foundation.combat.reach_blocks_flying` and
//! `foundation.combat.flying_rejects_ground_blocker` cover evasion. Tests below
//! exercise initial views, issued combat actions, resolution and departure for
//! both recipients through the adapter's wire and independent-root checks.
//! Unified integration recipient admission remains unverified by this local proof.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CASES: [(&str, &str); 8] = [
    (
        "Stratozeppelid",
        include_str!("../../../compliance/cases/sets/GPT/stratozeppelid.mtg"),
    ),
    (
        "Belbe's Percher",
        include_str!("../../../compliance/cases/sets/NEM/belbe-s-percher.mtg"),
    ),
    (
        "Welkin Tern",
        include_str!("../../../compliance/cases/sets/ZEN/welkin-tern.mtg"),
    ),
    (
        "Cloud Djinn",
        include_str!("../../../compliance/cases/sets/WTH/cloud-djinn.mtg"),
    ),
    (
        "Skywinder Drake",
        include_str!("../../../compliance/cases/sets/M12/skywinder-drake.mtg"),
    ),
    (
        "Hoverguard Observer",
        include_str!("../../../compliance/cases/sets/DST/hoverguard-observer.mtg"),
    ),
    (
        "Vaporkin",
        include_str!("../../../compliance/cases/sets/THS/vaporkin.mtg"),
    ),
    (
        "Cloud Sprite",
        include_str!("../../../compliance/cases/sets/MMQ/cloud-sprite.mtg"),
    ),
];

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        let mut names: Vec<_> = CASES.iter().map(|(name, _)| *name).collect();
        names.extend([
            "Silent Observer",
            "Tormented Angel",
            "Fortress Crab",
            "Giant Spider",
            "Island",
            "Mountain",
            "Forest",
            "Swamp",
            "Plains",
        ]);
        CasePackCompiler::for_named_cards(&names).expect("assigned Oracle cards")
    })
}

fn run(source: &str, path: ExecutionPath, legal: bool) -> String {
    let parsed = parse_input(source, "flying-only-packet.mtg").expect("parse");
    let pack = compiler().compile_fixture(&parsed).expect("compile");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let result: ExecutedFixture = execute_fixture_with_path(fixture, &input, path)
        .unwrap_or_else(|error| panic!("{path:?}: {error:?}\n{source}"));
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{path:?}: {:?}\n{source}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let preceding = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..preceding].iter().all(|outcome| {
            matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )
        }),
        "{path:?}: {:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        if path == ExecutionPath::Native {
            assert_eq!(result.report.diagnostic.as_deref(), Some("illegal_blocker"));
        }
    }
    serialize_observation(&observe(&result, &input).expect("observe")).expect("facts")
}

fn combat(source: &str, reach: bool, subject_blocks: bool) -> String {
    let (witness, alias, actions) = if subject_blocks {
        (
            "Silent Observer",
            "$flying_attacker",
            "A attack [$flying_attacker] at B hold; B block [$blocker -> $flying_attacker];",
        )
    } else {
        (
            "Tormented Angel",
            "$flying_blocker",
            "A attack [$attacker] at B hold; B block [$flying_blocker -> $attacker];",
        )
    };
    let declaration = format!("card \"{witness}\" as {alias} {{ counters = {{\"+0/+1\": 5}};");
    let replacement = if reach {
        format!("card \"Giant Spider\" as {alias} {{ counters = {{\"-1/-1\": 1, \"+0/+1\": 7}};")
    } else {
        format!("card \"Fortress Crab\" as {alias} {{ counters = {{\"+0/+1\": 4}};")
    };
    let header = source.split_once("actions {").unwrap().0;
    assert!(header.contains(&declaration), "missing witness {alias}");
    format!(
        "{}actions {{ {actions} }}",
        header.replace(&declaration, &replacement)
    )
}

pub(crate) fn assigned_flying_combat_agrees_through_both_boundaries() {
    for (_, source) in CASES {
        assert_eq!(
            run(source, ExecutionPath::Native, true),
            run(source, ExecutionPath::PlayerView, true)
        );
    }
}

pub(crate) fn assigned_blockers_reject_ground_and_reach_attackers() {
    for (_, source) in CASES {
        for reach in [false, true] {
            let source = combat(source, reach, true);
            for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
                run(&source, path, false);
            }
        }
    }
}

pub(crate) fn assigned_flyers_reject_ground_blockers() {
    for (_, source) in CASES {
        let source = combat(source, false, false);
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            run(&source, path, false);
        }
    }
}

pub(crate) fn assigned_flyers_allow_reach_blockers() {
    for (_, source) in CASES {
        let source = combat(source, true, false);
        assert_eq!(
            run(&source, ExecutionPath::Native, true),
            run(&source, ExecutionPath::PlayerView, true)
        );
    }
}

#[test]
fn old_self_name_blocking_wording_works_on_both_paths() {
    crate::commander_foundation_tests::run_using(
        compiler(),
        include_str!("testdata/flying-only-named-source-original.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/03-combat/flying-only-named-source-blocks-flyer.check"
        ),
    );
}

mod additional_cards {
    //! Packet review: all eight Oracle cards compose existing Flying and
    //! `CanBlockOnlyFlying` restrictions owned by `compiler_static_flying_only` and
    //! `game/combat`. Stormcloud Djinn composes `compiler_activated_self_characteristics`'
    //! existing source pump and ability-controller damage actions. No new shape.
    //! Positive proof: each canonical set case and foundation.combat.flying-only-flyer-blocks-flyer.
    //! Negative proof: foundation.combat.flying-only-rejects-ground,
    //! foundation.combat.flying-only-rejects-reach-attacker and the catalog mutations below.
    //! Initial views, payment and resolution recipient support remain unverified on
    //! this worker base; native observations and replay do not establish admission.

    use crate::{
        CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
        parse_input, serialize_observation,
    };
    use vizier_protocol::vizier::test::compliance::v1::ActionResult;

    const ZEPPELIN: &str = include_str!("testdata/sets-NEM-stronghold-zeppelin-mutation.mtg");
    const AIRSHIP: &str = include_str!("testdata/sets-MMQ-rishadan-airship-mutation.mtg");
    const CLOUD: &str = include_str!("testdata/sets-POR-cloud-spirit-mutation.mtg");
    const HAUNTER: &str = include_str!("testdata/sets-EMN-tattered-haunter-mutation.mtg");
    const WANDERLIGHT: &str = include_str!("testdata/sets-VOW-wanderlight-spirit-mutation.mtg");
    const SKYWHALE: &str = include_str!("testdata/sets-KLD-long-finned-skywhale-mutation.mtg");
    const DRAKE: &str = include_str!("testdata/sets-AVR-scrapskin-drake-mutation.mtg");
    const DJINN: &str = include_str!("testdata/sets-TSP-stormcloud-djinn-mutation.mtg");

    fn run(source: &str, category: CaseCategory) -> String {
        static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
        let compiler = COMPILER.get_or_init(|| {
            CasePackCompiler::for_named_cards(&[
                "Stronghold Zeppelin",
                "Rishadan Airship",
                "Cloud Spirit",
                "Tattered Haunter",
                "Wanderlight Spirit",
                "Long-Finned Skywhale",
                "Scrapskin Drake",
                "Stormcloud Djinn",
                "Silent Observer",
                "Aven Envoy",
                "Fortress Crab",
                "Giant Spider",
                "Grappling Sundew",
                "Murder",
                "Island",
                "Mountain",
                "Forest",
                "Plains",
                "Swamp",
            ])
            .unwrap()
        });
        let parsed = parse_input(source, "flying-only-packet.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut fixture = build_fixture(&input, pack).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let executed = execute_fixture(fixture, &input).unwrap();
        assert_eq!(
            executed.report.category, category,
            "{:?}\n{source}",
            executed.report
        );
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            executed.report
        );
        let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
        assert!(
            executed.report.outcomes[..preceding].iter().all(|outcome| {
                matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )
            }),
            "{:?}",
            executed.report
        );
        if category == CaseCategory::Illegal {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
            return String::new();
        }
        assert!(executed.report.replay_checked);
        serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
    }

    fn facts(actual: &str, expected: &str) {
        for fact in expected.lines().filter(|line| !line.is_empty()) {
            assert!(
                actual.lines().any(|line| line == fact),
                "missing {fact}: {actual}"
            );
        }
    }

    fn actions(source: &str, body: &str) -> String {
        format!(
            "{}actions {{ {body} }}",
            source.split_once("actions {").unwrap().0
        )
    }

    fn replace_witness(source: &str, alias: &str, old_card: &str, new_card: &str) -> String {
        let declaration = format!("card \"{old_card}\" as {alias} ");
        assert!(source.contains(&declaration), "missing witness {alias}");
        source.replace(&declaration, &format!("card \"{new_card}\" as {alias} "))
    }

    fn combat(source: &str, expected: &str, djinn: bool) {
        facts(&run(source, CaseCategory::Legal), expected);
        let blocks = actions(
            source,
            "A attack [$flyer] at B hold; B block [$blocker -> $flyer];",
        );
        run(&blocks, CaseCategory::Legal);
        let flyer = if djinn {
            "Silent Observer"
        } else {
            "Aven Envoy"
        };
        for ground_attacker in ["Fortress Crab", "Giant Spider"] {
            run(
                &replace_witness(&blocks, "$flyer", flyer, ground_attacker),
                CaseCategory::Illegal,
            );
        }
        let (attacker, blocker, witness) = if djinn {
            ("$djinn", "$damage_target", "Aven Envoy")
        } else {
            ("$attacker", "$reacher", "Grappling Sundew")
        };
        let attacks = actions(
            source,
            &format!("A attack [{attacker}] at B hold; B block [{blocker} -> {attacker}];"),
        );
        for legal_blocker in ["Aven Envoy", "Grappling Sundew"] {
            run(
                &replace_witness(&attacks, blocker, witness, legal_blocker),
                CaseCategory::Legal,
            );
        }
        run(
            &replace_witness(&attacks, blocker, witness, "Fortress Crab"),
            CaseCategory::Illegal,
        );
    }

    fn stronghold_zeppelin_oracle_combat() {
        combat(
            ZEPPELIN,
            include_str!("testdata/sets-NEM-stronghold-zeppelin-mutation.check"),
            false,
        );
    }

    fn rishadan_airship_oracle_combat() {
        combat(
            AIRSHIP,
            include_str!("testdata/sets-MMQ-rishadan-airship-mutation.check"),
            false,
        );
    }

    fn cloud_spirit_oracle_combat() {
        combat(
            CLOUD,
            include_str!("testdata/sets-POR-cloud-spirit-mutation.check"),
            false,
        );
    }

    fn tattered_haunter_oracle_combat() {
        combat(
            HAUNTER,
            include_str!("testdata/sets-EMN-tattered-haunter-mutation.check"),
            false,
        );
    }

    fn wanderlight_spirit_oracle_combat() {
        combat(
            WANDERLIGHT,
            include_str!("testdata/sets-VOW-wanderlight-spirit-mutation.check"),
            false,
        );
    }

    fn long_finned_skywhale_oracle_combat() {
        combat(
            SKYWHALE,
            include_str!("testdata/sets-KLD-long-finned-skywhale-mutation.check"),
            false,
        );
    }

    fn scrapskin_drake_oracle_combat() {
        combat(
            DRAKE,
            include_str!("testdata/sets-AVR-scrapskin-drake-mutation.check"),
            false,
        );
    }

    fn stormcloud_djinn_oracle_combat() {
        combat(
            DJINN,
            include_str!("testdata/sets-TSP-stormcloud-djinn-mutation.check"),
            true,
        );
    }

    pub(crate) fn djinn_repetition_payment_and_controller_damage() {
        let twice = actions(
            DJINN,
            "A activate $djinn ability printed 3; A activate $djinn ability printed 3;",
        );
        facts(
            &run(&twice, CaseCategory::Legal),
            "$djinn.power = 7;\n$djinn.toughness = 3;\n$djinn.tapped = false;\n$idle.power = 3;\nA.life = 18;\nB.life = 20;",
        );
        let once = actions(DJINN, "A activate $djinn ability printed 3;");
        for mana in ["red: 1", "blue: 2", "red: 1, blue: 1"] {
            run(&once.replace("red: 4", mana), CaseCategory::Illegal);
        }
        let exhausted = actions(
            DJINN,
            "A activate $djinn ability printed 3; A activate $djinn ability printed 3; A activate $djinn ability printed 3;",
        );
        run(&exhausted, CaseCategory::Illegal);
        let controlled = actions(
            &DJINN.replace("mana A =", "mana B =").replace(
                "card \"Stormcloud Djinn\" as $djinn { owner = A; controller = A;",
                "card \"Stormcloud Djinn\" as $djinn { owner = A; controller = B;",
            ),
            "A pass priority; B activate $djinn ability printed 3;",
        );
        facts(
            &run(&controlled, CaseCategory::Legal),
            "$djinn.power = 5;\n$djinn.toughness = 3;\nA.life = 20;\nB.life = 19;",
        );
    }

    pub(crate) fn djinn_pending_activations_survive_source_departure() {
        let stacked = actions(
            DJINN,
            "A activate $djinn ability printed 3 hold; A activate $djinn ability printed 3;",
        );
        facts(
            &run(&stacked, CaseCategory::Legal),
            "$djinn.power = 7;\nA.life = 18;",
        );
        let removal = DJINN.replace("state {", "state { mana B = { black: 2, colorless: 1 };");
        let removed = actions(
            &removal,
            "A activate $djinn ability printed 3 hold; A pass priority; B cast \"Murder\" as $removal targeting $djinn;",
        );
        facts(
            &run(&removed, CaseCategory::Legal),
            "$djinn.zone = A.graveyard;\n$idle.power = 3;\nA.life = 19;\nB.life = 20;\nstack.objects = [];",
        );
    }

    pub(crate) fn catalog_oracle_combat() {
        stronghold_zeppelin_oracle_combat();
        rishadan_airship_oracle_combat();
        cloud_spirit_oracle_combat();
        tattered_haunter_oracle_combat();
        wanderlight_spirit_oracle_combat();
        long_finned_skywhale_oracle_combat();
        scrapskin_drake_oracle_combat();
        stormcloud_djinn_oracle_combat();
    }
}

pub(crate) use additional_cards::{
    catalog_oracle_combat, djinn_pending_activations_survive_source_departure,
    djinn_repetition_payment_and_controller_damage,
};
