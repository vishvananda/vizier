//! Card-level counterexamples for costs, combat and Aura attachment boundaries.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CONSTABLE: &str = include_str!("../../../compliance/cases/sets/SOI/stern-constable.mtg");
const SANDWURM: &str = include_str!("testdata/sets-AKH-greater-sandwurm-mutation.mtg");
const WEREWOLF: &str =
    include_str!("testdata/sets-VOW-hookhand-mariner-riphook-raider-mutation.mtg");
const WALL: &str = include_str!("../../../compliance/cases/sets/HML/wall-of-kelp.mtg");
const PETRIFY: &str = include_str!("../../../compliance/cases/sets/LCI/petrify.mtg");
const COMA: &str = include_str!("../../../compliance/cases/sets/ALA/coma-veil.mtg");
const ICE: &str = include_str!("testdata/aer-ice-over-original.mtg");
const MALFUNCTION: &str = include_str!("../../../compliance/cases/sets/KLD/malfunction.mtg");

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

type Fixture = (crate::ExecutedFixture, proto::ComplianceInput);

fn session() -> impl FnMut(&str, CaseCategory) -> Fixture {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Stern Constable",
        "Greater Sandwurm",
        "Pheres-Band Centaurs",
        "Hookhand Mariner // Riphook Raider",
        "Healing Salve",
        "Wall of Kelp",
        "Petrify",
        "Coma Veil",
        "Ice Over",
        "Malfunction",
        "Grizzly Bears",
        "Ornithopter",
        "Island",
        "Forest",
        "Mountain",
        "Plains",
        "Swamp",
    ])
    .unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, expected| {
        let parsed = parse_input(source, "oracle-restriction-packet.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap());
        let input = elaborate_input(parsed, pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack.clone()).unwrap(), &input)
            .unwrap_or_else(|error| panic!("{error:?}\n{source}"));
        assert_eq!(
            result.report.category, expected,
            "{:?}\n{source}",
            result.report
        );
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        if expected == CaseCategory::Illegal {
            let (last, setup) = result.report.outcomes.split_last().unwrap();
            assert!(
                setup
                    .iter()
                    .all(|outcome| outcome.result() == proto::ActionResult::Committed),
                "{:?}",
                result.report
            );
            assert_eq!(last.result(), proto::ActionResult::Rejected);
        }
        if expected == CaseCategory::Legal {
            assert!(result.report.replay_checked);
        }
        (result, input)
    }
}

fn facts(fixture: &Fixture, facts: &[&str]) {
    let text = serialize_observation(&observe(&fixture.0, &fixture.1).unwrap()).unwrap();
    for fact in facts {
        assert!(text.contains(fact), "missing {fact}\n{text}");
    }
}

pub(crate) fn assert_packet_behavior() {
    let mut run = session();
    constable_costs_and_target(&mut run);
    sandwurm_cycling_and_power(&mut run);
    wall_costs_and_defender(&mut run);
    petrify_locks_and_departure(&mut run);
    untap_auras_and_departure(&mut run);
    day_night_and_face_restrictions(&mut run);
}

fn constable_costs_and_target(run: &mut impl FnMut(&str, CaseCategory) -> Fixture) {
    let activation =
        "A activate $constable ability printed 1 targeting $target choosing { discard = $spare; }";
    let held = actions(
        CONSTABLE,
        &format!("{};", activation.replace(" choosing", " hold choosing")),
    );
    let held = run(&held, CaseCategory::Legal);
    assert_tapped(&held, "constable", true);
    assert_tapped(&held, "target", false);
    assert_zone(&held, "spare", vizier_magic::state::ZoneKind::Graveyard);
    assert_pending_activation(&held);
    for source in [
        CONSTABLE.replace("tapped = false", "tapped = true"),
        CONSTABLE.replace("owner = A; zone = hand;", "owner = B; zone = hand;"),
        CONSTABLE.replace(
            "card \"Grizzly Bears\" as $target",
            "card \"Island\" as $target",
        ),
    ] {
        run(
            &actions(&source, &format!("{activation};")),
            CaseCategory::Illegal,
        );
    }
    run(
        &actions(
            &CONSTABLE.replacen("zone = battlefield;", "zone = hand;", 1),
            &format!("A cast $constable; {activation};"),
        ),
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &actions(CONSTABLE, &format!("{activation};\n{activation};")),
            CaseCategory::Illegal,
        ),
        &["$target.tapped = true;", "$spare.zone = A.graveyard;"],
    );
}

fn sandwurm_cycling_and_power(run: &mut impl FnMut(&str, CaseCategory) -> Fixture) {
    for blocker in ["$zero_power", "$two_power"] {
        run(
            &actions(
                SANDWURM,
                &format!("A attack [$attacker] at B hold; B block [{blocker} -> $attacker];"),
            ),
            CaseCategory::Illegal,
        );
    }
    run(
        &actions(
            &SANDWURM.replace("colorless: 3, green: 2", "colorless: 1"),
            "A activate $cycler ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(SANDWURM, "A activate $attacker ability printed 2;"),
        CaseCategory::Illegal,
    );
    let held = actions(SANDWURM, "A activate $cycler ability printed 2 hold;");
    let held = run(&held, CaseCategory::Legal);
    assert_zone(&held, "cycler", vizier_magic::state::ZoneKind::Graveyard);
    assert_zone(&held, "drawn", vizier_magic::state::ZoneKind::Library);
    assert_pending_activation(&held);
}

fn wall_costs_and_defender(run: &mut impl FnMut(&str, CaseCategory) -> Fixture) {
    for source in [
        WALL.replace("blue: 2", "blue: 1, colorless: 1"),
        WALL.replace("zone = battlefield;", "zone = battlefield; tapped = true;"),
    ] {
        run(&source, CaseCategory::Illegal);
    }
    let fresh = WALL
        .replacen("zone = battlefield;", "zone = hand;", 1)
        .replace("blue: 2", "blue: 4");
    run(
        &actions(&fresh, "A cast $wall; A activate $wall ability printed 2;"),
        CaseCategory::Illegal,
    );
    run(
        &actions(WALL, "A attack [$wall] at B hold;"),
        CaseCategory::Illegal,
    );
    let source = WALL.replace("state {", "state {\n card \"Island\" as $draw { owner = A; zone = library; }\n card \"Island\" as $draw_b { owner = B; zone = library; }")
        .replace("mana A = { blue: 2 };", "mana A = { blue: 4 };");
    let source = actions(
        &source,
        "A activate $wall ability printed 2 creating $kelp; A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority; B attack [] at A; B pass priority; A pass priority; B pass priority; A pass priority; A attack [$kelp] at B hold;",
    );
    run(&source, CaseCategory::Illegal);
}

fn petrify_locks_and_departure(run: &mut impl FnMut(&str, CaseCategory) -> Fixture) {
    let source = PETRIFY.replace("Wall of Kelp", "Stern Constable")
        .replace("state {", "state {\n card \"Grizzly Bears\" as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        &actions(
            &source,
            "A cast $petrify targeting $enchanted; A attack [$attacker] at B hold; B block [$enchanted -> $attacker];",
        ),
        CaseCategory::Illegal,
    );
    let own = source.replace(
        "owner = B; controller = B; zone = battlefield",
        "owner = A; controller = A; zone = battlefield",
    );
    run(
        &actions(
            &own,
            "A cast $petrify targeting $enchanted; A attack [$enchanted] at B hold;",
        ),
        CaseCategory::Illegal,
    );
    let artifact = artifact_subject(PETRIFY, "Wall of Kelp", "enchanted");
    facts(
        &run(
            &actions(&artifact, "A cast $petrify targeting $enchanted;"),
            CaseCategory::Legal,
        ),
        &[
            "$petrify.zone = battlefield;",
            "$enchanted.card_types = [\"Artifact\"];",
        ],
    );
    run(
        &actions(
            &artifact,
            "A cast $petrify targeting $enchanted; A pass priority; B activate $enchanted ability printed 1;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &PETRIFY.replace("Wall of Kelp", "Island"),
            "A cast $petrify targeting $enchanted;",
        ),
        CaseCategory::Illegal,
    );
    let source = PETRIFY.replace("state {", "definitions { card @remove { name = \"Generic Lock Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; } }\nstate {");
    facts(
        &run(
            &actions(
                &source,
                "A cast $petrify targeting $enchanted; A cast @remove as $remove targeting $petrify; A pass priority; B activate $enchanted ability printed 2 creating $kelp;",
            ),
            CaseCategory::Legal,
        ),
        &["$petrify.zone = A.graveyard;", "$kelp.zone = battlefield;"],
    );
}

fn untap_auras_and_departure(run: &mut impl FnMut(&str, CaseCategory) -> Fixture) {
    for (case, alias) in [
        (COMA, "$veil"),
        (ICE, "$ice"),
        (MALFUNCTION, "$malfunction"),
    ] {
        for (source, types) in [
            (
                artifact_subject(case, "Grizzly Bears", "target"),
                "$target.card_types = [\"Artifact\"];",
            ),
            (
                case.replace(
                    "card @artifact as $target",
                    "card \"Grizzly Bears\" as $target",
                ),
                "$target.card_types = [\"Creature\"];",
            ),
        ] {
            facts(
                &run(&source, CaseCategory::Legal),
                &["$target.tapped = true;", "turn.active_player = B;", types],
            );
        }
        let untapped = case.replace("tapped = true;", "");
        let text = run(
            &actions(&untapped, &format!("A cast {alias} targeting $target;")),
            CaseCategory::Legal,
        );
        facts(
            &text,
            &[if alias == "$malfunction" {
                "$target.tapped = true;"
            } else {
                "$target.tapped = false;"
            }],
        );
        let source = with_definition(
            case,
            "card @remove { name = \"Generic Untap Lock Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }",
        );
        let source = actions(
            &source,
            &format!(
                "A cast {alias} targeting $target; A cast @remove as $remove targeting {alias}; A pass priority; B pass priority; A pass priority; B pass priority;"
            ),
        );
        facts(
            &run(&source, CaseCategory::Legal),
            &["$target.tapped = false;", "turn.active_player = B;"],
        );
        run(
            &actions(
                &case
                    .replace("Grizzly Bears", "Island")
                    .replace("Ornithopter", "Island")
                    .replace("card @artifact as $target", "card \"Island\" as $target"),
                &format!("A cast {alias} targeting $target;"),
            ),
            CaseCategory::Illegal,
        );
    }
}

fn day_night_and_face_restrictions(run: &mut impl FnMut(&str, CaseCategory) -> Fixture) {
    let night = "B pass priority; A pass priority;";
    facts(
        &run(&actions(WEREWOLF, night), CaseCategory::Legal),
        &["$werewolf.name = \"Riphook Raider\";"],
    );
    run(
        &actions(
            WEREWOLF,
            &format!("{night} A attack [$werewolf] at B hold; B block [$small -> $werewolf];"),
        ),
        CaseCategory::Illegal,
    );
    let three = WEREWOLF.replace(
        "card \"Grizzly Bears\" as $small",
        "card \"Pheres-Band Centaurs\" as $small",
    );
    facts(
        &run(
            &actions(
                &three,
                &format!("{night} A attack [$werewolf] at B hold; B block [$small -> $werewolf];"),
            ),
            CaseCategory::Legal,
        ),
        &["$small.damage = 6;", "$werewolf.damage = 3;"],
    );
    let one_spell = actions(
        WEREWOLF,
        &format!(
            "{night} A cast \"Healing Salve\" as $spell choosing {{ mode_group 1 = [mode 1]; target_group 1 = [A]; }}; A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;"
        ),
    );
    facts(
        &run(&one_spell, CaseCategory::Legal),
        &["$werewolf.name = \"Riphook Raider\";"],
    );
    let day = WEREWOLF
        .replace(
            "active = B; phase = ending; step = end; upcoming = [A, B]",
            "active = A; phase = precombat_main; step = none; upcoming = [B, A]",
        )
        .replace(
            "holder = B; started_with = B",
            "holder = A; started_with = A",
        );
    facts(
        &run(
            &actions(
                &day,
                "A attack [$werewolf] at B hold; B block [$small -> $werewolf];",
            ),
            CaseCategory::Legal,
        ),
        &["$small.zone = B.graveyard;", "$werewolf.damage = 2;"],
    );
}

fn assert_zone(fixture: &Fixture, alias: &str, expected: vizier_magic::state::ZoneKind) {
    let engine = &fixture.0.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &fixture.0.lineages);
    let object = engine.state().objects().get(aliases[alias]).unwrap();
    assert_eq!(
        engine
            .state()
            .active_instance()
            .regions
            .get(object.location.region)
            .unwrap()
            .kind,
        expected
    );
}

fn assert_tapped(fixture: &Fixture, alias: &str, expected: bool) {
    let engine = &fixture.0.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &fixture.0.lineages);
    let vizier_magic::state::ObjectRole::Permanent(permanent) =
        &engine.state().objects().get(aliases[alias]).unwrap().role
    else {
        panic!("permanent");
    };
    assert_eq!(permanent.tapped, expected);
}

fn assert_pending_activation(fixture: &Fixture) {
    let engine = &fixture.0.fixture.engine;
    let stack = engine
        .state()
        .active_instance()
        .regions
        .iter()
        .find_map(|(_, region)| {
            (region.kind == vizier_magic::state::ZoneKind::Stack).then_some(region)
        })
        .unwrap();
    assert_eq!(stack.loose_objects.len(), 1);
}

fn with_definition(source: &str, definition: &str) -> String {
    if source.contains("definitions {") {
        source.replacen("definitions {", &format!("definitions {{{definition}"), 1)
    } else {
        source.replacen(
            "state {",
            &format!("definitions {{{definition}}}\nstate {{"),
            1,
        )
    }
}

fn artifact_subject(source: &str, name: &str, alias: &str) -> String {
    let source = source.replace(
        &format!("card \"{name}\" as ${alias}"),
        &format!("card @artifact as ${alias}"),
    );
    if source.contains("card @artifact {") {
        source
    } else {
        with_definition(
            &source,
            "card @artifact { name = \"Generic Artifact Target\"; types = [artifact]; oracle_text = \"{T}: Add {C}.\"; }",
        )
    }
}
