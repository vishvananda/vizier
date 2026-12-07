//! Counterexamples use the assigned Oracle sources and the normal production compiler.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CARDS: [(&str, &str, i64, i64, Option<&str>); 8] = [
    (
        "Chosen by Heliod",
        include_str!("testdata/sets-THS-chosen-by-heliod-mutation.mtg"),
        0,
        2,
        None,
    ),
    (
        "Scavenged Weaponry",
        include_str!("testdata/sets-INV-scavenged-weaponry-mutation.mtg"),
        1,
        1,
        None,
    ),
    (
        "Scourgemark",
        include_str!("testdata/sets-THS-scourgemark-mutation.mtg"),
        1,
        0,
        None,
    ),
    (
        "Sheltering Boughs",
        include_str!("testdata/sets-VOW-sheltering-boughs-mutation.mtg"),
        1,
        3,
        None,
    ),
    (
        "Angelic Gift",
        include_str!("testdata/sets-BFZ-angelic-gift-mutation.mtg"),
        0,
        0,
        Some("Flying"),
    ),
    (
        "Frog Tongue",
        include_str!("testdata/sets-TMP-frog-tongue-mutation.mtg"),
        0,
        0,
        Some("Reach"),
    ),
    (
        "Cartouche of Knowledge",
        include_str!("testdata/sets-AKH-cartouche-of-knowledge-mutation.mtg"),
        1,
        1,
        Some("Flying"),
    ),
    (
        "Setessan Training",
        include_str!("testdata/sets-THB-setessan-training-mutation.mtg"),
        1,
        0,
        Some("Trample"),
    ),
];

const ENTRY: &str = "A cast $aura targeting $bear hold; A pass priority; B pass priority;";
const DRAW: &str = "A pass priority; B pass priority;";

fn compiler() -> CasePackCompiler {
    let mut names = CARDS.iter().map(|card| card.0).collect::<Vec<_>>();
    names.extend([
        "Forest",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Aven Envoy",
        "Grappling Sundew",
        "Disenchant",
        "Urza's Bauble",
    ]);
    CasePackCompiler::for_named_cards(&names).expect("canonical Oracle sources")
}

fn actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {actions} }}")
}

fn run(compiler: &CasePackCompiler, source: &str, legal: bool) -> (ExecutedFixture, String) {
    let parsed = parse_input(source, "entry-draw-aura.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("compile");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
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
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let outcomes = &result.report.outcomes;
    let successful = if legal {
        outcomes.as_slice()
    } else {
        &outcomes[..outcomes.len() - 1]
    };
    assert!(successful.iter().all(|outcome| matches!(
        outcome.result(),
        proto::ActionResult::Committed | proto::ActionResult::Suspended
    )));
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    let facts = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    (result, facts)
}

fn assert_bear(result: &ExecutedFixture, power: i64, toughness: i64, keyword: Option<&str>) {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let value = engine.current_characteristics(aliases["bear"]).unwrap();
    assert_eq!(value.power.unwrap().get(), power);
    assert_eq!(value.toughness.unwrap().get(), toughness);
    let expected = keyword.map(|name| {
        engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for(name)
            .unwrap()
    });
    assert_eq!(value.keywords.len(), usize::from(expected.is_some()));
    if let Some(keyword) = expected {
        assert!(value.keywords.contains(&keyword));
    }
}

pub(crate) fn exact_bonuses_draw_once_and_only_while_attached() {
    let compiler = compiler();
    for (name, source, power, toughness, keyword) in CARDS {
        let source = actions(source, &format!("{ENTRY} {DRAW}"));
        let (result, facts) = run(&compiler, &source, true);
        assert_bear(&result, 2 + power, 2 + toughness, keyword);
        for fact in [
            "$aura.zone = battlefield;",
            "$drawn.zone = A.hand;",
            "A.cards_drawn = 1;",
            "stack.objects = [];",
        ] {
            assert!(facts.contains(fact), "{name}: {fact}\n{facts}");
        }
        // Destroy the Aura while its draw trigger is already on the stack.
        let source = source.replace("state {", "state { mana B = { white: 1, colorless: 1 };");
        let source = actions(
            &source,
            &format!(
                "{ENTRY} A pass priority; B cast \"Disenchant\" as $removal targeting $aura hold; B pass priority; A pass priority; {DRAW}"
            ),
        );
        let (result, facts) = run(&compiler, &source, true);
        assert_bear(&result, 2, 2, None);
        for fact in [
            "$aura.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
            "A.cards_drawn = 1;",
            "stack.objects = [];",
        ] {
            assert!(facts.contains(fact), "{name}: {fact}\n{facts}");
        }
    }
}

pub(crate) fn enchant_rejects_noncreatures_and_respects_controller_not_owner() {
    let compiler = compiler();
    for (name, source, _, _, _) in CARDS {
        let source = actions(source, "A cast $aura targeting $bear;");
        let bear = source
            .lines()
            .map(str::trim)
            .find_map(|line| line.split_once(" as $bear {").map(|(card, _)| card))
            .expect("bear declaration");
        let noncreature = source.replace(
            &format!("{bear} as $bear {{"),
            "card \"Urza's Bauble\" as $bear {",
        );
        run(&compiler, &noncreature, false);
        let restricted = matches!(name, "Cartouche of Knowledge" | "Setessan Training");
        let own = source.replace(
            "as $bear { owner = B; controller = B;",
            "as $bear { owner = B; controller = A;",
        );
        let own = own.replace(
            "as $bear { owner = A; controller = A;",
            "as $bear { owner = B; controller = A;",
        );
        run(&compiler, &own, true);
        let opponent = own.replace(
            "as $bear { owner = B; controller = A;",
            "as $bear { owner = A; controller = B;",
        );
        run(&compiler, &opponent, !restricted);
    }
}

pub(crate) fn flying_accepts_reach_or_flying_and_rejects_ground_blockers() {
    let compiler = compiler();
    for source in [CARDS[4].1, CARDS[6].1] {
        let ground = r#"card "Dwarven Trader" as $blocker"#;
        assert!(source.contains(ground));
        for (blocker, legal) in [
            ("Dwarven Trader", false),
            ("Aven Envoy", true),
            ("Grappling Sundew", true),
        ] {
            let source = source.replace(ground, &format!("card \"{blocker}\" as $blocker"));
            let source = actions(
                &source,
                &format!("{ENTRY} {DRAW} A attack [$bear] at B hold; B block [$blocker -> $bear];"),
            );
            run(&compiler, &source, legal);
        }
    }
}

pub(crate) fn multiple_auras_stack_bonuses_and_trigger_independently() {
    let compiler = compiler();
    for (name, source, power, toughness, keyword) in CARDS {
        let source = source.replace("state {", &format!("state {{ mana B = {{ white: 1, colorless: 1 }}; card \"{name}\" as $second {{ owner = A; controller = A; zone = A.hand; }} card \"Forest\" as $second_draw {{ owner = A; zone = library; }}"));
        // Replace the original pool entirely, avoiding duplicate color fields.
        let start = source.find("mana A = {").unwrap();
        let end = start + source[start..].find("};").unwrap() + 2;
        let mut source = source;
        source.replace_range(
            start..end,
            "mana A = { white: 2, blue: 2, black: 2, green: 2, colorless: 6 };",
        );
        let source = actions(
            &source,
            &format!("{ENTRY} {DRAW} A cast $second targeting $bear hold; {DRAW} {DRAW}"),
        );
        let (result, facts) = run(&compiler, &source, true);
        assert_bear(&result, 2 + 2 * power, 2 + 2 * toughness, keyword);
        assert!(facts.contains("A.cards_drawn = 2;"), "{name}: {facts}");
        assert!(facts.contains("$drawn.zone = A.hand;"));
        assert!(facts.contains("$second_draw.zone = A.hand;"));
        let source = actions(
            &source,
            &format!(
                "{ENTRY} {DRAW} A cast $second targeting $bear hold; {DRAW} {DRAW} A pass priority; B cast \"Disenchant\" as $removal targeting $aura hold; B pass priority; A pass priority;"
            ),
        );
        let (result, facts) = run(&compiler, &source, true);
        assert_bear(&result, 2 + power, 2 + toughness, keyword);
        assert!(facts.contains("$second.zone = battlefield;"));
        assert!(facts.contains("A.cards_drawn = 2;"));
    }
}
