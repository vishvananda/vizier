//! Recipient impact: existing static contribution selectors, conditional self
//! keywords, modal entry choices, Sneak, loyalty, damage and restricted mana.
//! No new representation or continuation. Each canonical set case below and its
//! negative twins run natively and through both serialized recipient views.
//! Initial, decision, payment, departure and resolution roots are checked by the
//! adapter. Publication admission remains unverified on this worker base.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        )
    };
}
const COLOSSUS: (&str, &str) = case!("MSC/colossus-steel-stalwart");
const ELADAMRI: (&str, &str) = (
    include_str!("testdata/eladamri-lord-of-leaves-legacy.mtg"),
    include_str!("../../../compliance/cases/sets/TMP/eladamri-lord-of-leaves.check"),
);
const HIVELORD: (&str, &str) = case!("M15/sliver-hivelord");
const STONE: (&str, &str) = (
    include_str!("testdata/mightstone-and-weakstone-original.mtg"),
    include_str!("testdata/mightstone-and-weakstone-original.check"),
);
const SPLINTER: (&str, &str) = case!("TMT/splinter-hamato-yoshi");
const CHANDRA: (&str, &str) = case!("M20/chandra-novice-pyromancer");
const RAPHAEL: (&str, &str) = case!("TMT/raphael-the-nightwatcher");
const DINOSAUR: (&str, &str) = case!("MSC/devil-dinosaur");
const DINOSAUR_PREDICATES: &str = include_str!("testdata/devil-dinosaur-synthetic-predicates.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Colossus, Steel Stalwart",
            "Squirrelanoids",
            "Eladamri, Lord of Leaves",
            "Sliver Hivelord",
            "The Mightstone and Weakstone",
            "Murder",
            "Dragon Fodder",
            "Splinter, Hamato Yoshi",
            "Chandra, Novice Pyromancer",
            "Raphael, the Nightwatcher",
            "Devil Dinosaur",
            "Pteron Ghost",
            "Flame Jab",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}
fn facts(result: &ExecutedFixture, source: &str, expected: &[&str]) {
    let parsed = parse_input(source, "packet-facts.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let output = serialize_observation(&observe(result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}
fn keyword(result: &ExecutedFixture, alias: &str, name: &str, expected: bool) {
    let engine = &result.fixture.engine;
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let current = engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(current.keywords.contains(&id), expected, "{alias}: {name}");
}
fn run(source: &str, legal: bool) -> ExecutedFixture {
    let parsed = parse_input(source, "tribal-legend-review.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut native_input = input.clone();
    if !legal && let Some(header) = native_input.header.as_mut() {
        // Keep the native legality proof distinct from recipient intent binding.
        header
            .tags
            .retain(|tag| tag != "boundary:recipient-root-order");
    }
    let mut observations = Vec::new();
    let mut native = None;
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let mut fixture = build_fixture(&input, pack.clone()).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let execution_input = match path {
            ExecutionPath::Native => &native_input,
            ExecutionPath::PlayerView => &input,
        };
        let executed = execute_fixture_with_path(fixture, execution_input, path);
        if !legal
            && path == ExecutionPath::PlayerView
            && let Err(error) = &executed
            && error.kind() == crate::ComplianceErrorKind::RecipientRejected
        {
            // Only a typed legality refusal is allowed, after an independently
            // successful paired prefix. Coverage/export/budget errors fail.
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            if prefix.actions.is_empty() {
                prefix.actions = parse_input(&actions(source, "A pass priority;"), "prefix.mtg")
                    .unwrap()
                    .actions;
            }
            let mut roots = Vec::new();
            for prefix_path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
                let done = execute_fixture_with_path(
                    build_fixture(&prefix, pack.clone()).unwrap(),
                    &prefix,
                    prefix_path,
                )
                .unwrap();
                assert_eq!(done.report.category, CaseCategory::Legal);
                assert_eq!(done.report.outcomes.len(), prefix.actions.len());
                assert!(done.report.replay_checked);
                roots.push(serialize_observation(&observe(&done, &prefix).unwrap()).unwrap());
            }
            assert_eq!(roots[0], roots[1]);
            continue;
        }
        let mut done = executed.unwrap_or_else(|e| panic!("{path:?}: {e}\n{source}"));
        assert_eq!(
            done.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}\n{source}",
            done.report
        );
        assert_eq!(
            done.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            done.report
        );
        let committed = input.actions.len() - usize::from(!legal);
        assert!(
            done.report.outcomes[..committed]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{:?}",
            done.report
        );
        if legal {
            assert!(done.report.replay_checked);
        } else {
            assert_eq!(
                done.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
            assert_ne!(done.report.diagnostic.as_deref(), Some("no_priority"));
        }
        observations.push(serialize_observation(&observe(&done, &input).unwrap()).unwrap());
        done.fixture.objects = crate::observe::live_aliases(&done.fixture.engine, &done.lineages);
        if path == ExecutionPath::Native {
            native = Some(done);
        }
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1]);
    }
    native.unwrap()
}
fn canonical(case: (&str, &str)) -> ExecutedFixture {
    let result = run(case.0, true);
    facts(
        &result,
        case.0,
        &case.1.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>(),
    );
    result
}

pub(crate) fn colossus_turn_controller_other_and_departure() {
    canonical(COLOSSUS);
    let source = actions(COLOSSUS.0, "A pass priority;");
    let initial = run(&source, true);
    keyword(&initial, "colossus", "Indestructible", true);
    keyword(&initial, "opposing", "Indestructible", false);
    let borrowed = source.replace(
        "as $colossus { owner = A; controller = A",
        "as $colossus { owner = B; controller = A",
    );
    keyword(&run(&borrowed, true), "colossus", "Indestructible", true);
    let enemy_turn = source.replace("active = A", "active = B");
    let result = run(&enemy_turn, true);
    keyword(&result, "colossus", "Indestructible", false);
    keyword(&result, "opposing", "Indestructible", true);
    let removed = actions(
        &enemy_turn,
        "A cast \"Murder\" as $remove targeting $colossus;",
    );
    facts(
        &run(&removed, true),
        &removed,
        &["$mutant.power = 1;", "$mutant.toughness = 1;"],
    );
}

pub(crate) fn eladamri_global_shroud_forestwalk_and_self_exclusion() {
    canonical(ELADAMRI);
    let initial = actions(ELADAMRI.0, "A pass priority;");
    let result = run(&initial, true);
    for name in ["Shroud", "Forestwalk"] {
        keyword(&result, "eladamri", name, false);
        keyword(&result, "elf", name, true);
        keyword(&result, "enemy", name, true);
        keyword(&result, "outsider", name, false);
    }
    for elf in ["$elf", "$enemy"] {
        run(
            &actions(
                ELADAMRI.0,
                &format!("A cast @ping as $ping targeting {elf};"),
            ),
            false,
        );
    }
    let enemy_priority = ELADAMRI.0.replace(
        "holder = A; started_with = A; passed = []",
        "holder = B; started_with = A; passed = [A]",
    );
    run(
        &actions(&enemy_priority, "B cast @ping as $ping targeting $elf;"),
        false,
    );
    run(
        &actions(
            ELADAMRI.0,
            "A attack [$elf] at B hold; B block [$outsider -> $elf];",
        ),
        false,
    );
    run(
        &actions(
            ELADAMRI.0,
            "A attack [$eladamri] at B hold; B block [$outsider -> $eladamri];",
        ),
        true,
    );
    let no_forest = ELADAMRI.0.replace("card \"Forest\"", "card \"Island\"");
    run(
        &actions(
            &no_forest,
            "A attack [$elf] at B hold; B block [$outsider -> $elf];",
        ),
        true,
    );
    let removal_source = ELADAMRI
        .0
        .replace("state {", "state { mana A = { black: 2, colorless: 1 };");
    let removed = actions(
        &removal_source,
        "A cast \"Murder\" as $remove targeting $eladamri; A cast @ping as $ping targeting $elf;",
    );
    let result = run(&removed, true);
    keyword(&result, "elf", "Shroud", false);
    keyword(&result, "enemy", "Forestwalk", false);
    // Noncreature Elves get shroud but not forestwalk.
    let kindred = initial
        .replace(
            "definitions {",
            "definitions { card @kindred_elf { name = \"Kindred Elf Probe\"; types = [kindred, enchantment]; subtypes = [Elf]; }",
        )
        .replace("card \"Cylian Elf\" as $elf", "card @kindred_elf as $elf");
    let result = run(&kindred, true);
    keyword(&result, "elf", "Shroud", true);
    keyword(&result, "elf", "Forestwalk", false);
}

pub(crate) fn hivelord_creature_controller_and_source_departure() {
    canonical(HIVELORD);
    let source = actions(HIVELORD.0, "A pass priority;");
    let result = run(&source, true);
    for (alias, value) in [
        ("hivelord", true),
        ("sliver", true),
        ("enemy", false),
        ("outsider", false),
    ] {
        keyword(&result, alias, "Indestructible", value);
    }
    let noncreature = source
        .replace(
            "state {",
            r#"definitions {
  card @kindred { name = "Generic Sliver Enchantment"; types = [kindred, enchantment]; subtypes = [Sliver]; }
}
state {"#,
        )
        .replace("card \"Striking Sliver\" as $sliver", "card @kindred as $sliver");
    keyword(&run(&noncreature, true), "sliver", "Indestructible", false);
    let removal = HIVELORD.0.replace("red: 4", "red: 4, blue: 1");
    let removed = actions(
        &removal,
        "A cast \"Unsummon\" as $bounce targeting $hivelord; A cast \"Bilbo's Deadly Slice\" as $destroy targeting $sliver;",
    );
    facts(
        &run(&removed, true),
        &removed,
        &["$hivelord.zone = A.hand;", "$sliver.zone = B.graveyard;"],
    );
}

pub(crate) fn dinosaur_hexproof_targets_and_trample_assignment() {
    canonical(DINOSAUR);
    let initial = actions(DINOSAUR_PREDICATES, "A pass priority;");
    let result = run(&initial, true);
    for (alias, value) in [
        ("dinosaur", false),
        ("other_dinosaur", true),
        ("enemy", false),
        ("outsider", false),
    ] {
        keyword(&result, alias, "Hexproof", value);
    }
    let noncreature = initial.replace(
        "types = [creature]; subtypes = [Dinosaur]; power = 1; toughness = 1;",
        "types = [kindred, enchantment]; subtypes = [Dinosaur];",
    );
    keyword(&run(&noncreature, true), "other_dinosaur", "Hexproof", true);
    let enemy_priority = DINOSAUR_PREDICATES.replace(
        "holder = A; started_with = A; passed = []",
        "holder = B; started_with = A; passed = [A]",
    );
    run(
        &actions(
            &enemy_priority,
            "B cast @ping as $ping targeting $other_dinosaur;",
        ),
        false,
    );
    for target in ["$dinosaur", "$enemy", "$outsider"] {
        run(
            &actions(
                &enemy_priority,
                &format!("B cast @ping as $ping targeting {target};"),
            ),
            true,
        );
    }
    let removal_source =
        DINOSAUR_PREDICATES.replace("state {", "state { mana A = { black: 2, colorless: 1 };");
    let removed = actions(
        &removal_source,
        "A cast \"Murder\" as $remove targeting $dinosaur;",
    );
    let result = run(&removed, true);
    keyword(&result, "other_dinosaur", "Hexproof", false);
    facts(
        &result,
        &removed,
        &[
            "$other_dinosaur.power = 1;",
            "$other_dinosaur.toughness = 1;",
        ],
    );
    let insufficient = DINOSAUR
        .0
        .replace("[$blocker: 2, B: 3]", "[$blocker: 1, B: 4]");
    run(&insufficient, false);
}

pub(crate) fn splinter_sneak_payment_menace_and_other_ninjas() {
    canonical(SPLINTER);
    let ordinary = SPLINTER.0.replace("as $splinter { owner = A; zone = A.hand; }", "as $splinter { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    let start = actions(&ordinary, "A pass priority;");
    let result = run(&start, true);
    keyword(&result, "splinter", "Menace", true);
    for (alias, power) in [("splinter", 1), ("ninja", 2), ("enemy", 1), ("outsider", 1)] {
        facts(&result, &start, &[&format!("${alias}.power = {power};")]);
    }
    run(
        &actions(
            &ordinary,
            "A attack [$splinter] at B hold; B block [$blocker -> $splinter];",
        ),
        false,
    );
    run(
        &actions(
            &ordinary,
            "A attack [$splinter] at B hold; B block [$blocker -> $splinter, $blocker2 -> $splinter];",
        ),
        true,
    );
    // A Mountain cannot pay the black Sneak cost.
    let swamp = "card \"Swamp\" as $a_swamp_1 { owner = A; controller = A; zone = battlefield; }";
    assert!(SPLINTER.0.contains(swamp));
    let wrong = SPLINTER
        .0
        .replace(swamp, &swamp.replace("\"Swamp\"", "\"Mountain\""));
    run(&wrong, false);
    run(
        &actions(
            SPLINTER.0,
            "A cast $splinter choosing { mode_group 1 = [mode 2]; sacrifice = $returned; };",
        ),
        false,
    );
    let normal = SPLINTER.0.replace(
        swamp,
        &format!("{swamp}\n  card \"Wastes\" as $a_wastes_1 {{ owner = A; controller = A; zone = battlefield; }}"),
    );
    assert_ne!(normal, SPLINTER.0);
    let normal = actions(&normal, "A cast $splinter;");
    facts(
        &run(&normal, true),
        &normal,
        &[
            "$splinter.tapped = false;",
            "$returned.zone = battlefield;",
            "B.life = 20;",
        ],
    );
}

pub(crate) fn raphael_sneak_attacking_scope_and_departure() {
    canonical(RAPHAEL);
    let ordinary = RAPHAEL.0.replace("as $raphael { owner = A; zone = A.hand; }", "as $raphael { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    let initial = actions(&ordinary, "A pass priority;");
    let result = run(&initial, true);
    for alias in ["raphael", "other", "idle", "enemy"] {
        keyword(&result, alias, "Double strike", false);
    }
    let attacking = actions(&ordinary, "A attack [$raphael, $other] at B hold;");
    let result = run(&attacking, true);
    for (alias, value) in [
        ("raphael", true),
        ("other", true),
        ("idle", false),
        ("enemy", false),
    ] {
        keyword(&result, alias, "Double strike", value);
    }
    // Murder is in a later step, so it needs untapped lands for its cost.
    let removal_source = ordinary.replace("state {", "state {\n  card \"Swamp\" as $a_swamp_1 { owner = A; controller = A; zone = battlefield; }\n  card \"Swamp\" as $a_swamp_2 { owner = A; controller = A; zone = battlefield; }");
    assert_ne!(removal_source, ordinary);
    let removed = actions(
        &removal_source,
        "A attack [$raphael, $other] at B hold; A cast \"Murder\" as $remove targeting $raphael;",
    );
    keyword(&run(&removed, true), "other", "Double strike", false);
    // The same friendly creatures do not gain double strike while blocking.
    let enemy_turn = ordinary.replace("active = A", "active = B").replace(
        "holder = A; started_with = A",
        "holder = B; started_with = B",
    );
    let defending = actions(
        &enemy_turn,
        "B attack [$enemy] at A hold; A block [$other -> $enemy];",
    );
    let result = run(&defending, true);
    keyword(&result, "other", "Double strike", false);
    keyword(&result, "enemy", "Double strike", false);
    // One red source. The empty declared pool keeps default completion out.
    let mountain = "card \"Mountain\" as $a_mountain_2";
    assert!(RAPHAEL.0.contains(mountain));
    let one_red = RAPHAEL
        .0
        .replace(mountain, "card \"Wastes\" as $a_wastes_2")
        .replacen("state {", "state {\n  mana A = { red: 0 };", 1);
    run(&one_red, false);
}

pub(crate) fn chandra_loyalty_limit_damage_domain_snapshot_and_expiry() {
    canonical(CHANDRA);
    let plus = "A cast $chandra; A activate $chandra ability printed 1;";
    let source = actions(CHANDRA.0, plus);
    facts(
        &run(&source, true),
        &source,
        &[
            "$chandra.counter[\"loyalty\"] = 6;",
            "$elemental.power = 3;",
        ],
    );
    run(
        &actions(
            CHANDRA.0,
            &format!("{plus} A activate $chandra ability printed 2;"),
        ),
        false,
    );
    for (target, expected) in [
        ("A", "A.life = 18;"),
        ("B", "B.life = 18;"),
        ("$chandra", "$chandra.counter[\"loyalty\"] = 1;"),
    ] {
        let source = actions(
            CHANDRA.0,
            &format!("A cast $chandra; A activate $chandra ability printed 3 targeting {target};"),
        );
        facts(&run(&source, true), &source, &[expected]);
    }
    let paid = CHANDRA.0.replace(
        "mana A = { colorless: 10, red: 3, blue: 4, green: 1 };",
        "mana A = { colorless: 3, red: 1 };",
    );
    let spend = "A cast $chandra; A activate $chandra ability printed 2; A cast $proof targeting $payoff_target; A payment spend red from $chandra; A payment spend red from $chandra; A payment commit;";
    let matched = actions(&paid, spend);
    facts(
        &run(&matched, true),
        &matched,
        &["$proof.zone = A.graveyard;"],
    );
    let source = actions(
        &paid,
        &format!("{spend} A cast \"Scorching Shot\" as $extra targeting $payoff_target;"),
    );
    run(&source, false); // Exactly RR, not an unbounded or larger mana grant.
    let ending = CHANDRA
        .0
        .replace("upcoming = [B, A]", "upcoming = [A, B]")
        .replace(
            "state {",
            "state { card \"Island\" as $draw { owner = A; zone = A.library; }",
        );
    let expiry = actions(
        &ending,
        &format!(
            "{plus} A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;"
        ),
    );
    let result = run(&expiry, true);
    facts(
        &result,
        &expiry,
        &["$elemental.power = 1;", "$elemental.toughness = 1;"],
    );
}

pub(crate) fn mightstone_modes_duration_targets_and_mana_restriction() {
    canonical(STONE);
    let prefix = "A cast $stone; A choose for $stone choice 0 = [1]; A pass priority; B pass priority; A activate $stone ability printed 2;";
    let nonartifact_source = STONE.0.replace(
        "mana A = { colorless: 5 };",
        "mana A = { colorless: 5, red: 1 };",
    );
    // Dragon Fodder's red is available, but its generic symbol cannot use the
    // Mightstone's restricted colorless mana.
    run(
        &actions(
            &nonartifact_source,
            &format!("{prefix} A cast \"Dragon Fodder\" as $bad;"),
        ),
        false,
    );
    let source = actions(
        STONE.0,
        &format!("{prefix} A activate $ability ability printed 1;"),
    );
    facts(&run(&source, true), &source, &["A.life = 21;"]);
    let too_much = STONE
        .0
        .replace("mana_cost = [colorless 2]", "mana_cost = [colorless 3]");
    run(
        &actions(&too_much, &format!("{prefix} A cast $payment;")),
        false,
    );
    run(
        &actions(
            STONE.0,
            "A cast $stone; A choose for $stone choice 0 = [1, 2];",
        ),
        false,
    );
    let shrink = "A cast $stone; A choose for $stone choice 0 = [2]; A choose for $stone choice 0 = $victim; A pass priority; B pass priority;";
    let small = STONE
        .0
        .replace("power = 6; toughness = 6", "power = 5; toughness = 5");
    let source = actions(&small, shrink);
    facts(
        &run(&source, true),
        &source,
        &["$victim.zone = B.graveyard;", "A.cards_drawn = 0;"],
    );
    run(
        &actions(
            STONE.0,
            "A cast $stone; A choose for $stone choice 0 = [2]; A choose for $stone choice 0 = $ability;",
        ),
        false,
    );
    let ending = STONE.0.replace("upcoming = [B, A]", "upcoming = [A, B]");
    let source = actions(
        &ending,
        &format!(
            "{shrink} A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;"
        ),
    );
    facts(
        &run(&source, true),
        &source,
        &["$victim.power = 6;", "$victim.toughness = 6;"],
    );
    // Removing the source after trigger placement does not counter its mode.
    let source = actions(
        STONE.0,
        "A cast $stone; A choose for $stone choice 0 = [2]; A choose for $stone choice 0 = $victim; A cast @bounce as $bounce targeting $stone; A pass priority; B pass priority;",
    );
    facts(
        &run(&source, true),
        &source,
        &["$stone.zone = A.hand;", "$victim.power = 1;"],
    );
}
