//! Recipient impact: these catalog cards compose existing Flying, Vigilance,
//! untap-maximum, self-pump, artifact-count, conditional-source, Adventure,
//! Treasure, draw/discard and entry-counter shapes. No production shape changes.
//! Positive and negative foundation IDs are linked in the support shards; the
//! tests below cover the catalog compositions and their resolution/zone edges.
//! `execute_mode_choice` now refuses unoffered explicit cast modes; paired proofs
//! are `foundation.casting.adventure_sorcery_exiles_and_casts_main` and
//! `foundation.casting.adventure_exile_rejects_spell_face`.
//! `PlayerView` admission is unverified on this worker base; these are native proofs.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}

const PERCHER: &str = include_str!("testdata/battlefield-percher-probe.mtg");
const SYNERGIST: &str = include_str!("testdata/guidelight-synergist-probe.mtg");
const DRAGON: &str = source!("CLB/young-red-dragon-bathe-in-gold");
const ANGEL: &str = source!("ALA/stoic-angel");
const SHINECHASER: &str = include_str!("testdata/shinechaser-probe.mtg");
const LOOKOUT: &str = source!("FDN/strix-lookout");
const CRANES: &str = include_str!("testdata/supply-line-cranes-probe.mtg");
const CARDS: [(&str, &str, bool); 7] = [
    ("Battlefield Percher", PERCHER, false),
    ("Guidelight Synergist", SYNERGIST, false),
    ("Young Red Dragon // Bathe in Gold", DRAGON, false),
    ("Stoic Angel", ANGEL, true),
    ("Shinechaser", SHINECHASER, true),
    ("Strix Lookout", LOOKOUT, true),
    ("Supply-Line Cranes", CRANES, false),
];

fn run(source: &str, count: usize, legal: bool) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        let mut names = CARDS.iter().map(|(name, ..)| *name).collect::<Vec<_>>();
        names.extend([
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Seeker of Skybreak",
            "Smelt",
            "Urza's Bauble",
        ]);
        CasePackCompiler::for_named_cards(&names).unwrap()
    });
    let mut parsed = parse_input(source, "flying-static-counterexample.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap_or_else(|e| panic!("{e}\n{source}"));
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
    if !legal {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert_ne!(
            result.report.diagnostic.as_deref(),
            Some("no_priority"),
            "{source}"
        );
        return String::new();
    }
    assert!(result.report.replay_checked);
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn combat(source: &str, name: &str, keyword: Option<&str>, blocks: bool) -> String {
    let header = source
        .split_once("defaults = isolated_action_v3;")
        .unwrap()
        .0;
    let keyword = keyword.map_or(String::new(), |k| format!("abilities {{ keyword {k}; }}"));
    let (controller, opponent, body) = if blocks {
        (
            "B",
            "A",
            "A attack [$other] at B hold; B block [$subject -> $other];",
        )
    } else {
        (
            "A",
            "B",
            "A attack [$subject] at B hold; B block [$other -> $subject];",
        )
    };
    format!(
        r#"{header}defaults = isolated_action_v3;
definitions {{
  card @other {{ name = "Generic Durable Combat Creature"; types = [creature]; power = 0; toughness = 10; {keyword} }}
}}
state {{
  card "{name}" as $subject {{ owner = {controller}; controller = {controller}; zone = battlefield; controlled_since = before_current_turn; }}
  card @other as $other {{ owner = {opponent}; controller = {opponent}; zone = battlefield; controlled_since = before_current_turn; }}
}}
actions {{ {body} }}
"#
    )
}

pub(crate) fn catalog_flying_and_vigilance_obey_combat_boundaries() {
    for (name, source, vigilance) in CARDS {
        for keyword in [None, Some("flying"), Some("reach")] {
            let output = run(
                &combat(source, name, keyword, false),
                usize::MAX,
                keyword.is_some(),
            );
            if keyword.is_some() {
                facts(
                    &output,
                    &[if vigilance {
                        "$subject.tapped = false;"
                    } else {
                        "$subject.tapped = true;"
                    }],
                );
            }
        }
    }
}

pub(crate) fn percher_restriction_pump_payment_repetition_and_expiration() {
    for keyword in [None, Some("reach"), Some("flying")] {
        run(
            &combat(PERCHER, "Battlefield Percher", keyword, true),
            usize::MAX,
            keyword == Some("flying"),
        );
    }
    let source = PERCHER
        .replace("mana B", "mana A")
        .replace("black: 1, colorless: 1", "black: 2, colorless: 2")
        .replace("owner = B; controller = B;", "owner = A; controller = A;")
        .replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        );
    let source = actions(
        &source,
        "A activate $percher ability printed 3; A activate $percher ability printed 3;",
    );
    facts(
        &run(&source, 1, true),
        &["$percher.power = 3;", "$percher.toughness = 3;"],
    );
    facts(
        &run(&source, 2, true),
        &[
            "$percher.power = 4;",
            "$percher.toughness = 4;",
            "$percher.tapped = false;",
        ],
    );
    let expired = actions(
        &source,
        "A activate $percher ability printed 3; A activate $percher ability printed 3; checkpoint; A pass priority; B pass priority;",
    );
    facts(
        &run(&expired, usize::MAX, true),
        &[
            "$percher.power = 2;",
            "$percher.toughness = 2;",
            "turn.active_player = B;",
        ],
    );
    for mana in ["black: 1", "colorless: 2"] {
        run(&source.replace("black: 2, colorless: 2", mana), 1, false);
    }
}

pub(crate) fn artifact_count_tracks_control_entry_departure_and_self() {
    facts(
        &run(SYNERGIST, 1, true),
        &[
            "$synergist.power = 3;",
            "$synergist.toughness = 4;",
            "B.life = 17;",
        ],
    );
    facts(
        &run(SYNERGIST, usize::MAX, true),
        &["$synergist.power = 2;", "$borrowed.zone = B.graveyard;"],
    );
    let two_mountains = SYNERGIST.replace(
        "state {",
        "state {\n  card \"Mountain\" as $a_mountain_2 { owner = A; controller = A; zone = battlefield; }",
    );
    assert_ne!(two_mountains, SYNERGIST);
    let source = actions(
        &two_mountains,
        "A cast \"Smelt\" as $first targeting $owned; A cast \"Smelt\" as $last targeting $borrowed;",
    );
    facts(
        &run(&source, usize::MAX, true),
        &["$synergist.power = 1;", "$synergist.toughness = 4;"],
    );
    let source = actions(SYNERGIST, "A cast $hand;");
    facts(
        &run(&source, usize::MAX, true),
        &["$synergist.power = 4;", "$hand.zone = battlefield;"],
    );
}

pub(crate) fn shinechaser_conditions_are_independent_boolean_and_live() {
    for (artifact, enchantment, expected) in [
        (true, true, 3),
        (true, false, 2),
        (false, true, 2),
        (false, false, 1),
    ] {
        let mut source = actions(SHINECHASER, "A attack [$shinechaser] at B;");
        if !artifact {
            source = source.replace(
                "as $artifact { owner = A; controller = A;",
                "as $artifact { owner = A; controller = B;",
            );
        }
        if !enchantment {
            source = source.replace(
                "as $enchantment { owner = A; controller = A;",
                "as $enchantment { owner = A; controller = B;",
            );
        }
        facts(
            &run(&source, usize::MAX, true),
            &[
                &format!("$shinechaser.power = {expected};"),
                &format!("$shinechaser.toughness = {expected};"),
                "$shinechaser.tapped = false;",
            ],
        );
    }
    let borrowed = actions(SHINECHASER, "A attack [$shinechaser] at B;")
        .replace("as $artifact { owner = A;", "as $artifact { owner = B;")
        .replace(
            "as $enchantment { owner = A;",
            "as $enchantment { owner = B;",
        );
    facts(
        &run(&borrowed, usize::MAX, true),
        &["$shinechaser.power = 3;", "$shinechaser.toughness = 3;"],
    );
    let opposing = actions(SHINECHASER, "A pass priority;").replace(
        "card \"Shinechaser\" as $shinechaser { owner = A; controller = A;",
        "card \"Shinechaser\" as $shinechaser { owner = A; controller = B;",
    );
    facts(
        &run(&opposing, usize::MAX, true),
        &["$shinechaser.power = 2;", "$shinechaser.toughness = 2;"],
    );
    let duplicates = actions(SHINECHASER, "A attack [$shinechaser] at B;").replace(
        "state {",
        "state {\n  card \"Urza's Bauble\" as $second_artifact { owner = B; controller = A; zone = battlefield; }\n  card \"Seal of Cleansing\" as $second_enchantment { owner = B; controller = A; zone = battlefield; }",
    );
    facts(
        &run(&duplicates, usize::MAX, true),
        &["$shinechaser.power = 3;", "$shinechaser.toughness = 3;"],
    );
    facts(
        &run(SHINECHASER, 2, true),
        &["$shinechaser.power = 2;", "$shinechaser.toughness = 2;"],
    );
    facts(
        &run(SHINECHASER, usize::MAX, true),
        &["$shinechaser.power = 1;", "$shinechaser.toughness = 1;"],
    );
}

pub(crate) fn adventure_creates_treasure_and_grants_only_main_face_cast() {
    facts(
        &run(DRAGON, 1, true),
        &[
            "$adventure.zone = exile;",
            "$created_token_1.name = \"Treasure Token\";",
            "$created_token_1.controller = A;",
            "$created_token_1.card_types = [\"Artifact\"];",
            "$created_token_1.subtypes = [\"Treasure\"];",
            "$created_token_1.colors = [];",
            "battlefield.objects = [$created_token_1, $target];",
        ],
    );
    let created = run(DRAGON, 1, true);
    assert!(!created.contains("$created_token_1.power ="));
    assert!(!created.contains("$created_token_1.toughness ="));
    facts(
        &run(DRAGON, usize::MAX, true),
        &[
            "$adventure.zone = battlefield;",
            "$adventure.name = \"Young Red Dragon\";",
            "$target.zone = B.hand;",
            "$payoff.zone = A.graveyard;",
            "A.life = 20;",
        ],
    );
    let unearned = actions(
        &DRAGON.replace("zone = A.hand;", "zone = exile;"),
        "A cast $adventure;",
    );
    run(&unearned, usize::MAX, false);
    let repeat = actions(
        DRAGON,
        "A cast $adventure choosing { mode_group 1 = [mode 2]; }; A cast $adventure choosing { mode_group 1 = [mode 2]; };",
    );
    run(&repeat, usize::MAX, false);
    // Flying would allow this block, so its rejection proves the can't-block clause.
    run(
        &combat(
            DRAGON,
            "Young Red Dragon // Bathe in Gold",
            Some("flying"),
            true,
        ),
        usize::MAX,
        false,
    );
}

pub(crate) fn lookout_draws_before_choice_and_enforces_tap_and_mana_costs() {
    facts(
        &run(LOOKOUT, 1, true),
        &["$lookout.tapped = false;", "B.life = 19;"],
    );
    let existing = LOOKOUT.replace("choice 0 = $drawn", "choice 0 = $kept");
    facts(
        &run(&existing, usize::MAX, true),
        &[
            "$kept.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
            "$lookout.tapped = true;",
        ],
    );
    let island =
        "card \"Island\" as $a_island_1 { owner = A; controller = A; zone = battlefield; }";
    let wastes =
        "card \"Wastes\" as $a_wastes_1 { owner = A; controller = A; zone = battlefield; }";
    assert!(LOOKOUT.contains(island) && LOOKOUT.contains(wastes));
    for source in [
        LOOKOUT.replace(wastes, ""),
        LOOKOUT.replace(island, &island.replace("\"Island\"", "\"Wastes\"")),
    ] {
        assert_ne!(source, LOOKOUT);
        run(
            &actions(&source, "A activate $lookout ability printed 2;"),
            usize::MAX,
            false,
        );
    }
    // Enough lands for every payment, so each refusal below is not about mana.
    let more_lands = LOOKOUT.replace(
        "state {",
        "state {\n  card \"Island\" as $a_island_2 { owner = A; controller = A; zone = battlefield; }\n  card \"Wastes\" as $a_wastes_2 { owner = A; controller = A; zone = battlefield; }",
    );
    assert_ne!(more_lands, LOOKOUT);
    let fresh = more_lands.replace(
        "zone = battlefield; controlled_since = before_current_turn;",
        "zone = A.hand;",
    );
    assert_ne!(fresh, more_lands);
    run(
        &actions(
            &fresh,
            "A cast $lookout; A activate $lookout ability printed 2;",
        ),
        usize::MAX,
        false,
    );
    let repeat = actions(
        &more_lands,
        "A activate $lookout ability printed 2; A choose for $lookout choice 0 = $drawn; A activate $lookout ability printed 2;",
    );
    run(&repeat, usize::MAX, false);
}

pub(crate) fn stoic_angel_limits_both_players_only_while_present() {
    facts(
        &run(ANGEL, usize::MAX, true),
        &[
            "$chosen.tapped = false;",
            "$other.tapped = true;",
            "$land.tapped = false;",
        ],
    );
    let swapped = ANGEL
        .replace("= A", "= TEMP")
        .replace("= B", "= A")
        .replace("= TEMP", "= B")
        .replace("[B, A]", "[A, B]")
        .replace("[A]", "[B]")
        .replace("  B pass", "  A pass")
        .replace("  B choose", "  A choose");
    facts(
        &run(&swapped, usize::MAX, true),
        &[
            "$chosen.tapped = false;",
            "$other.tapped = true;",
            "turn.active_player = A;",
        ],
    );
    let absent = actions(
        &ANGEL.replace(
            "card \"Stoic Angel\" as $angel { owner = A; controller = A; zone = battlefield;",
            "card \"Stoic Angel\" as $angel { owner = A; controller = A; zone = A.graveyard;",
        ),
        "B pass priority;",
    );
    facts(
        &run(&absent, usize::MAX, true),
        &[
            "$chosen.tapped = false;",
            "$other.tapped = false;",
            "$land.tapped = false;",
        ],
    );
    run(
        &ANGEL.replace("choice 0 = $chosen", "choice 0 = $land"),
        usize::MAX,
        false,
    );
    let outside = ANGEL.replace(
        "state {",
        "state {\n  card \"Seeker of Skybreak\" as $seeker { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }",
    );
    let outside = actions(
        &outside,
        "B pass priority; B choose for $angel choice 0 = $chosen; B activate $seeker ability printed 1 targeting $other;",
    );
    facts(
        &run(&outside, usize::MAX, true),
        &["$chosen.tapped = false;", "$other.tapped = false;"],
    );
}

pub(crate) fn cranes_entry_counter_can_target_self_but_not_noncreatures() {
    facts(
        &run(
            &CRANES.replace("choice 0 = $recipient", "choice 0 = $cranes"),
            usize::MAX,
            true,
        ),
        &[
            "$cranes.counter[\"+1/+1\"] = 1;",
            "$cranes.power = 3;",
            "$cranes.toughness = 5;",
            "$recipient.power = 2;",
        ],
    );
    let invalid = CRANES.replace(
        "card \"Balduvian Bears\" as $recipient",
        "card \"Urza's Bauble\" as $recipient",
    );
    run(&invalid, 2, false);
}
