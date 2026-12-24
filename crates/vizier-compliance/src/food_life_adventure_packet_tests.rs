//! Assigned Oracle cards exercise their compiled programs, including near misses.
//! These compose existing typed owners; recipient admission remains unverified.
//! Food uses `compiler_food` and the shared token/cost procedures; Adventures use
//! `adventure_layout`. Positive set cases cover creation, exile and resolution;
//! `foundation.effects.food_sacrifice_pump_rejects_nonfood` and
//! `foundation.effects.food_sacrifice_pump_rejects_opponents_food` cover costs.
//! Life triggers use `compiler_triggers/life_gain_counter`; the paired proofs are
//! `foundation.life_gain_source_counter.one_per_event` and
//! `foundation.life_gain_source_counter.opponent_gain_near_miss`.
//! This packet introduces no representation or recipient mapping change.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const PAIR: &str =
    include_str!("../../../compliance/cases/sets/ELD/curious-pair-treats-to-share.mtg");
// These probes mutate local Food and removal definitions from the original inputs.
const HUNTER: &str = include_str!("testdata/gingerbread-hunter-synthetic-mutations.mtg");
const SCAVENGER: &str = include_str!("testdata/hollow-scavenger-synthetic-mutations.mtg");
const SWEET: &str = include_str!("testdata/sweettooth-witch-synthetic-mutations.mtg");
const TEMPTING: &str = include_str!("../../../compliance/cases/sets/ELD/tempting-witch.mtg");
const TEMPTING_COSTS: &str = include_str!("testdata/tempting-witch-synthetic-costs.mtg");
// These mutation probes depend on the original synthetic life-gain spell.
const SCION: &str = include_str!("testdata/scion-synthetic-mutations.mtg");
const AERIALIST: &str = include_str!("testdata/bloodthirsty-aerialist-synthetic-mutations.mtg");
const VASTWOOD: &str =
    include_str!("../../../compliance/cases/sets/ZNR/vastwood-fortification-vastwood-thicket.mtg");

fn input(source: &str, actions: &str) -> (proto::ComplianceInput, vizier_magic::CardPack) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Curious Pair // Treats to Share",
            "Gingerbread Hunter // Puny Snack",
            "Hollow Scavenger // Bakery Raid",
            "Sweettooth Witch",
            "Tempting Witch",
            "Scion of the Swarm",
            "Bloodthirsty Aerialist",
            "Vastwood Fortification // Vastwood Thicket",
            "Dwarven Trader",
            "Charge Through",
            "Twiddle",
            "Urza's Bauble",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let prefix = source.split_once("actions {").unwrap().0;
    let source = format!("{prefix}actions {{ {actions} }}");
    let parsed = parse_input(&source, "food-life-adventure-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    (elaborate_input(parsed, &pack).unwrap(), pack)
}

fn verify(result: &ExecutedFixture, input: &proto::ComplianceInput, legal: bool) -> String {
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}",
        result.report
    );
    let outcomes = &result.report.outcomes;
    assert_eq!(outcomes.len(), input.actions.len());
    assert!(!outcomes.is_empty());
    assert!(
        outcomes[..outcomes.len() - 1]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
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
        assert!(result.report.replay_checked);
    }
    serialize_observation(&observe(result, input).unwrap()).unwrap()
}

fn execute(source: &str, actions: &str, legal: bool) -> (ExecutedFixture, String) {
    let (input, pack) = input(source, actions);
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{actions}: {:?}",
        result.report
    );
    let output = verify(&result, &input, legal);
    (result, output)
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn no_witness(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.contains("as $witness"))
        .collect::<Vec<_>>()
        .join("\n")
}

// Register only the public token produced by the preceding production actions.
// This gives the DSL a test alias; it changes no engine state or card program.
fn use_created_food(source: &str, actions: &str, followup: &str, legal: bool) -> String {
    let (mut result, _) = execute(source, actions, true);
    let tokens = result
        .fixture
        .engine
        .state()
        .objects()
        .iter()
        .filter_map(|(id, object)| object.is_token().then_some(id))
        .collect::<Vec<_>>();
    assert_eq!(tokens.len(), 1, "each card must create exactly one Food");
    let lineage = result
        .fixture
        .engine
        .state()
        .objects()
        .get(tokens[0])
        .unwrap()
        .provenance
        .lineage;
    let mut driver = super::Driver::new(result.fixture.players.clone(), result.lineages);
    driver.next_command = 1_000_000;
    driver.lineages.insert("created_food".to_owned(), lineage);
    let (input, _) = input(source, followup);
    let initial = result.fixture.engine.state().clone();
    let batch_start = result.fixture.engine.batches().len();
    result.report.outcomes.clear();
    for (index, action) in input.actions.iter().enumerate() {
        let next = input
            .actions
            .get(index + 1)
            .and_then(|action| action.kind.as_ref());
        let status = match driver.execute(&mut result.fixture.engine, action, next) {
            Ok(status) => status,
            Err(error) => {
                assert_eq!(
                    error.kind(),
                    crate::ComplianceErrorKind::Invalid,
                    "{followup}: {error}"
                );
                assert_eq!(error.to_string(), "object created_food is not live");
                super::ActionStatus::Rejected(error.to_string())
            }
        };
        let (status, reason) = match status {
            super::ActionStatus::Committed => (proto::ActionResult::Committed, None),
            super::ActionStatus::Suspended => (proto::ActionResult::Suspended, None),
            super::ActionStatus::Cancelled => (proto::ActionResult::Cancelled, None),
            super::ActionStatus::Rejected(reason) => {
                result.report.category = CaseCategory::Illegal;
                result.report.diagnostic = Some(reason.clone());
                (proto::ActionResult::Rejected, Some(reason))
            }
        };
        result
            .report
            .outcomes
            .push(super::action_outcome(index, status, reason));
        if status == proto::ActionResult::Rejected {
            break;
        }
    }
    let replay = vizier_magic::MagicEngine::production_replay(
        initial,
        &result.fixture.engine.batches()[batch_start..],
    )
    .unwrap();
    assert_eq!(replay, *result.fixture.engine.state());
    result.lineages = driver.lineages;
    let output = verify(&result, &input, legal);
    if legal {
        assert!(
            !result
                .fixture
                .engine
                .state()
                .objects()
                .iter()
                .any(|(_, object)| object.provenance.lineage == lineage),
            "the sacrificed token must cease to exist"
        );
    }
    output
}

pub(super) fn every_food_creator_produces_a_food_with_the_printed_life_ability() {
    for (source, creation) in [
        (PAIR, "A cast $pair choosing { mode_group 1 = [mode 2]; };"),
        (
            SCAVENGER,
            "A cast $scavenger choosing { mode_group 1 = [mode 2]; };",
        ),
        (
            HUNTER,
            "A cast $snack choosing { mode_group 1 = [mode 1]; };",
        ),
        (SWEET, "A cast $witch;"),
        (TEMPTING, "A cast $entering_witch;"),
    ] {
        let source = no_witness(source).replace("mana A = {", "mana A = { white: 2,");
        facts(
            &use_created_food(
                &source,
                creation,
                "A activate $created_food ability printed 1;",
                true,
            ),
            &["A.life = 23;"],
        );
        facts(
            &use_created_food(
                &source,
                creation,
                "B activate $created_food ability printed 1;",
                false,
            ),
            &[
                "A.life = 20;",
                "B.life = 20;",
                "$created_food.name = \"Food Token\";",
                "$created_food.card_types = [\"Artifact\"];",
                "$created_food.subtypes = [\"Food\"];",
                "$created_food.colors = [];",
            ],
        );
    }
}

pub(super) fn food_life_activation_requires_two_mana_and_is_a_single_use() {
    let creation = "A cast $pair choosing { mode_group 1 = [mode 2]; };";
    let source = no_witness(PAIR).replace("colorless: 1, green: 2", "colorless: 1, green: 1");
    facts(
        &use_created_food(
            &source,
            creation,
            "A activate $created_food ability printed 1;",
            false,
        ),
        &["A.life = 20;"],
    );
    let source = no_witness(PAIR)
        .replace("mana A = {", "mana A = { blue: 1,")
        .replace(
            "state {",
            "state { card \"Twiddle\" as $tap { owner = A; zone = A.hand; }",
        );
    facts(
        &use_created_food(
            &source,
            creation,
            "A cast $tap targeting $created_food; A choose for $tap choice 0 = tap; A activate $created_food ability printed 1;",
            false,
        ),
        &["A.life = 20;", "$created_food.tapped = true;"],
    );
    let source = no_witness(PAIR).replace("colorless: 1, green: 2", "colorless: 4, green: 1");
    facts(
        &use_created_food(
            &source,
            creation,
            "A activate $created_food ability printed 1; A activate $created_food ability printed 1;",
            false,
        ),
        &["A.life = 23;"],
    );
}

pub(super) fn adventures_exile_allow_the_creature_and_refuse_a_second_adventure() {
    for (source, alias, cast, pt) in [
        (
            PAIR,
            "pair",
            "A cast $pair choosing { mode_group 1 = [mode 2]; };",
            (1, 3),
        ),
        (
            SCAVENGER,
            "scavenger",
            "A cast $scavenger choosing { mode_group 1 = [mode 2]; };",
            (3, 2),
        ),
        (
            HUNTER,
            "snack",
            "A cast $snack choosing { mode_group 1 = [mode 2]; target_group 1 = [$target]; };",
            (5, 5),
        ),
    ] {
        let source = no_witness(source).replace("mana A = {", "mana A = { white: 8,");
        let (_, output) = execute(&source, cast, true);
        facts(&output, &[&format!("${alias}.zone = exile;")]);
        let (mut result, _) = execute(&source, cast, true);
        let lineage = result.lineages.get(alias).unwrap();
        let object = result
            .fixture
            .engine
            .state()
            .objects()
            .iter()
            .find_map(|(id, object)| (object.provenance.lineage == *lineage).then_some(id))
            .unwrap();
        let engine = &mut result.fixture.engine;
        let actor = result.fixture.players["A"];
        let meta = vizier_magic::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: vizier_core::ClientCommandId(1_000_000),
            actor: vizier_core::ActorId(u64::from(actor.0)),
            player: actor,
            base_revision: engine.state().revision(),
            origin: vizier_magic::CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, vizier_magic::MagicCommand::CastSpell { object });
        assert!(
            matches!(outcome, vizier_magic::MagicOutcome::SuspendedPayment(_)),
            "exile permission must proceed to creature payment without a face choice: {outcome:?}"
        );
        let (_, output) = execute(
            &source,
            &format!("{cast} A cast ${alias}; A pass priority; B pass priority;"),
            true,
        );
        facts(
            &output,
            &[
                &format!("${alias}.zone = battlefield;"),
                &format!("${alias}.power = {};", pt.0),
                &format!("${alias}.toughness = {};", pt.1),
            ],
        );
    }
}

pub(super) fn puny_snack_expires_and_a_fizzled_adventure_does_not_grant_exile_casting() {
    let source = no_witness(HUNTER).replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
    let cast = "A cast $snack choosing { mode_group 1 = [mode 2]; target_group 1 = [$target]; };";
    facts(
        &execute(&source, cast, true).1,
        &[
            "$target.power = 1;",
            "$target.toughness = 1;",
            "$snack.zone = exile;",
        ],
    );
    facts(
        &execute(
            &source,
            &format!("{cast} A pass priority; B pass priority;"),
            true,
        )
        .1,
        &[
            "$target.power = 3;",
            "$target.toughness = 3;",
            "$snack.zone = exile;",
            "turn.number = 3;",
        ],
    );
    let source = no_witness(HUNTER).replace("definitions {", "definitions { card @remove { name = \"Review Removal\"; types = [instant]; oracle_text = \"Destroy target creature.\"; }");
    let cast = "A cast $snack hold choosing { mode_group 1 = [mode 2]; target_group 1 = [$target]; }; A cast @remove as $remove targeting $target; A pass priority; B pass priority;";
    facts(
        &execute(&source, cast, true).1,
        &["$snack.zone = A.graveyard;", "$target.zone = B.graveyard;"],
    );
    facts(
        &execute(&source, &format!("{cast} A cast $snack;"), false).1,
        &["$snack.zone = A.graveyard;"],
    );
}

pub(super) fn hollow_scavenger_limit_is_per_instance_and_resets_on_the_opponents_turn() {
    let source = no_witness(SCAVENGER)
        .replace("zone = A.hand;", "zone = battlefield;")
        .replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; } card \"Hollow Scavenger // Bakery Raid\" as $other { owner = A; controller = A; zone = battlefield; } card \"Forest\" as $forest { owner = A; controller = A; zone = battlefield; } card @food as $third_food { owner = A; controller = A; zone = battlefield; }");
    let first = "A activate $scavenger ability printed 1 choosing { sacrifice = $food; };";
    facts(&execute(&source, &format!("{first} A activate $scavenger ability printed 1 choosing {{ sacrifice = $other_food; }};"), false).1, &["$scavenger.power = 5;", "$other_food.zone = battlefield;"]);
    facts(&execute(&source, &format!("{first} A activate $other ability printed 1 choosing {{ sacrifice = $other_food; }};"), true).1,
        &["$scavenger.power = 5;", "$other.power = 5;"]);
    facts(
        &execute(
            &source,
            &format!("{first} A pass priority; B pass priority;"),
            true,
        )
        .1,
        &[
            "$scavenger.power = 3;",
            "$scavenger.toughness = 2;",
            "turn.number = 3;",
        ],
    );
    facts(&execute(&source, &format!("{first} A pass priority; B pass priority; B pass priority; A activate $forest ability printed 1; A activate $scavenger ability printed 1 choosing {{ sacrifice = $other_food; }};"), true).1,
        &["$scavenger.power = 5;", "$scavenger.toughness = 4;", "turn.number = 3;"]);
}

pub(super) fn food_sacrifice_costs_refuse_nonfood_and_opponents_food() {
    for (source, alias, ability, amount) in [
        (SCAVENGER, "scavenger", 1, 0),
        (SWEET, "witch", 2, 2),
        (TEMPTING_COSTS, "witch", 2, 3),
    ] {
        let source = no_witness(source).replace("zone = A.hand;", "zone = battlefield;");
        let action = |food: &str| {
            format!(
                "A activate ${alias} ability printed {ability} choosing {{ sacrifice = ${food}; {} }};",
                if amount == 0 {
                    String::new()
                } else {
                    "target_group 1 = [B];".to_owned()
                }
            )
        };
        for invalid in [
            source.replace("subtypes = [food]", "subtypes = [clue]"),
            source.replace(
                "as $food { owner = A; controller = A;",
                "as $food { owner = B; controller = B;",
            ),
        ] {
            facts(
                &execute(&invalid, &action("food"), false).1,
                &["$food.zone = battlefield;", "B.life = 20;"],
            );
        }
        let source = source.replace("as $food { owner = A;", "as $food { owner = B;");
        let (_, output) = execute(&source, &action("food"), true);
        facts(
            &output,
            &[
                "$food.zone = B.graveyard;",
                &format!("B.life = {};", 20 - amount),
            ],
        );
    }
}

pub(super) fn witches_target_either_player_and_only_tempting_witch_requires_tapping() {
    for (source, alias, amount) in [(SWEET, "witch", 2), (TEMPTING_COSTS, "witch", 3)] {
        let source = no_witness(source).replace("zone = A.hand;", "zone = battlefield;");
        let action = |target: &str| {
            format!(
                "A activate ${alias} ability printed 2 choosing {{ sacrifice = $food; target_group 1 = [{target}]; }};"
            )
        };
        facts(
            &execute(&source, &action("A"), true).1,
            &[&format!("A.life = {};", 20 - amount), "B.life = 20;"],
        );
        facts(
            &execute(&source, &action("$food"), false).1,
            &["$food.zone = battlefield;", "B.life = 20;"],
        );
        let tapped = source.replace("zone = battlefield;", "zone = battlefield; tapped = true;");
        facts(
            &execute(&tapped, &action("B"), amount == 2).1,
            &[&format!("B.life = {};", if amount == 2 { 18 } else { 20 })],
        );
    }
    let source = no_witness(TEMPTING_COSTS);
    facts(&execute(&source, "A cast $entering_witch; A pass priority; B pass priority; A activate $entering_witch ability printed 2 choosing { sacrifice = $food; target_group 1 = [B]; };", false).1, &["B.life = 20;", "$food.zone = battlefield;"]);
    let source = no_witness(SWEET).replace("zone = A.hand;", "zone = battlefield;");
    let source = source.replace(
        "state {",
        "state { card @food as $second_food { owner = A; controller = A; zone = battlefield; }",
    );
    facts(&execute(&source, "A activate $witch ability printed 2 choosing { sacrifice = $food; target_group 1 = [B]; }; A activate $witch ability printed 2 choosing { sacrifice = $second_food; target_group 1 = [B]; };", true).1, &["B.life = 16;", "$witch.tapped = false;"]);
}

pub(super) fn life_gain_creatures_have_flying_and_counters_follow_the_source_incarnation() {
    for (source, alias) in [(SCION, "scion"), (AERIALIST, "aerialist")] {
        let source = source.replace("definitions {", "definitions { card @attacker { name = \"Review Flyer\"; types = [creature]; power = 1; toughness = 1; abilities { keyword flying; } }")
            .replace("state {", "state { card @attacker as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
        execute(
            &source,
            "A attack [$attacker] at B hold; B block [$opposing -> $attacker];",
            true,
        );
        let ground = source.replace("definitions {", "definitions { card @ground { name = \"Review Ground Blocker\"; types = [creature]; power = 1; toughness = 9; }")
            .replace("state {", "state { card @ground as $ground { owner = B; controller = B; zone = battlefield; }");
        execute(
            &ground,
            &format!("A attack [${alias}] at B hold; B block [$ground -> ${alias}];"),
            false,
        );
        let source = source.replace("definitions {", "definitions { card @remove { name = \"Review Removal\"; types = [instant]; oracle_text = \"Destroy target creature.\"; }");
        let actions = format!(
            "A cast $life_spell targeting A hold; A pass priority; B pass priority; A cast @remove as $remove targeting ${alias}; A pass priority; B pass priority;"
        );
        facts(
            &execute(&source, &actions, true).1,
            &[
                &format!("${alias}.zone = B.graveyard;"),
                &format!("${alias}.power = {};", if alias == "scion" { 3 } else { 2 }),
            ],
        );
    }
}

pub(super) fn vastwood_targets_any_creature_and_refuses_a_noncreature_or_tapped_mana_source() {
    let source = VASTWOOD.replace(
        "as $target { owner = A; controller = A;",
        "as $target { owner = B; controller = B;",
    );
    facts(
        &execute(&source, "A cast $fortification targeting $target;", true).1,
        &[
            "$target.counter[\"+1/+1\"] = 1;",
            "$fortification.zone = A.graveyard;",
        ],
    );
    facts(
        &execute(
            VASTWOOD,
            "A cast $fortification targeting $mana_source;",
            false,
        )
        .1,
        &["$fortification.zone = A.hand;"],
    );
    facts(
        &execute(
            VASTWOOD,
            "A play $entering face back; A activate $entering ability printed 2;",
            false,
        )
        .1,
        &["$entering.tapped = true;"],
    );
}
