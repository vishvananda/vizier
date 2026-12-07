//! Recipient impact: these cards compose existing landwalk/protection, filtered
//! targeting, level bands, pump duration, transform and granted-upkeep payment.
//! No production representation or visibility changes. Owners are combat,
//! continuous characteristics, `compiler_granted_ability` and `resolution_payment`.
//! Foundation proof includes landwalk rejection/nonmatching-land acceptance,
//! `leveler.bands/reject_end_step`, `effects.transform_front_to_back` and
//! `turn.all_artifacts_granted_upkeep_payment`; the tests below pair their positive
//! and negative catalog compositions. Native replay is checked at each prefix.
//! Unified integration recipient admission remains unverified.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const DOCKHAND: &str = include_str!("../../../compliance/cases/sets/MH2/rishadan-dockhand.mtg");
const SEASTALKERS: &str =
    include_str!("../../../compliance/cases/sets/ZEN/merfolk-seastalkers.mtg");
const WRAITH: &str = include_str!("../../../compliance/cases/sets/WTH/odylic-wraith.mtg");
const CONSTRICTOR: &str = include_str!("../../../compliance/cases/sets/TOR/krosan-constrictor.mtg");
const WAVEWATCH: &str = include_str!("../../../compliance/cases/sets/ROE/halimar-wavewatch.mtg");
const CRAWLER: &str = include_str!("../../../compliance/cases/sets/DGM/woodlot-crawler.mtg");
const OUTCAST: &str =
    include_str!("../../../compliance/cases/sets/EMN/vildin-pack-outcast-dronepack-kindred.mtg");
const KATAKI: &str = include_str!("testdata/kataki-war-s-wage-probe.mtg");

fn session() -> impl FnMut(&str, usize, CaseCategory) -> String {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Rishadan Dockhand",
        "Merfolk Seastalkers",
        "Odylic Wraith",
        "Krosan Constrictor",
        "Halimar Wavewatch",
        "Woodlot Crawler",
        "Vildin-Pack Outcast // Dronepack Kindred",
        "Kataki, War's Wage",
        "Urza's Bauble",
        "Energy Flux",
        "Island",
        "Swamp",
        "Forest",
        "Plains",
        "Mountain",
        "Grizzly Bears",
        "Wind Drake",
        "Black Knight",
        "Ornithopter",
    ])
    .unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, count, category| {
        let mut parsed = parse_input(source, "landwalk-review.mtg").unwrap();
        parsed.actions.truncate(count);
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
        assert_eq!(
            result.report.category, category,
            "{source}\n{:?}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            result.report
        );
        let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
        assert!(
            result.report.outcomes[..preceding].iter().all(|o| matches!(
                o.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
            "{:?}",
            result.report
        );
        if category == CaseCategory::Legal {
            assert!(result.report.replay_checked);
        } else {
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        }
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn combat(source: &str, name: &str, land: &str, extra: &str) -> String {
    let header = source.split_once("state {").unwrap().0;
    format!(
        r#"{header}state {{
      card "{name}" as $subject {{ owner = A; controller = A; zone = battlefield;
        controlled_since = before_current_turn; {extra} }}
      card "{land}" as $land {{ owner = B; controller = B; zone = battlefield; }}
      card "Ornithopter" as $blocker {{ owner = B; controller = B; zone = battlefield; }}
    }} actions {{ A attack [$subject] at B hold; B block [$blocker -> $subject]; }}"#
    )
}

pub(crate) fn landwalk_depends_on_defending_player_and_wavewatch_level() {
    let mut run = session();
    for (source, name, land) in [
        (DOCKHAND, "Rishadan Dockhand", "Island"),
        (SEASTALKERS, "Merfolk Seastalkers", "Island"),
        (WRAITH, "Odylic Wraith", "Swamp"),
        (CONSTRICTOR, "Krosan Constrictor", "Swamp"),
        (CRAWLER, "Woodlot Crawler", "Forest"),
    ] {
        let source = combat(source, name, land, "");
        run(&source, usize::MAX, CaseCategory::Illegal);
        run(
            &source.replace(&format!("card \"{land}\""), "card \"Plains\""),
            usize::MAX,
            CaseCategory::Legal,
        );
        run(
            &source.replace(
                "$land { owner = B; controller = B;",
                "$land { owner = A; controller = A;",
            ),
            usize::MAX,
            CaseCategory::Legal,
        );
    }
    for level in [0, 1, 4, 5, 8] {
        let source = combat(
            WAVEWATCH,
            "Halimar Wavewatch",
            "Island",
            &if level == 0 {
                String::new()
            } else {
                format!("counters = {{\"level\": {level}}};")
            },
        );
        run(
            &source,
            usize::MAX,
            if level >= 5 {
                CaseCategory::Illegal
            } else {
                CaseCategory::Legal
            },
        );
    }
}

pub(crate) fn tap_activations_enforce_target_payment_and_tap_costs() {
    let mut run = session();
    let dockhand = actions(
        DOCKHAND,
        "A activate $dockhand ability printed 2 targeting $island;",
    );
    facts(
        &run(&dockhand, usize::MAX, CaseCategory::Legal),
        &["$dockhand.tapped = true;", "$island.tapped = true;"],
    );
    for source in [
        dockhand.replace("targeting $island", "targeting $dockhand"),
        dockhand.replace("colorless: 1", "colorless: 0"),
        dockhand.replace(
            "controlled_since = before_current_turn;",
            "controlled_since = before_current_turn; tapped = true;",
        ),
    ] {
        facts(
            &run(&source, usize::MAX, CaseCategory::Illegal),
            &["$island.tapped = false;"],
        );
    }
    let freshly_cast = actions(
        &DOCKHAND
            .replacen("zone = battlefield;", "zone = A.hand;", 1)
            .replace("colorless: 1", "colorless: 1, blue: 1"),
        "A cast $dockhand; A activate $dockhand ability printed 2 targeting $island;",
    );
    run(&freshly_cast, usize::MAX, CaseCategory::Illegal);
    let seastalkers = actions(
        SEASTALKERS,
        "A activate $seastalkers ability printed 2 targeting $grounded;",
    );
    for source in [
        seastalkers.replace("targeting $grounded", "targeting $flyer"),
        seastalkers.replace("blue: 1", "blue: 0"),
    ] {
        facts(
            &run(&source, usize::MAX, CaseCategory::Illegal),
            &["$flyer.tapped = false;", "$grounded.tapped = false;"],
        );
    }
    let repeat = actions(
        &SEASTALKERS
            .replace("colorless: 2, blue: 1", "colorless: 4, blue: 2")
            .replace("controlled_since = before_current_turn;", ""),
        "A activate $seastalkers ability printed 2 targeting $grounded; A activate $seastalkers ability printed 2 targeting $seastalkers;",
    );
    facts(
        &run(&repeat, usize::MAX, CaseCategory::Legal),
        &["$grounded.tapped = true;", "$seastalkers.tapped = true;"],
    );
}

pub(crate) fn constrictor_requires_black_and_expires_at_cleanup() {
    let mut run = session();
    let source = actions(
        CONSTRICTOR,
        "A activate $constrictor ability printed 2 targeting $black;",
    );
    facts(
        &run(&source, usize::MAX, CaseCategory::Legal),
        &["$black.power = 0;", "$black.toughness = 2;"],
    );
    run(
        &source.replace("targeting $black", "targeting $other"),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let ending = actions(
        &source.replace(
            "phase = postcombat_main; step = none;",
            "phase = ending; step = end;",
        ),
        "A activate $constrictor ability printed 2 targeting $black; A pass priority; B pass priority;",
    );
    facts(
        &run(&ending, usize::MAX, CaseCategory::Legal),
        &[
            "$black.power = 2;",
            "$black.toughness = 2;",
            "turn.number = 3;",
        ],
    );
}

pub(crate) fn wavewatch_level_up_is_sorcery_only_and_bands_are_inclusive() {
    let mut run = session();
    facts(
        &run(WAVEWATCH, usize::MAX, CaseCategory::Legal),
        &[
            "$zero.toughness = 3;",
            "$first.toughness = 6;",
            "$last.power = 0;",
            "$wavewatch.power = 6;",
            "$beyond.power = 6;",
        ],
    );
    let source = actions(WAVEWATCH, "A activate $wavewatch ability printed 1;");
    for source in [
        source.replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        ),
        source.replace("active = A", "active = B"),
        source.replace("colorless: 4", "colorless: 1"),
        actions(
            WAVEWATCH,
            "A activate $wavewatch ability printed 1 hold; A activate $first ability printed 1;",
        ),
    ] {
        run(&source, usize::MAX, CaseCategory::Illegal);
    }
}

pub(crate) fn outcast_both_faces_pump_transform_and_expire() {
    let mut run = session();
    facts(
        &run(OUTCAST, 1, CaseCategory::Legal),
        &["$outcast.power = 5;", "$outcast.toughness = 3;"],
    );
    facts(
        &run(OUTCAST, 2, CaseCategory::Legal),
        &[
            "$outcast.name = \"Dronepack Kindred\";",
            "$outcast.power = 6;",
            "$outcast.toughness = 6;",
        ],
    );
    facts(
        &run(OUTCAST, 4, CaseCategory::Legal),
        &["$outcast.power = 8;", "$outcast.toughness = 6;"],
    );
    let prefix = "A activate $outcast ability printed 2; A activate $outcast ability printed 3; A activate $outcast ability printed 2; A activate $outcast ability printed 2;";
    let ending = actions(
        &OUTCAST.replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        ),
        &format!("{prefix} A pass priority; B pass priority;"),
    );
    facts(
        &run(&ending, usize::MAX, CaseCategory::Legal),
        &[
            "$outcast.power = 5;",
            "$outcast.toughness = 7;",
            "turn.number = 3;",
        ],
    );
    let short = actions(
        &OUTCAST.replace("red: 3, colorless: 7", "red: 1, colorless: 10"),
        "A activate $outcast ability printed 3;",
    );
    run(&short, usize::MAX, CaseCategory::Illegal);
    let dead = actions(
        &OUTCAST.replace("red: 3, colorless: 7", "red: 4, colorless: 0"),
        "A activate $outcast ability printed 2; A activate $outcast ability printed 2; A activate $outcast ability printed 2; A activate $outcast ability printed 2;",
    );
    facts(
        &run(&dead, usize::MAX, CaseCategory::Legal),
        &["$outcast.zone = A.graveyard;", "$front.zone = battlefield;"],
    );
}

pub(crate) fn wraith_damage_lets_only_the_damaged_player_choose_discard() {
    let mut run = session();
    facts(
        &run(WRAITH, usize::MAX, CaseCategory::Legal),
        &[
            "B.life = 18;",
            "$discard.zone = B.graveyard;",
            "$kept.zone = B.hand;",
            "$a_kept.zone = A.hand;",
        ],
    );
    run(
        &WRAITH.replace("B choose for $wraith", "A choose for $wraith"),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let blocked = WRAITH.replace("state {", "state { card \"Grizzly Bears\" as $blocker { owner = B; controller = B; zone = battlefield; }")
        .replace("card \"Swamp\"", "card \"Island\"");
    let blocked = actions(
        &blocked,
        "A attack [$wraith] at B hold; B block [$blocker -> $wraith];",
    );
    facts(
        &run(&blocked, usize::MAX, CaseCategory::Legal),
        &[
            "B.life = 20;",
            "$discard.zone = B.hand;",
            "$kept.zone = B.hand;",
        ],
    );
}

pub(crate) fn crawler_protection_is_independent_of_forestwalk() {
    let mut run = session();
    let source = combat(CRAWLER, "Woodlot Crawler", "Plains", "");
    run(
        &source.replace("card \"Ornithopter\"", "card \"Grizzly Bears\""),
        usize::MAX,
        CaseCategory::Illegal,
    );
    run(&source, usize::MAX, CaseCategory::Legal);
    let damage = CRAWLER.split_once("state {").unwrap().0.to_owned()
        + r#"
    definitions {
      card @damage { name = "Generic Green Mass Damage"; types = [sorcery]; colors = [green];
        abilities { spell deal_damage_each 1 creature all and_players; } }
    }
    state {
      card "Woodlot Crawler" as $crawler { owner = A; controller = A; zone = battlefield; }
      card "Ornithopter" as $other { owner = B; controller = B; zone = battlefield; }
    }
    actions { A cast @damage as $spell; }"#;
    facts(
        &run(&damage, usize::MAX, CaseCategory::Legal),
        &[
            "$crawler.damage = 0;",
            "$crawler.zone = battlefield;",
            "$other.damage = 1;",
        ],
    );
    let target = damage.replace(
        "abilities { spell deal_damage_each 1 creature all and_players; }",
        "oracle_text = \"Target creature gets +1/+1 until end of turn.\";",
    );
    let target = actions(&target, "A cast @damage as $spell targeting $crawler;");
    run(&target, usize::MAX, CaseCategory::Illegal);
}

pub(crate) fn kataki_grants_each_artifact_its_own_controller_upkeep_payment() {
    let mut run = session();
    let foundation = include_str!("testdata/all-artifacts-granted-upkeep-payment-probe.mtg");
    facts(
        &run(foundation, usize::MAX, CaseCategory::Legal),
        &[
            "$artifact.zone = battlefield;",
            "$own.zone = battlefield;",
            "$land.tapped = true;",
        ],
    );
    facts(
        &run(KATAKI, usize::MAX, CaseCategory::Legal),
        &["$artifact.zone = B.graveyard;"],
    );
    let paid = KATAKI
        .replace(
            "state {",
            "state { card \"Island\" as $land { owner = B; controller = B; zone = battlefield; }",
        )
        .replace("B payment cancel", "B payment auto");
    facts(
        &run(&paid, usize::MAX, CaseCategory::Legal),
        &["$artifact.zone = battlefield;", "$land.tapped = true;"],
    );
    let own = KATAKI.replace(
        "owner = B; controller = B; zone = battlefield;",
        "owner = B; controller = A; zone = battlefield;",
    );
    let own = actions(
        &own,
        "A pass priority; B pass priority; A pass priority; B pass priority;",
    );
    facts(
        &run(&own, usize::MAX, CaseCategory::Legal),
        &["$artifact.zone = battlefield;", "stack.objects = [];"],
    );
    let multiple = KATAKI.replace(
        "state {",
        r#"state { card "Urza's Bauble" as $second { owner = A; controller = B; zone = battlefield; }"#,
    );
    let multiple = actions(
        &multiple,
        "A pass priority; B pass priority; A pass priority; B pass priority; B choose for $second choice 0 = ordered [1, 2]; B pass priority; A pass priority; B payment cancel; B pass priority; A pass priority; B payment cancel;",
    );
    facts(
        &run(&multiple, usize::MAX, CaseCategory::Legal),
        &[
            "$artifact.zone = B.graveyard;",
            "$second.zone = A.graveyard;",
        ],
    );
}

#[test]
fn barbarian_guides_nonbasic_snow_desert_cannot_be_blocked() {
    let compiler = CasePackCompiler::for_named_cards(&["Barbarian Guides"]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/barbarian-guides-snow-desert-original.mtg"),
        include_str!("testdata/barbarian-guides-snow-desert-original.check"),
    );
}
