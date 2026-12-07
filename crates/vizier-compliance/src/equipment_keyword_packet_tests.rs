//! Packet review: these cards compose the existing `compiler_equip` and
//! `compiler_static/attached_characteristics` shapes. No recipient representation
//! changes. Native positive and negative evidence below exercises costs, target
//! control, timing, attachment movement and keyword grants. `PlayerView` admission
//! remains unverified pending a source-bound unified integration report.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const MASK: &str = include_str!("testdata/mask-of-avacyn-legacy.mtg");
const CLOAK: &str = include_str!("testdata/chitinous-cloak-probe.mtg");
const BOW: &str = include_str!("testdata/short-bow-probe.mtg");
const LONGBOW: &str = include_str!("testdata/ranger-s-longbow-probe.mtg");
const NET: &str = include_str!("testdata/spidersilk-net-probe.mtg");
const SLEDGE: &str = include_str!("testdata/behemoth-sledge-probe.mtg");
const HAMMER: &str = include_str!("testdata/loxodon-warhammer-probe.mtg");
const PLATE: &str = include_str!("testdata/brawler-s-plate-probe.mtg");
const EQUIP: &str = "A activate $equipment ability printed 2 targeting $creature;";
const CASES: [(&str, u32, i32, i32); 8] = [
    (MASK, 3, 3, 4),
    (CLOAK, 3, 4, 4),
    (BOW, 1, 3, 3),
    (LONGBOW, 3, 4, 3),
    (NET, 2, 2, 4),
    (SLEDGE, 3, 4, 4),
    (HAMMER, 3, 5, 2),
    (PLATE, 4, 4, 4),
];

fn session() -> impl FnMut(&str, &str, bool) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Mask of Avacyn",
            "Chitinous Cloak",
            "Short Bow",
            "Ranger's Longbow",
            "Spidersilk Net",
            "Behemoth Sledge",
            "Loxodon Warhammer",
            "Brawler's Plate",
            "Grizzly Bears",
            "Smelt",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .expect("assigned Oracle cards")
    });
    let mut packs = std::collections::BTreeMap::new();
    move |source, actions, legal| {
        let prefix = source.split_once("actions {").expect("case actions").0;
        let source = format!("{prefix}actions {{ {actions} }}");
        let parsed = parse_input(&source, "equipment-counterexample.mtg").expect("parse");
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).expect("compile"))
            .clone();
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let executed = execute_fixture(build_fixture(&input, pack).expect("fixture"), &input)
            .expect("execute");
        assert_eq!(
            executed.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{actions}: {:?}",
            executed.report
        );
        // A negative test proves its final attempted action, not a failed setup.
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
        let preceding = input.actions.len() - usize::from(!legal);
        assert!(executed.report.outcomes[..preceding].iter().all(|outcome| {
            matches!(
                outcome.result(),
                ActionResult::Committed | ActionResult::Suspended
            )
        }));
        if legal {
            assert!(executed.report.replay_checked);
            serialize_observation(&observe(&executed, &input).expect("observe")).expect("facts")
        } else {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
            String::new()
        }
    }
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn extra_creature(source: &str, controller: &str) -> String {
    source.replace(
        "  mana A =",
        &format!(
            "  card \"Grizzly Bears\" as $other {{ owner = {controller}; controller = {controller}; zone = battlefield; }}\n  mana A ="
        ),
    )
}

pub(crate) fn bonuses_follow_repeated_equip_and_source_departure() {
    let mut run = session();
    for (source, cost, power, toughness) in CASES {
        facts(
            &run(source, "A attack [] at B;", true),
            &["$creature.power = 2;", "$creature.toughness = 2;"],
        );
        facts(
            &run(source, EQUIP, true),
            &[
                &format!("$creature.power = {power};"),
                &format!("$creature.toughness = {toughness};"),
            ],
        );
        let source = extra_creature(source, "A").replace(
            &format!("colorless: {cost}"),
            &format!("colorless: {}", cost * 3),
        );
        let actions =
            format!("{EQUIP} {EQUIP} A activate $equipment ability printed 2 targeting $other;");
        facts(
            &run(&source, &actions, true),
            &[
                "$creature.power = 2;",
                "$creature.toughness = 2;",
                &format!("$other.power = {power};"),
                &format!("$other.toughness = {toughness};"),
            ],
        );
        let source = source.replace("mana A = {", "mana A = { red: 1,");
        facts(
            &run(
                &source,
                &format!("{EQUIP} A cast \"Smelt\" as $destroy targeting $equipment;"),
                true,
            ),
            &[
                "$equipment.zone = A.graveyard;",
                "$creature.power = 2;",
                "$creature.toughness = 2;",
            ],
        );
    }
}

pub(crate) fn equip_requires_exact_payment_controlled_creature_and_sorcery_timing() {
    let mut run = session();
    for (source, cost, _, _) in CASES {
        let short = source.replace(
            &format!("colorless: {cost}"),
            &format!("colorless: {}", cost - 1),
        );
        run(&short, EQUIP, false);
        let opponent = extra_creature(source, "B");
        run(
            &opponent,
            "A activate $equipment ability printed 2 targeting $other;",
            false,
        );
        run(
            source,
            "A activate $equipment ability printed 2 targeting $equipment;",
            false,
        );
        run(
            source,
            "A attack [] at B hold; A activate $equipment ability printed 2 targeting $creature;",
            false,
        );
        let pending = source.replace(
            &format!("colorless: {cost}"),
            &format!("colorless: {}", cost * 2),
        );
        run(
            &pending,
            &format!("{} {EQUIP}", EQUIP.replace(';', " hold;")),
            false,
        );
    }
}

pub(crate) fn reach_and_vigilance_are_granted_only_while_attached() {
    let mut run = session();
    for source in [BOW, LONGBOW, NET] {
        let actions = source
            .split_once("actions {")
            .unwrap()
            .1
            .trim_end()
            .trim_end_matches('}');
        run(source, actions, true);
        run(source, &actions.replace(EQUIP, ""), false);
    }
    facts(
        &run(BOW, &format!("{EQUIP} A attack [$creature] at B;"), true),
        &["$creature.tapped = false;", "B.life = 17;"],
    );
    let plain = run(BOW, "A attack [$creature] at B;", true);
    facts(&plain, &["$creature.tapped = true;", "B.life = 18;"]);
}

pub(crate) fn menace_rejects_one_blocker_and_allows_two() {
    let mut run = session();
    let attack = format!("{EQUIP} A attack [$creature] at B hold;");
    run(
        CLOAK,
        &format!("{attack} B block [$blocker_one -> $creature];"),
        false,
    );
    facts(
        &run(
            CLOAK,
            &format!("{attack} B block [$blocker_one -> $creature, $blocker_two -> $creature];"),
            true,
        ),
        &[
            "$creature.power = 4;",
            "$creature.toughness = 4;",
            "B.life = 20;",
        ],
    );
    run(
        CLOAK,
        "A attack [$creature] at B hold; B block [$blocker_one -> $creature];",
        true,
    );
}

pub(crate) fn mask_hexproof_distinguishes_own_and_opposing_spells_and_abilities() {
    let mut run = session();
    facts(
        &run(MASK, EQUIP, true),
        &["$creature.power = 3;", "$creature.toughness = 4;"],
    );
    let combat = "A attack [$creature] at B hold; B block []; A pass priority;";
    run(
        MASK,
        &format!("{EQUIP} {combat} B cast @removal as $removal targeting $creature;"),
        false,
    );
    facts(
        &run(
            MASK,
            &format!("{combat} B cast @removal as $removal targeting $creature;"),
            true,
        ),
        &["$creature.zone = A.graveyard;"],
    );
    facts(
        &run(
            MASK,
            &format!("{EQUIP} A cast @removal as $removal targeting $creature;"),
            true,
        ),
        &[
            "$creature.zone = A.graveyard;",
            "$equipment.zone = battlefield;",
        ],
    );
    let source = MASK.replace("\n}\n\nstate {", "\n  card @pinger {\n    name = \"Generic Mask Targeting Artifact\"; types = [artifact];\n    abilities { activated deal_damage target 1 { mana_cost = []; taps_source = true; } }\n  }\n}\n\nstate {")
        .replace("  mana A =", "  card @pinger as $pinger { owner = B; controller = B; zone = battlefield; }\n  mana A =");
    run(
        &source,
        &format!("{EQUIP} {combat} B activate $pinger ability printed 1 targeting $creature;"),
        false,
    );
    facts(
        &run(
            &source,
            &format!("{combat} B activate $pinger ability printed 1 targeting $creature;"),
            true,
        ),
        &["$creature.damage = 1;"],
    );
    let own = source.replace("owner = B; controller = B;", "owner = A; controller = A;");
    facts(
        &run(
            &own,
            &format!("{EQUIP} A activate $pinger ability printed 1 targeting $creature;"),
            true,
        ),
        &["$creature.damage = 1;"],
    );
}
