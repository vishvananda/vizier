//! Recipient impact: the eight catalog cards compose existing prowess, attack
//! requirements, shadow, trample, unearth, combat counters and investigate riders.
//! Owners include `compiler_static`, `compiler_triggers::source_combat_counter`
//! and `compiler_investigate_rider`, with existing keyword/cast-trigger lowering,
//! combat requirements and unearth actions. The assigned set cases and
//! the positive/negative counterexamples below cover payment, pending spells,
//! resolution, combat, departure and cleanup. Foundation proof includes
//! `foundation.effects.unearth_haste` / `foundation.effects.unearth_sorcery_speed`,
//! `foundation.source_combat_counter.double_strike` / `foundation.source_combat_counter.blocked`,
//! `foundation.combat.shadow_blocks_shadow` / `foundation.combat.shadow_rejects_nonshadow_blocker`,
//! `foundation.combat.attacks_each_combat_allows_unable` / `foundation.combat.attacks_each_combat_rejects_omission`,
//! `foundation.casting.prowess_two_noncreature_spells` / `foundation.casting.prowess_creature_near_miss`,
//! `foundation.effects.investigate_rider_distinct_tokens` / `foundation.effects.investigate_rider_target_legality`.
//! No shared representation changes; recipient support remains unverified on
//! this lane. Native replay proof does not establish `PlayerView` admission.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const BULLY: &str = include_str!("testdata/sets-ORI-mage-ring-bully-mutation.mtg");
const SLAYER: &str = include_str!("testdata/sets-TMP-dauthi-slayer-mutation.mtg");
const JUGGERNAUT: &str = include_str!("testdata/sets-BRO-mishra-s-juggernaut-mutation.mtg");
const NEONATE: &str = source!("ISD/bloodcrazed-neonate");
const BLADEMASTER: &str = source!("DKA/markov-blademaster");
const FOUL: &str = include_str!("testdata/sets-MID-foul-play-mutation.mtg");
const CHASE: &str = include_str!("testdata/sets-MKM-the-chase-is-on-mutation.mtg");
const ARRIVAL: &str = include_str!("testdata/sets-MKM-auspicious-arrival-mutation.mtg");

fn execute(
    source: &str,
    count: usize,
    expected: CaseCategory,
) -> (ExecutedFixture, proto::ComplianceInput) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Mage-Ring Bully",
            "Dauthi Slayer",
            "Mishra's Juggernaut",
            "Bloodcrazed Neonate",
            "Markov Blademaster",
            "Foul Play",
            "The Chase Is On",
            "Auspicious Arrival",
            "Memnite",
            "Reach Through Mists",
            "Balduvian Bears",
            "Dauthi Marauder",
            "Urza's Bauble",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let mut parsed = parse_input(source, "combat-investigate-packet.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let executed =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{error}\n{source}"));
    assert_eq!(
        executed.report.category, expected,
        "{source}\n{:?}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let prior = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..prior]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        executed.report
    );
    if expected == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    } else {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    (executed, input)
}

fn run(source: &str, count: usize, expected: CaseCategory) -> String {
    let (executed, input) = execute(source, count, expected);
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn append(source: &str, body: &str) -> String {
    format!("{} {body} }}", source.trim_end().strip_suffix('}').unwrap())
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn required_attackers_and_prowess_use_catalog_text() {
    for (source, alias) in [(BULLY, "bully"), (SLAYER, "slayer"), (NEONATE, "neonate")] {
        run(
            &actions(source, "A attack [] at B hold;"),
            usize::MAX,
            CaseCategory::Illegal,
        );
        let tapped = source.replace(
            "controlled_since = before_current_turn;",
            "controlled_since = before_current_turn; tapped = true;",
        );
        run(
            &actions(&tapped, "A attack [] at B hold;"),
            usize::MAX,
            CaseCategory::Legal,
        );
        let sick = source.replace("owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn;", "owner = A; zone = hand;").replace("mana A = { blue: 1 };", "").replace("state {", "state { mana A = { colorless: 1, red: 1, black: 2 };");
        run(
            &actions(&sick, &format!("A cast ${alias}; A attack [] at B hold;")),
            usize::MAX,
            CaseCategory::Legal,
        );
        facts(
            &run(
                &actions(source, &format!("A attack [${alias}] at B;")),
                usize::MAX,
                CaseCategory::Legal,
            ),
            &["B.life = 18;"],
        );
    }
    let creature = BULLY.replace(
        "card \"Reach Through Mists\" as $spell",
        "card \"Memnite\" as $spell",
    );
    facts(
        &run(
            &actions(&creature, "A cast $spell; A attack [$bully] at B;"),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["$bully.power = 2;", "$bully.toughness = 2;", "B.life = 18;"],
    );
    let opponent = BULLY
        .replace("state {", "state { mana B = { blue: 1 };")
        .replace(
            "card \"Reach Through Mists\" as $spell { owner = A;",
            "card \"Reach Through Mists\" as $spell { owner = B;",
        )
        .replace(
            "card \"Urza's Bauble\" as $drawn { owner = A;",
            "card \"Urza's Bauble\" as $drawn { owner = B;",
        );
    facts(
        &run(
            &actions(
                &opponent,
                "A pass priority; B cast $spell; A attack [$bully] at B;",
            ),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["$bully.power = 2;", "$bully.toughness = 2;", "B.life = 18;"],
    );
    let repeated = BULLY.replace("blue: 1", "blue: 2").replace(
        "state {",
        "state { card \"Urza's Bauble\" as $second_draw { owner = A; zone = library; }",
    );
    facts(
        &run(
            &actions(
                &repeated,
                "A cast $spell; A cast \"Reach Through Mists\" as $second; A attack [$bully] at B;",
            ),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["$bully.power = 4;", "$bully.toughness = 4;", "B.life = 16;"],
    );
    let expired = BULLY
        .replace(
            "phase = precombat_main; step = none",
            "phase = ending; step = end",
        )
        .replace(
            "state {",
            "state { card \"Urza's Bauble\" as $next_draw { owner = B; zone = library; }",
        );
    facts(
        &run(
            &actions(&expired, "A cast $spell; A pass priority; B pass priority;"),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &[
            "$bully.power = 2;",
            "$bully.toughness = 2;",
            "turn.number = 3;",
        ],
    );
}

pub(crate) fn shadow_and_source_counters_are_restricted() {
    run(SLAYER, usize::MAX, CaseCategory::Illegal);
    let shadow = SLAYER.replace(
        "card \"Balduvian Bears\" as $blocker {",
        "card \"Dauthi Marauder\" as $blocker { counters = {\"-1/-1\": 1, \"+0/+1\": 2};",
    );
    facts(
        &run(&shadow, usize::MAX, CaseCategory::Legal),
        &[
            "$slayer.zone = A.graveyard;",
            "$blocker.zone = B.graveyard;",
            "B.life = 20;",
        ],
    );
    let defending = SLAYER.replace("active = A", "active = B").replace(
        "holder = A; started_with = A",
        "holder = B; started_with = B",
    );
    run(
        &actions(
            &defending,
            "B attack [$blocker] at A hold; A block [$slayer -> $blocker];",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let shadow_defending = shadow.replace("active = A", "active = B").replace(
        "holder = A; started_with = A",
        "holder = B; started_with = B",
    );
    facts(
        &run(
            &actions(
                &shadow_defending,
                "B attack [$blocker] at A hold; A block [$slayer -> $blocker];",
            ),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["A.life = 20;"],
    );
    for (source, alias) in [(NEONATE, "neonate"), (BLADEMASTER, "blademaster")] {
        let blocked = source.replace("state {", "definitions { card @wall { name = \"Generic Combat Counter Blocker\"; types = [creature]; power = 0; toughness = 10; } } state { card @wall as $wall { owner = B; controller = B; zone = battlefield; }");
        let output = run(
            &actions(
                &blocked,
                &format!("A attack [${alias}] at B hold; B block [$wall -> ${alias}];"),
            ),
            usize::MAX,
            CaseCategory::Legal,
        );
        facts(&output, &["B.life = 20;"]);
        assert!(!output.contains(&format!("${alias}.counter[\"+1/+1\"]")));
        let other = source.replace("state {", "definitions { card @other { name = \"Generic Other Attacker\"; types = [creature]; power = 2; toughness = 2; } } state { card @other as $other { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
        let other = if alias == "neonate" {
            other.replace(
                "zone = battlefield; controlled_since = before_current_turn; }\n}",
                "zone = battlefield; controlled_since = before_current_turn; tapped = true; }\n}",
            )
        } else {
            other
        };
        let output = run(
            &actions(&other, "A attack [$other] at B;"),
            usize::MAX,
            CaseCategory::Legal,
        );
        facts(&output, &["B.life = 18;"]);
        assert!(!output.contains(&format!("${alias}.counter[\"+1/+1\"]")));
    }
}

pub(crate) fn unearth_enforces_cost_timing_and_departure() {
    run(
        &actions(
            JUGGERNAUT,
            "A activate $juggernaut ability printed 3; A attack [] at B hold;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    run(
        &actions(
            JUGGERNAUT,
            "A attack [] at B hold; A activate $juggernaut ability printed 3;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    for source in [
        JUGGERNAUT.replace("colorless: 5", "colorless: 4"),
        JUGGERNAUT.replace("colorless: 5, red: 1", "colorless: 6"),
        JUGGERNAUT.replace("zone = graveyard", "zone = hand"),
    ] {
        run(
            &actions(&source, "A activate $juggernaut ability printed 3;"),
            usize::MAX,
            CaseCategory::Illegal,
        );
    }
    let stacked = JUGGERNAUT.replace("colorless: 5, red: 1", "colorless: 10, red: 2");
    run(
        &actions(
            &stacked,
            "A activate $juggernaut ability printed 3 hold; A activate $juggernaut ability printed 3;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    for spell in ["Unsummon", "Murder"] {
        let source = JUGGERNAUT.replace(
            "colorless: 5, red: 1",
            "colorless: 6, red: 1, blue: 1, black: 2",
        );
        facts(
            &run(
                &actions(
                    &source,
                    &format!(
                        "A activate $juggernaut ability printed 3; A cast \"{spell}\" as $leave targeting $juggernaut;"
                    ),
                ),
                usize::MAX,
                CaseCategory::Legal,
            ),
            &["$juggernaut.zone = exile;"],
        );
    }
    let source = append(
        JUGGERNAUT,
        "A pass priority; B pass priority; A pass priority; B pass priority; A pass priority; B pass priority;",
    );
    facts(
        &run(&source, usize::MAX, CaseCategory::Legal),
        &["$juggernaut.zone = exile;", "B.life = 17;"],
    );
}

pub(crate) fn investigate_riders_pay_for_clues_and_recheck_targets() {
    for (source, spell, target, cost) in [
        (FOUL, "foul_play", "small", "colorless: 1"),
        (CHASE, "chase", "subject", "colorless: 2"),
        (ARRIVAL, "arrival", "subject", "colorless: 1"),
    ] {
        let paid = source
            .replace(
                cost,
                if spell == "chase" {
                    "colorless: 4"
                } else {
                    "colorless: 3"
                },
            )
            .replace(
                "state {",
                "state { card \"Urza's Bauble\" as $draw { owner = A; zone = library; }",
            );
        let body = format!(
            "A cast ${spell} targeting ${target}; A activate $created_token_1 ability printed 1;"
        );
        let (executed, input) = execute(&actions(&paid, &body), usize::MAX, CaseCategory::Legal);
        facts(
            &serialize_observation(&observe(&executed, &input).unwrap()).unwrap(),
            &["$draw.zone = A.hand;", "A.cards_drawn = 1;"],
        );
        assert!(
            !crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages)
                .contains_key("created_token_1")
        );
        let short = paid.replace(
            if spell == "chase" {
                "colorless: 4"
            } else {
                "colorless: 3"
            },
            if spell == "chase" {
                "colorless: 3"
            } else {
                "colorless: 2"
            },
        );
        run(&actions(&short, &body), usize::MAX, CaseCategory::Illegal);
        let removal = source.replacen("state {", "state {\n  card \"Swamp\" as $remove_black_one { owner = A; zone = battlefield; }\n  card \"Swamp\" as $remove_black_two { owner = A; zone = battlefield; }\n  card \"Wastes\" as $remove_generic { owner = A; zone = battlefield; }", 1);
        let (executed, input) = execute(
            &actions(
                &removal,
                &format!(
                    "A cast ${spell} targeting ${target} hold; A cast \"Murder\" as $remove targeting ${target};"
                ),
            ),
            usize::MAX,
            CaseCategory::Legal,
        );
        facts(
            &serialize_observation(&observe(&executed, &input).unwrap()).unwrap(),
            &[
                &format!("${spell}.zone = A.graveyard;"),
                "A.cards_drawn = 0;",
            ],
        );
        assert!(
            !crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages)
                .contains_key("created_token_1")
        );
    }
    run(
        &actions(FOUL, "A cast $foul_play targeting $large;"),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let pumped = FOUL.replacen(
        "state {",
        "state { card \"Forest\" as $pump_green { owner = A; zone = battlefield; }",
        1,
    );
    let (executed, input) = execute(
        &actions(
            &pumped,
            "A cast $foul_play targeting $small hold; A cast \"Giant Growth\" as $pump targeting $small;",
        ),
        usize::MAX,
        CaseCategory::Legal,
    );
    facts(
        &serialize_observation(&observe(&executed, &input).unwrap()).unwrap(),
        &["$small.zone = battlefield;", "$small.power = 5;"],
    );
    assert!(
        !crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages)
            .contains_key("created_token_1")
    );
}

pub(crate) fn temporary_investigate_riders_expire_at_cleanup() {
    for (source, spell, power, toughness, keyword) in [
        (CHASE, "chase", 4, 2, true),
        (ARRIVAL, "arrival", 3, 3, false),
    ] {
        let source = source
            .replace(
                "phase = precombat_main; step = none",
                "phase = ending; step = end",
            )
            .replace(
                "state {",
                "state { card \"Forest\" as $draw { owner = B; zone = library; }",
            );
        let source = actions(
            &source,
            &format!("A cast ${spell} targeting $subject; A pass priority; B pass priority;"),
        );
        for (count, expired) in [(1, false), (usize::MAX, true)] {
            let (executed, input) = execute(&source, count, CaseCategory::Legal);
            facts(
                &serialize_observation(&observe(&executed, &input).unwrap()).unwrap(),
                &[
                    &format!("$subject.power = {};", if expired { 1 } else { power }),
                    &format!(
                        "$subject.toughness = {};",
                        if expired {
                            if keyword { 2 } else { 1 }
                        } else {
                            toughness
                        }
                    ),
                    "$created_token_1.zone = battlefield;",
                ],
            );
            if keyword {
                let engine = &executed.fixture.engine;
                let aliases = crate::observe::live_aliases(engine, &executed.lineages);
                let current = engine.current_characteristics(aliases["subject"]).unwrap();
                let id = engine
                    .card_pack()
                    .catalog()
                    .registries
                    .keywords
                    .id_for("First strike")
                    .unwrap();
                assert_eq!(current.keywords.contains(&id), !expired);
            }
            if expired {
                facts(
                    &serialize_observation(&observe(&executed, &input).unwrap()).unwrap(),
                    &["turn.number = 3;"],
                );
            }
        }
    }
}
