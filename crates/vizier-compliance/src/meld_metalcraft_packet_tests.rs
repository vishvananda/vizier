//! Recipient impact: these eight cards compose existing meld, modal entry/attack,
//! temporary creature-set modifiers, Metalcraft, Hellbent, Retrace and token shapes.
//! Owners: existing meld/modal continuations, combat/payment, conditional statics,
//! and source-entry creature-set effects. Canonical set IDs and the counterexamples
//! below exercise payments, trigger decisions, resolution, departure and cleanup.
//! Both execution paths are compared; unified publication admission is unverified.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        )
    };
}
const TOWN: (&str, &str) = case!("EMN/hanweir-the-writhing-township");
const HOST: (&str, &str) = case!("EMN/chittering-host");
const GLEE: (&str, &str) = (
    include_str!("testdata/nihilistic-glee-probe.mtg"),
    include_str!("testdata/nihilistic-glee-probe.check"),
);
const SKY: (&str, &str) = (
    include_str!("testdata/call-the-skybreaker-probe.mtg"),
    include_str!("testdata/call-the-skybreaker-probe.check"),
);
const MISHRA: (&str, &str) = (
    include_str!("testdata/mishra-lost-to-phyrexia-probe.mtg"),
    include_str!("testdata/mishra-lost-to-phyrexia-probe.check"),
);
const SUN: (&str, &str) = case!("SOM/auriok-sunchaser");
const BRIGADE: (&str, &str) = case!("SOM/ezuri-s-brigade");
const GIANT: (&str, &str) = case!("GN2/earthshaker-giant");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Hanweir, the Writhing Township",
            "Hanweir Battlements",
            "Hanweir Garrison",
            "Chittering Host",
            "Graf Rats",
            "Midnight Scavengers",
            "Nihilistic Glee",
            "Call the Skybreaker",
            "Mishra, Lost to Phyrexia",
            "Auriok Sunchaser",
            "Ezuri's Brigade",
            "Earthshaker Giant",
            "Hymn of Rebirth",
            "Balduvian Bears",
            "Urza's Bauble",
            "Welding Jar",
            "Maze of Ith",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, expected: CaseCategory) -> String {
    let parsed = parse_input(source, "meld-metalcraft-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut outputs = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let mut fixture = build_fixture(&input, pack.clone()).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let result = execute_fixture_with_path(fixture, &input, path);
        if let Err(error) = &result
            && path == ExecutionPath::PlayerView
            && expected == CaseCategory::Illegal
            && error.kind() == crate::ComplianceErrorKind::RecipientRejected
        {
            // A legality refusal is accepted only after its entire setup
            // succeeds. Coverage, export, vocabulary and budget errors fail.
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            if prefix.actions.is_empty() {
                prefix.actions = parse_input(&actions(source, "A pass priority;"), "root.mtg")
                    .unwrap()
                    .actions;
            }
            let mut prefixes = Vec::new();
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
                prefixes.push(serialize_observation(&observe(&done, &prefix).unwrap()).unwrap());
            }
            assert_eq!(prefixes[0], prefixes[1]);
            continue;
        }
        let done = result.unwrap_or_else(|error| panic!("{path:?}: {error}\n{source}"));
        assert_eq!(
            done.report.category, expected,
            "{path:?}: {:?}\n{source}",
            done.report
        );
        assert_eq!(done.report.outcomes.len(), input.actions.len());
        let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            done.report.outcomes[..preceding].iter().all(|outcome| {
                matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                )
            }),
            "{path:?}: {:?}",
            done.report
        );
        if expected == CaseCategory::Illegal {
            assert_eq!(
                done.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        } else {
            assert!(done.report.replay_checked);
        }
        outputs.push(serialize_observation(&observe(&done, &input).unwrap()).unwrap());
    }
    if outputs.len() == 2 {
        assert_eq!(
            outputs[0], outputs[1],
            "native/recipient observations diverged"
        );
    }
    outputs.remove(0)
}
fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}
fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| matches_fact(line, fact)),
            "missing {fact}: {output}"
        );
    }
}
fn matches_fact(actual: &str, expected: &str) -> bool {
    if actual == expected {
        return true;
    }
    let unordered = |line: &str| {
        let (field, value) = line.split_once(" = [")?;
        if field != "battlefield.objects"
            && ![".colors", ".card_types", ".subtypes", ".supertypes"]
                .iter()
                .any(|suffix| field.ends_with(suffix))
        {
            return None;
        }
        let body = value.strip_suffix("];")?;
        let mut items = body.split(", ").map(str::to_owned).collect::<Vec<_>>();
        items.sort();
        Some((field.to_owned(), items))
    };
    matches!((unordered(actual), unordered(expected)), (Some(a), Some(b)) if a == b)
}

fn state(source: &str, extra: &str) -> String {
    source.replacen("state {", &format!("state {{\n{extra}"), 1)
}
fn definition(source: &str, extra: &str) -> String {
    if source.contains("definitions {") {
        source.replacen("definitions {", &format!("definitions {{\n{extra}"), 1)
    } else {
        source.replacen(
            "state {",
            &format!("definitions {{\n{extra}\n}}\n\nstate {{"),
            1,
        )
    }
}
fn body(source: &str) -> &str {
    source
        .split_once("actions {")
        .unwrap()
        .1
        .rsplit_once('}')
        .unwrap()
        .0
}

pub(crate) fn canonical_cards_match_in_both_execution_paths() {
    for (source, check) in [TOWN, HOST, GLEE, SKY, MISHRA, SUN, BRIGADE, GIANT] {
        let output = run(source, CaseCategory::Legal);
        for fact in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            facts(&output, &[fact]);
        }
    }
}

pub(crate) fn glee_restrictions_costs_and_activation_time_condition() {
    // The second ability cannot be activated while holding the discard card.
    run(
        &actions(GLEE.0, "A activate $glee ability printed 2;"),
        CaseCategory::Illegal,
    );
    for target in ["A", "$glee"] {
        run(
            &actions(
                GLEE.0,
                &format!(
                    "A activate $glee ability printed 1 targeting {target} choosing {{ discard = $discard; }};"
                ),
            ),
            CaseCategory::Illegal,
        );
    }
    // No black source, then too few sources.
    let no_black = GLEE.0.replace(
        "card \"Swamp\" as $a_swamp_1 ",
        "card \"Island\" as $a_swamp_1 ",
    );
    let line = |alias: &str| {
        GLEE.0
            .lines()
            .find(|line| line.contains(alias))
            .expect("declared land")
    };
    let too_few = GLEE
        .0
        .replace(line("$a_island_2 "), "")
        .replace(line("$a_island_3 "), "");
    for changed in [no_black, too_few] {
        assert_ne!(changed, GLEE.0);
        run(
            &actions(
                &changed,
                "A activate $glee ability printed 1 targeting B choosing { discard = $discard; };",
            ),
            CaseCategory::Illegal,
        );
    }
    let empty = GLEE.0.replace(
        "  card \"Urza's Bauble\" as $discard { owner = A; zone = hand; }",
        "",
    );
    run(
        &actions(&empty, "A activate $glee ability printed 1 targeting B;"),
        CaseCategory::Illegal,
    );
    let poor = state(&empty, "player A { life = 1; }");
    run(
        &actions(&poor, "A activate $glee ability printed 2;"),
        CaseCategory::Illegal,
    );
    // Two activations can be stacked while the hand is still empty. Drawing on
    // the first resolution does not counter the other activation.
    let twice = state(
        &empty,
        "card \"Welding Jar\" as $drawn2 { owner = A; zone = library; }",
    );
    facts(
        &run(
            &actions(
                &twice,
                "A activate $glee ability printed 2 hold; A activate $glee ability printed 2 hold; A pass priority; B pass priority; A pass priority; B pass priority;",
            ),
            CaseCategory::Legal,
        ),
        &[
            "A.life = 16;",
            "$drawn.zone = A.hand;",
            "$drawn2.zone = A.hand;",
        ],
    );
    // A fifth land keeps the condition, not the payment, as the refusal.
    let spare = state(
        GLEE.0,
        "card \"Island\" as $a_island_4 { owner = A; controller = A; zone = battlefield; }",
    );
    run(
        &actions(
            &spare,
            "A activate $glee ability printed 1 targeting B choosing { discard = $discard; }; A activate $glee ability printed 2; A activate $glee ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
}

pub(crate) fn retrace_repeats_pays_real_mana_and_requires_own_land() {
    for (before, after) in [
        ("card @land as $land", "card \"Urza's Bauble\" as $land"),
        (
            "as $land { owner = A; zone = hand; }",
            "as $land { owner = B; zone = hand; }",
        ),
        ("colorless: 5, blue: 2", "colorless: 5, blue: 1"),
        ("colorless: 5, blue: 2", "colorless: 7"),
    ] {
        let changed = SKY.0.replace(before, after);
        assert_ne!(
            changed, SKY.0,
            "Retrace rejection probe must change its input"
        );
        run(
            &actions(
                &changed,
                "A cast $spell hold choosing { discard = $land; };",
            ),
            CaseCategory::Illegal,
        );
    }
    run(
        &actions(SKY.0, "A cast $spell hold;"),
        CaseCategory::Illegal,
    );
    let hand = SKY
        .0
        .replace(
            "as $spell { owner = A; zone = graveyard; }",
            "as $spell { owner = A; zone = hand; }",
        )
        .replace("colorless: 5, blue: 2", "colorless: 5, red: 2");
    facts(
        &run(
            &actions(
                &hand,
                "A cast $spell hold; A pass priority; B pass priority;",
            ),
            CaseCategory::Legal,
        ),
        &["$land.zone = A.hand;", "$created_token_1.power = 5;"],
    );
    let twice = state(
        &SKY.0
            .replace("colorless: 5, blue: 2", "colorless: 10, blue: 2, red: 2"),
        "card \"Maze of Ith\" as $land2 { owner = A; zone = hand; }",
    );
    facts(
        &run(
            &actions(
                &twice,
                &format!(
                    "{} A cast $spell hold choosing {{ discard = $land2; }}; A pass priority; B pass priority;",
                    body(SKY.0)
                ),
            ),
            CaseCategory::Legal,
        ),
        &[
            "$land.zone = A.graveyard;",
            "$land2.zone = A.graveyard;",
            "$spell.zone = A.graveyard;",
            "$created_token_2.power = 5;",
        ],
    );
}

fn metalcraft(source: &str) -> String {
    let source = definition(
        source,
        r#"
      card @ground { name = "Generic Metalcraft Ground Blocker"; types = [creature]; power = 0; toughness = 12; }
      card @remove { name = "Generic Metalcraft Removal"; types = [instant]; oracle_text = "Destroy target artifact."; }
    "#,
    );
    state(
        &source,
        "card @ground as $ground { owner = B; controller = B; zone = battlefield; }",
    )
}

pub(crate) fn metalcraft_counts_controller_and_updates_on_departure() {
    let sun = metalcraft(SUN.0);
    run(
        &actions(
            &sun,
            "A attack [$sun] at B hold; B block [$ground -> $sun];",
        ),
        CaseCategory::Illegal,
    );
    for source in [
        sun.replace(
            "as $artifact3 { owner = A; controller = A",
            "as $artifact3 { owner = B; controller = B",
        ),
        actions(
            &sun,
            "A cast @remove as $remove targeting $artifact3; A attack [$sun] at B hold; B block [$ground -> $sun];",
        ),
    ] {
        let source = if source.contains("A cast @remove") {
            source
        } else {
            actions(
                &source,
                "A attack [$sun] at B hold; B block [$ground -> $sun];",
            )
        };
        facts(
            &run(&source, CaseCategory::Legal),
            &["$sun.power = 1;", "$sun.toughness = 1;"],
        );
    }
    let brigade = metalcraft(BRIGADE.0);
    facts(
        &run(
            &actions(&brigade, "A cast @remove as $remove targeting $artifact3;"),
            CaseCategory::Legal,
        ),
        &["$brigade.power = 4;", "$brigade.toughness = 4;"],
    );
    facts(
        &run(
            &actions(
                &brigade,
                "A cast @remove as $remove targeting $artifact3; A attack [$brigade] at B hold; A pass priority; B pass priority; B block [$blocker -> $brigade];",
            ),
            CaseCategory::Legal,
        ),
        &["B.life = 20;", "$blocker.zone = B.graveyard;"],
    );
}

pub(crate) fn token_flying_and_host_menace_are_real_combat_restrictions() {
    let sky = definition(
        SKY.0,
        r#"card @ground { name = "Generic Sky Ground Blocker"; types = [creature]; power = 0; toughness = 10; }"#,
    );
    let sky = state(
        &sky,
        "card @ground as $ground { owner = B; controller = B; zone = battlefield; }",
    );
    // Give the newly created token haste without altering its flying ability.
    let sky = definition(
        &sky,
        r#"card @haste { name = "Generic Token Haste"; types = [instant]; oracle_text = "Target creature gains haste until end of turn."; }"#,
    );
    let attack = format!(
        "{} A cast @haste as $haste targeting $created_token_1; A attack [$created_token_1] at B hold; B block [$ground -> $created_token_1];",
        body(SKY.0)
    );
    run(&actions(&sky, &attack), CaseCategory::Illegal);
    let host = HOST.0.replace(
        "A attack [$host, $ally] at B;",
        "A attack [$host, $ally] at B hold;",
    );
    for attacker in ["$host", "$ally"] {
        run(
            &actions(
                &host,
                &format!("{} B block [$enemy -> {attacker}];", body(&host)),
            ),
            CaseCategory::Illegal,
        );
    }
}

fn entry_at_end(name: &str) -> String {
    format!(
        r#"
compliance = 3;
id = "test.packet_entry_expiry";
case = "An entry pump snapshots other friendly creatures and expires at cleanup";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{
  card @return {{ name = "Generic Entry Return"; types = [instant]; oracle_text = "Put target creature card from a graveyard onto the battlefield under your control."; }}
  card @ally {{ name = "Generic Entry Ally"; types = [creature]; power = 1; toughness = 1; }}
  card @filler {{ name = "Generic Entry Draw"; types = [artifact]; }}
}}
state {{
  turn {{ number = 3; active = A; phase = ending; step = end; upcoming = [A, B]; }}
  priority {{ holder = A; started_with = A; passed = []; }}
  card "{name}" as $subject {{ owner = A; zone = graveyard; }}
  card @ally as $ally {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}
  card @ally as $enemy {{ owner = B; controller = B; zone = battlefield; }}
  card @ally as $late {{ owner = A; zone = hand; }}
  card @filler as $draw {{ owner = A; zone = library; }}
}}
actions {{
  A cast @return as $return targeting $subject;
}}
"#
    )
}

pub(crate) fn entry_grants_exclude_source_opponent_and_late_entries_and_expire() {
    for (name, power, toughness, self_power) in
        [("Chittering Host", 2, 1, 5), ("Earthshaker Giant", 4, 4, 6)]
    {
        let source = entry_at_end(name);
        facts(
            &run(&source, CaseCategory::Legal),
            &[
                &format!("$ally.power = {power};"),
                &format!("$ally.toughness = {toughness};"),
                &format!("$subject.power = {self_power};"),
                "$enemy.power = 1;",
                "$enemy.toughness = 1;",
            ],
        );
        // Cast the late creature at a main phase so the fixture does not bypass
        // its timing rule. The established grant must not extend to it.
        let main = source.replace(
            "phase = ending; step = end;",
            "phase = precombat_main; step = none;",
        );
        facts(
            &run(
                &actions(&main, &format!("{} A cast $late;", body(&main))),
                CaseCategory::Legal,
            ),
            &["$late.power = 1;", "$late.toughness = 1;"],
        );
        let expired = actions(
            &source,
            &format!("{} A pass priority; B pass priority;", body(&source)),
        );
        facts(
            &run(&expired, CaseCategory::Legal),
            &["$ally.power = 1;", "$ally.toughness = 1;"],
        );
        // A single ground blocker becomes legal once the Host's grant expires.
        if name == "Chittering Host" {
            run(
                &actions(
                    &expired,
                    &format!(
                        "{} A attack [$ally] at B hold; B block [$enemy -> $ally];",
                        body(&expired)
                    ),
                ),
                CaseCategory::Legal,
            );
        } else {
            facts(
                &run(
                    &actions(
                        &expired,
                        &format!(
                            "{} A attack [$subject] at B hold; A pass priority; B pass priority; B block [$enemy -> $subject]; A assign combat_damage from $subject = [$enemy: 1, B: 5];",
                            body(&expired)
                        ),
                    ),
                    CaseCategory::Legal,
                ),
                &["B.life = 15;"],
            );
        }
    }
}

fn mishra_entry(source: &str, modes: &str) -> String {
    let return_spell = if source.contains("card @review_return {") {
        "@review_return"
    } else {
        "\"Hymn of Rebirth\""
    };
    actions(
        source,
        &format!(
            "A cast {return_spell} as $return targeting $mishra; A choose for $mishra choice 0 = {modes};"
        ),
    )
}

pub(crate) fn mishra_requires_three_distinct_modes_and_valid_typed_targets() {
    for modes in ["[4, 5]", "[4, 4, 6]", "[1, 2, 3, 4]"] {
        run(&mishra_entry(MISHRA.0, modes), CaseCategory::Illegal);
    }
    for target in ["$enemy", "B"] {
        run(
            &actions(
                MISHRA.0,
                &format!(
                    "{} A choose for $mishra choice 0 = [B, {target}];",
                    body(&mishra_entry(MISHRA.0, "[2, 3, 6]"))
                ),
            ),
            CaseCategory::Illegal,
        );
    }
    let source = definition(
        MISHRA.0,
        r#"card @walker { name = "Generic Mishra Walker"; types = [planeswalker]; loyalty = 5; }"#,
    );
    let source = state(
        &source,
        "card @walker as $walker { owner = B; controller = B; zone = battlefield; }",
    );
    for (damage, destroyed, fact) in [
        ("A", "$artifact", "A.life = 17;"),
        ("$ally", "$walker", "$ally.damage = 3;"),
        ("$walker", "$artifact", "$walker.counter[\"loyalty\"] = 2;"),
    ] {
        facts(
            &run(
                &actions(
                    &source,
                    &format!(
                        "{} A choose for $mishra choice 0 = [{damage}, {destroyed}]; A pass priority; B pass priority;",
                        body(&mishra_entry(&source, "[2, 3, 6]"))
                    ),
                ),
                CaseCategory::Legal,
            ),
            &[fact, &format!("{destroyed}.zone = B.graveyard;")],
        );
    }
}

pub(crate) fn mishra_team_keywords_and_opponent_debuff_expire() {
    let entry = format!(
        "{} A pass priority; B pass priority;",
        body(&mishra_entry(MISHRA.0, "[4, 5, 6]"))
    );
    run(
        &actions(
            MISHRA.0,
            &format!("{entry} A attack [$ally] at B hold; B block [$enemy -> $ally];"),
        ),
        CaseCategory::Illegal,
    );
    let second = state(
        MISHRA.0,
        "card \"Balduvian Bears\" as $second { owner = B; controller = B; zone = battlefield; }",
    );
    facts(
        &run(
            &actions(
                &second,
                &format!(
                    "{entry} A attack [$ally] at B hold; A pass priority; B pass priority; B block [$enemy -> $ally, $second -> $ally]; A assign combat_damage from $ally = [$enemy: 1, $second: 1, B: 2];"
                ),
            ),
            CaseCategory::Legal,
        ),
        &[
            "B.life = 18;",
            "$enemy.zone = B.graveyard;",
            "$second.zone = B.graveyard;",
        ],
    );
    // The expiry checkpoint needs the same paid return at end step. Hymn is
    // a sorcery, so keep the exact return program in a private instant.
    let ending = definition(
        &MISHRA
            .0
            .replace(
                "phase = precombat_main; step = none;",
                "phase = ending; step = end;",
            )
            .replace("upcoming = [B, A]", "upcoming = [A, B]"),
        r#"card @review_return { name = "Mishra Review Return"; types = [instant]; mana_cost = [generic 3, colored green 1, colored white 1]; oracle_text = "Put target creature card from a graveyard onto the battlefield under your control."; }"#,
    );
    let ending = state(
        &ending,
        "card \"Urza's Bauble\" as $draw { owner = A; zone = library; }",
    );
    let ending_entry = body(&mishra_entry(&ending, "[4, 5, 6]")).to_owned();
    let expired = actions(
        &ending,
        &format!(
            "{ending_entry} A pass priority; B pass priority; A pass priority; B pass priority;"
        ),
    );
    facts(
        &run(&expired, CaseCategory::Legal),
        &["$enemy.power = 2;", "$enemy.toughness = 2;"],
    );
    // One blocker is sufficient after menace expires; no excess tramples over.
    facts(
        &run(
            &actions(
                &expired,
                &format!(
                    "{} A attack [$ally] at B hold; B block [$enemy -> $ally];",
                    body(&expired)
                ),
            ),
            CaseCategory::Legal,
        ),
        &["B.life = 20;"],
    );
}
