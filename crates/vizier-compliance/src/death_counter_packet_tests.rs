//! Recipient impact: existing death-trigger/token, delirium, disguise/ward,
//! cast-trigger/counter, combat and source-modifier owners are composed without
//! changing any production representation. Positive canonical cases and the
//! counterexamples below cover setup, suspension, payment, departure, resolution
//! and cleanup through native and `PlayerView` adapters. Publication admission on
//! the unified integration checkout remains unverified by this local proof.
//! Foundation IDs are selected in each card's support shard; notably
//! `foundation.delirium.near_miss_three_types`, `foundation.provoke.declined`,
//! `foundation.casting.disguise_ward_paid` and `foundation.noncreature-oil.controller`.

macro_rules! source {
    ($name:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $name, ".mtg"))
    };
}
const EGG: &str = source!("M11/roc-egg");
const SENTRY: &str = source!("EMN/desperate-sentry");
const POD: &str = source!("BFZ/blisterpod");
const WATCH: &str = source!("MKM/museum-nightwatch");
const SCAMP: &str = source!("ONE/sawblade-scamp");
const TRACKER: &str = source!("LGN/lowland-tracker");
const RAPTOR: &str = source!("ONE/gitaxian-raptor");
const DRAGON: &str = source!("IKO/sprite-dragon");

type Case = (String, u8, Vec<String>);

fn case(source: impl Into<String>, code: u8, facts: &[&str]) -> Case {
    (
        source.into(),
        code,
        facts.iter().map(|s| (*s).to_owned()).collect(),
    )
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn paired(cases: &[Case]) {
    let sources = cases
        .iter()
        .map(|(s, _, _)| s.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, code, facts) in cases {
        let mut outputs = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source.as_bytes(), "death-counter-review", path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, *code, "{path:?}: {output}\n{source}");
            for fact in facts {
                if let Some(key) = fact.strip_suffix(" = absent;") {
                    assert!(
                        !output.lines().any(|s| s.starts_with(&format!("{key} = "))),
                        "{output}"
                    );
                } else {
                    assert!(
                        output.lines().any(|s| s == fact),
                        "{path:?}: missing {fact}\n{output}"
                    );
                }
            }
            if *code == 1 {
                assert!(
                    !output.contains("no_priority") && !output.contains("decision_pending"),
                    "{output}"
                );
                // Verify all preceding commands, so a negative fixture cannot
                // pass merely because its setup or priority handoff was wrong.
                let (header, body) = source.split_once("actions {").unwrap();
                let mut commands = body
                    .rsplit_once('}')
                    .unwrap()
                    .0
                    .trim()
                    .split(';')
                    .filter(|s| !s.trim().is_empty())
                    .collect::<Vec<_>>();
                commands.pop().unwrap();
                let body = if commands.is_empty() {
                    "A pass priority".to_owned()
                } else {
                    commands.join(";")
                };
                let prefix = format!("{header}actions {{ {body}; }}");
                let prefix = run(prefix.as_bytes(), "death-counter-prefix", path);
                assert_eq!(
                    prefix.code,
                    0,
                    "{path:?}: {}",
                    String::from_utf8_lossy(&prefix.output)
                );
            } else {
                outputs.push(output);
            }
        }
        if *code == 0 {
            assert_eq!(outputs[0], outputs[1], "{source}");
        }
    }
}

pub(crate) fn canonical_cases_agree_through_both_recipients() {
    macro_rules! canonical {
        ($path:literal) => {
            case(
                source!($path),
                0,
                &include_str!(concat!("../../../compliance/cases/sets/", $path, ".check"))
                    .lines()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>(),
            )
        };
    }
    paired(&[
        canonical!("M11/roc-egg"),
        canonical!("EMN/desperate-sentry"),
        canonical!("BFZ/blisterpod"),
        canonical!("MKM/museum-nightwatch"),
        canonical!("ONE/sawblade-scamp"),
        canonical!("LGN/lowland-tracker"),
        canonical!("ONE/gitaxian-raptor"),
        canonical!("IKO/sprite-dragon"),
    ]);
}

pub(crate) fn sentry_threshold_counts_types_in_its_controllers_graveyard() {
    let body = "B pass priority;";
    let fourth_type = SENTRY.replace(
        "card \"Urza's Bauble\" as $artifact",
        "card \"Darksteel Citadel\" as $artifact",
    );
    paired(&[
        case(
            actions(SENTRY, body),
            0,
            &[
                "$witness.power = 1;",
                "$doomed.power = 1;",
                "$foreign.power = 1;",
            ],
        ),
        case(
            actions(&fourth_type, body),
            0,
            &[
                "$witness.power = 4;",
                "$doomed.power = 4;",
                "$foreign.power = 1;",
            ],
        ),
        case(
            actions(
                &fourth_type.replace(
                    "owner = A; zone = A.graveyard",
                    "owner = B; zone = B.graveyard",
                ),
                body,
            ),
            0,
            &["$witness.power = 1;", "$foreign.power = 4;"],
        ),
    ]);
}

pub(crate) fn blisterpod_token_has_exact_characteristics_before_sacrificing() {
    let prefix = POD
        .split_once("  A activate $created_token_1")
        .unwrap()
        .0
        .to_owned()
        + "}";
    paired(&[case(
        prefix,
        0,
        &[
            "$created_token_1.power = 1;",
            "$created_token_1.toughness = 1;",
            "$created_token_1.colors = [];",
            "$created_token_1.card_types = [\"Creature\"];",
            "$created_token_1.subtypes = [\"Eldrazi\", \"Scion\"];",
            "$created_token_1.controller = A;",
            "$pod.zone = A.graveyard;",
        ],
    )]);
}

pub(crate) fn defender_and_flying_keywords_survive_oracle_composition() {
    let egg = EGG.replace("active = B", "active = A").replace(
        "holder = B; started_with = B",
        "holder = A; started_with = A",
    );
    paired(&[case(actions(&egg, "A attack [$egg] at B;"), 1, &[])]);
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Roc Egg",
        "Sprite Dragon",
        "Gitaxian Raptor",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    for (source, alias) in [
        (EGG, None),
        (DRAGON, Some("dragon")),
        (RAPTOR, Some("raptor")),
    ] {
        let parsed = crate::parse_input(source, "packet-flying").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = crate::execute_fixture_with_path(
                crate::build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap();
            assert_eq!(result.report.category, crate::CaseCategory::Legal);
            assert!(result.report.replay_checked);
            let engine = &result.fixture.engine;
            let flying = engine
                .card_pack()
                .catalog()
                .registries
                .keywords
                .id_for("Flying")
                .unwrap();
            let object = if let Some(alias) = alias {
                engine
                    .state()
                    .objects()
                    .iter()
                    .find(|(_, object)| object.provenance.lineage == result.lineages[alias])
                    .unwrap()
                    .0
            } else {
                let tokens = engine
                    .state()
                    .objects()
                    .iter()
                    .filter_map(|(id, object)| object.is_token().then_some(id))
                    .collect::<Vec<_>>();
                assert_eq!(tokens.len(), 1);
                tokens[0]
            };
            assert!(
                engine
                    .current_characteristics(object)
                    .unwrap()
                    .keywords
                    .contains(&flying)
            );
        }
    }
}

pub(crate) fn provoke_untaps_is_optional_and_requires_the_block() {
    let prefix = "A attack [$tracker] at B hold; A choose for $tracker choice 0 = $blocker; A pass priority; B pass priority;";
    paired(&[
        case(
            actions(
                TRACKER,
                &format!("{prefix} A choose for $tracker choice 0 = true;"),
            ),
            0,
            &["$blocker.tapped = false;"],
        ),
        case(
            actions(
                TRACKER,
                &format!("{prefix} A choose for $tracker choice 0 = false;"),
            ),
            0,
            &["$blocker.tapped = true;"],
        ),
        case(
            actions(
                TRACKER,
                &format!("{prefix} A choose for $tracker choice 0 = true; B block [];"),
            ),
            1,
            &[],
        ),
        case(
            actions(
                TRACKER,
                &format!("{prefix} A choose for $tracker choice 0 = false; B block [];"),
            ),
            0,
            &["B.life = 18;"],
        ),
    ]);
}

pub(crate) fn disguise_cost_face_down_ward_and_face_up_death() {
    let down = "A activate $watch ability printed 2;";
    let bolt =
        format!("{down} A pass priority; B cast \"Lightning Bolt\" as $bolt targeting $watch;");
    paired(&[
        case(
            actions(WATCH, down),
            0,
            &[
                "$watch.face_down = true;",
                "$watch.power = 2;",
                "$watch.toughness = 2;",
                "$watch.colors = [];",
            ],
        ),
        case(
            actions(
                &WATCH.replace("white: 1, colorless: 4", "colorless: 5"),
                &format!("{down} {down}"),
            ),
            1,
            &[],
        ),
        case(
            actions(
                &WATCH.replace("white: 1, colorless: 4", "white: 1, colorless: 3"),
                &format!("{down} {down}"),
            ),
            1,
            &[],
        ),
        case(
            actions(WATCH, &format!("{bolt} B payment cancel;")),
            0,
            &["$watch.zone = battlefield;", "$watch.face_down = true;"],
        ),
        case(
            actions(
                &WATCH.replace("mana B = { red: 1 }", "mana B = { red: 1, colorless: 2 }"),
                &format!("{bolt} B payment auto; A pass priority; B pass priority;"),
            ),
            0,
            &[
                "$watch.zone = A.graveyard;",
                "$created_token_1.zone = absent;",
            ],
        ),
    ]);
}

pub(crate) fn noncreature_triggers_filter_controller_and_type_and_pay_costs() {
    let dragon_creature = DRAGON.replace("\"Expedite\"", "\"Raging Goblin\"");
    let dragon_foreign = DRAGON
        .replace(
            "mana A = { red: 1 };",
            "mana A = { red: 1 }; mana B = { red: 1 };",
        )
        .replace("owner = A; zone = A.hand;", "owner = B; zone = B.hand;");
    paired(&[
        case(
            actions(SCAMP, "A cast \"Memnite\" as $spell;"),
            0,
            &["$scamp.counter[\"oil\"] = absent;"],
        ),
        case(
            actions(
                SCAMP,
                "A cast \"Urza's Bauble\" as $first; A cast \"Urza's Bauble\" as $second;",
            ),
            0,
            &["$scamp.counter[\"oil\"] = 2;"],
        ),
        case(
            actions(SCAMP, "A activate $scamp ability printed 3;"),
            1,
            &[],
        ),
        case(
            SCAMP.replace("zone = battlefield;", "zone = battlefield; tapped = true;"),
            1,
            &[],
        ),
        case(
            actions(&dragon_creature, "A cast $artifact;"),
            0,
            &["$dragon.power = 1;", "$dragon.counter[\"+1/+1\"] = absent;"],
        ),
        case(
            actions(
                &dragon_foreign,
                "A pass priority; B cast $artifact targeting $dragon;",
            ),
            0,
            &["$dragon.power = 1;"],
        ),
        case(
            actions(
                &DRAGON
                    .replace("red: 1", "red: 2")
                    .replace("\"Expedite\"", "\"Shock\""),
                "A cast $artifact targeting A; A cast \"Shock\" as $second targeting A;",
            ),
            0,
            &[
                "$dragon.counter[\"+1/+1\"] = 2;",
                "$dragon.power = 3;",
                "$dragon.toughness = 3;",
            ],
        ),
        case(
            actions(
                &SCAMP.replace("state {", "state {\n  mana B = { red: 1 };"),
                "A pass priority; B cast \"Shock\" as $enemy targeting A;",
            ),
            0,
            &["$scamp.counter[\"oil\"] = absent;"],
        ),
    ]);
}

pub(crate) fn raptor_activation_consumes_oil_stacks_and_expires() {
    let body = RAPTOR
        .split_once("actions {")
        .unwrap()
        .1
        .rsplit_once('}')
        .unwrap()
        .0;
    let ending = RAPTOR
        .replace(
            "phase = precombat_main; step = none",
            "phase = ending; step = end",
        )
        .replace(
            "zone = A.hand;",
            "zone = battlefield; counters = {\"oil\": 3};",
        );
    paired(&[
        case(
            actions(RAPTOR, "A cast $raptor;"),
            0,
            &[
                "$raptor.counter[\"oil\"] = 3;",
                "$raptor.power = 1;",
                "$raptor.toughness = 4;",
            ],
        ),
        case(
            actions(
                &ending,
                "A activate $raptor ability printed 3; A activate $raptor ability printed 3; A pass priority; B pass priority;",
            ),
            0,
            &[
                "$raptor.power = 1;",
                "$raptor.toughness = 4;",
                "$raptor.counter[\"oil\"] = 1;",
                "turn.active_player = B;",
            ],
        ),
        case(
            actions(
                RAPTOR,
                &format!(
                    "{body} A activate $raptor ability printed 3; A activate $raptor ability printed 3;"
                ),
            ),
            1,
            &[],
        ),
    ]);
}
