//! Recipient impact: these cards compose existing library-top permissions,
//! scavenge, cast-count/entry triggers, controller mass pumps and lieutenant.
//! No production shape changes. The canonical set cases below are positive
//! proof; their counterexamples test permission, timing and trigger filters.
//! Visibility uses `library_top_permission` and the region projection owner;
//! buffs use the existing continuous-effect evaluator. Recipient admission on
//! the unified integration checkout remains unverified by this packet.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const COURSER: &str = include_str!("../../../compliance/cases/sets/BNG/courser-of-kruphix.mtg");
const SHAMBLER: &str = include_str!("testdata/sewer-shambler-probe.mtg");
const JORI: &str = include_str!("../../../compliance/cases/sets/OGW/jori-en-ruin-diver.mtg");
const ERKENBRAND: &str =
    include_str!("../../../compliance/cases/sets/LTR/erkenbrand-lord-of-westfold.mtg");
const BALOTH: &str = include_str!("../../../compliance/cases/sets/C14/thunderfoot-baloth.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Courser of Kruphix",
            "Sewer Shambler",
            "Jori En, Ruin Diver",
            "Shock",
            "Erkenbrand, Lord of Westfold",
            "Thunderfoot Baloth",
            "Dwarven Trader",
            "Balduvian Bears",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "static-trigger-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let preceding = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(
            !matches!(
                result.report.diagnostic.as_deref(),
                Some("no_priority" | "priority_unavailable" | "decision_pending")
            ),
            "{:?}",
            result.report
        );
    }
    result
}

fn check(source: &str, expected: &[&str]) -> ExecutedFixture {
    let result = run(source, true);
    let parsed = parse_input(source, "static-trigger-review.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
    result
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str) -> bool {
    let engine = &result.fixture.engine;
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap()
        .keywords
        .contains(&id)
}

fn courser_reveals_only_current_top_and_obeys_normal_land_limits() {
    use vizier_magic::{ViewerProjection, state::ZoneKind};
    for (body, shown) in [("A pass priority;", "top"), ("A play $top;", "next")] {
        let result = run(&actions(COURSER, body), true);
        for viewer in result.fixture.engine.players() {
            let mut projection = ViewerProjection::for_player_view(viewer, 1);
            let view = result.fixture.engine.project_with(&mut projection);
            for (owner, expected) in [
                (result.fixture.players["A"], Some(shown)),
                (result.fixture.players["B"], None),
            ] {
                let library = view
                    .zones
                    .iter()
                    .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(owner))
                    .unwrap();
                let visible = library
                    .cards
                    .iter()
                    .map(|card| projection.resolve(card.handle).unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(
                    visible,
                    expected
                        .map(|alias| result.fixture.objects[alias])
                        .into_iter()
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    for body in [
        "A play $top; A play $next;",
        "A play $hand_land; A play $top;",
        "A play $foreign_top;",
        "A play $next;",
    ] {
        run(&actions(COURSER, body), false);
    }
    run(
        &actions(
            &COURSER.replace(
                "phase = precombat_main; step = none",
                "phase = ending; step = end",
            ),
            "A play $top;",
        ),
        false,
    );
    let source = COURSER.replace("state {", "definitions { card @remove { name = \"Generic Removal\"; types = [instant]; oracle_text = \"Destroy target creature.\"; } }\nstate {");
    run(
        &actions(
            &source,
            "A cast @remove as $remove targeting $courser; A play $top;",
        ),
        false,
    );
}

fn shambler_landwalk_and_scavenge_restrictions_are_independent() {
    let block = "A attack [$attacker] at B hold; B block [$blocker -> $attacker];";
    run(&actions(SHAMBLER, block), false);
    run(
        &actions(
            &SHAMBLER.replace("card \"Swamp\" as $swamp", "card \"Forest\" as $swamp"),
            block,
        ),
        true,
    );
    let activate = "A activate $scavenger ability printed 2 targeting $target;";
    for source in [
        SHAMBLER.replace(
            "phase = precombat_main; step = none",
            "phase = ending; step = end",
        ),
        SHAMBLER.replace("zone = A.graveyard", "zone = A.hand"),
        SHAMBLER.replace("black: 1, colorless: 2", "black: 1, colorless: 1"),
        SHAMBLER.replace("black: 1, colorless: 2", "colorless: 3"),
    ] {
        run(&actions(&source, activate), false);
    }
    run(
        &actions(
            SHAMBLER,
            "A activate $scavenger ability printed 2 targeting $target; A activate $scavenger ability printed 2 targeting $target;",
        ),
        false,
    );
    let foreign = SHAMBLER.replace(
        "as $target { owner = A; controller = A;",
        "as $target { owner = B; controller = B;",
    );
    check(
        &actions(&foreign, activate),
        &[
            "$target.counter[\"+1/+1\"] = 2;",
            "$scavenger.zone = exile;",
        ],
    );
}

fn jori_counts_only_its_controllers_second_cast_and_resets_each_turn() {
    check(
        JORI,
        &[
            "$drawn.zone = A.hand;",
            "$next_draw.zone = A.hand;",
            "$remaining.zone = A.library;",
        ],
    );
    let jori = JORI.replace("state {", "state { mana B = { red: 1 };");
    for (body, expected) in [
        (
            "A cast \"Shock\" as $one targeting B;",
            "$drawn.zone = A.library;",
        ),
        (
            "A cast \"Shock\" as $one targeting B; A pass priority; B cast \"Shock\" as $enemy targeting A;",
            "$drawn.zone = A.library;",
        ),
        (
            "A cast \"Shock\" as $one targeting B; A cast \"Shock\" as $two targeting B; A cast \"Shock\" as $three targeting B;",
            "$drawn.zone = A.hand;",
        ),
    ] {
        check(
            &actions(&jori, body),
            &[expected, "$next_draw.zone = A.library;"],
        );
    }
}

fn erkenbrand_self_entry_filters_and_cleanup_are_exact() {
    check(
        ERKENBRAND,
        &[
            "$erkenbrand.power = 5;",
            "$ally.power = 3;",
            "$created_token_1.power = 1;",
            "$created_token_2.power = 2;",
            "$created_token_3.power = 1;",
        ],
    );
    check(
        &actions(ERKENBRAND, "A cast $erkenbrand;"),
        &["$erkenbrand.power = 4;", "$ally.power = 2;"],
    );
    check(
        &actions(
            ERKENBRAND,
            "A cast $erkenbrand; A activate $a_human ability printed 1; A attack [] at B; B attack [] at A hold;",
        ),
        &[
            "$erkenbrand.power = 3;",
            "$ally.power = 1;",
            "$created_token_1.power = 1;",
            "turn.active_player = B;",
        ],
    );
}

fn baloth_buffs_other_creatures_once_and_requires_its_own_commander() {
    let result = check(
        &actions(BALOTH, "A pass priority;"),
        &[
            "$baloth.power = 7;",
            "$baloth.toughness = 7;",
            "$other.power = 3;",
            "$other.toughness = 3;",
            "$blocker1.power = 1;",
        ],
    );
    assert!(keyword(&result, "baloth", "Trample"));
    assert!(keyword(&result, "other", "Trample"));
    assert!(!keyword(&result, "blocker1", "Trample"));
    let result = check(
        BALOTH,
        &["$baloth.power = 5;", "$other.power = 1;", "B.life = 18;"],
    );
    assert!(keyword(&result, "baloth", "Trample"));
    assert!(!keyword(&result, "other", "Trample"));
    let source = BALOTH.replace("commander = A;", "");
    check(
        &actions(
            &source,
            "A attack [$baloth] at B hold; B block [$blocker1 -> $baloth]; A assign combat_damage from $baloth = [$blocker1: 1, B: 4];",
        ),
        &["B.life = 16;"],
    );
    let result = check(
        &actions(&source, "A pass priority;"),
        &["$baloth.power = 5;", "$other.power = 1;"],
    );
    assert!(!keyword(&result, "other", "Trample"));
}

pub(crate) fn assert_packet_behavior() {
    courser_reveals_only_current_top_and_obeys_normal_land_limits();
    shambler_landwalk_and_scavenge_restrictions_are_independent();
    jori_counts_only_its_controllers_second_cast_and_resets_each_turn();
    erkenbrand_self_entry_filters_and_cleanup_are_exact();
    baloth_buffs_other_creatures_once_and_requires_its_own_commander();
}
