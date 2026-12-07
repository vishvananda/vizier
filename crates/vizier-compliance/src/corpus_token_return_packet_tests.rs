//! Recipient impact: these catalog cards compose existing token creation,
//! investigate/attached mana, lifelink, madness, source modifiers, speed,
//! provoke/blocker limits and spell-card return shapes. No production owner,
//! representation or serialization changes. Both execution paths below check
//! payment, target/optional decisions, departure, resolution and cleanup.
//! Foundation positive/negative pairs include `foundation.madness.creature` /
//! `foundation.madness.decline`, `foundation.effects.chosen_creature_type_replacement` /
//! `foundation.effects.chosen_creature_type_expiry`, `foundation.max_speed.static_at_four` /
//! `foundation.max_speed.static_below_four`, `foundation.provoke.untap_and_block` /
//! `foundation.provoke.declined`, and `foundation.entry_spell_return.instant` /
//! `foundation.entry_spell_return.rejects_creature`. Publication recipient admission
//! remains unverified without a source-bound unified integration report.

use crate::{CaseCategory, CasePackCompiler, ExecutionPath};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const POX: &str = source!("TLA/pretending-poxbearers");
const WOOD: &str = include_str!("testdata/weirding-wood-mana-original.mtg");
const INQUISITOR: &str = source!("DKA/elgaud-inquisitor");
const REVOLUTIONIST: &str = source!("MH2/revolutionist");
const STALKER: &str = source!("ONS/mistform-stalker");
const BOT: &str = include_str!("testdata/nesting-bot-speed-review.mtg");
const VORINE: &str = source!("LGN/krosan-vorine");
const DOWSER: &str = source!("M21/shipwreck-dowser");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn append(source: &str, body: &str) -> String {
    format!("{} {body} }}", source.trim_end().strip_suffix('}').unwrap())
}

fn verify(source: &str, expected: CaseCategory, facts: &[&str]) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Pretending Poxbearers",
            "Swords to Plowshares",
            "Weirding Wood",
            "Elgaud Inquisitor",
            "Aven Envoy",
            "Revolutionist",
            "Mistform Stalker",
            "Ageless Guardian",
            "Flight",
            "Nesting Bot",
            "Last Caress",
            "Doom Blade",
            "Urza's Bauble",
            "Krosan Vorine",
            "Dune Beetle",
            "Shipwreck Dowser",
            "Dark Ritual",
            "Unsummon",
            "Dwarven Trader",
            "Divination",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = crate::parse_input(source, "token-return-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut native = None;
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let mut fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let executed = match crate::execute_fixture_with_path(fixture, &input, path) {
            Ok(executed) => executed,
            Err(error)
                if expected == CaseCategory::Illegal
                    && path == ExecutionPath::PlayerView
                    && error.kind() == crate::ComplianceErrorKind::RecipientRejected =>
            {
                assert!(
                    error
                        .to_string()
                        .starts_with("PlayerView action binding: InvalidAction;"),
                    "{error}"
                );
                // A removed ability has no recipient action to bind. Prove the
                // entire legal prefix before accepting that boundary refusal.
                let mut prefix = input.clone();
                prefix.actions.pop().unwrap();
                if prefix.actions.is_empty() {
                    continue;
                }
                let fixture = crate::build_fixture(&prefix, pack.clone()).unwrap();
                let prefix = crate::execute_fixture_with_path(fixture, &prefix, path).unwrap();
                assert_eq!(prefix.report.category, CaseCategory::Legal);
                assert_eq!(prefix.report.outcomes.len(), input.actions.len() - 1);
                continue;
            }
            Err(error) => panic!("{path:?}: {error:?}\n{source}"),
        };
        let report = &executed.report;
        assert_eq!(report.category, expected, "{path:?}: {report:?}\n{source}");
        // A later rejection must never conceal a failed setup action.
        assert_eq!(
            report.outcomes.len(),
            input.actions.len(),
            "{path:?}: {report:?}"
        );
        let prior = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            report.outcomes[..prior].iter().all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
            "{path:?}: {report:?}"
        );
        if expected == CaseCategory::Illegal {
            assert_eq!(
                report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
            assert_ne!(report.diagnostic.as_deref(), Some("no_priority"));
            continue;
        }
        assert!(report.replay_checked, "{path:?}: {report:?}");
        let output =
            crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
        for fact in facts {
            assert!(
                output.lines().any(|line| line == *fact),
                "{path:?}: missing {fact}\n{output}"
            );
        }
        if let Some(native) = &native {
            assert_eq!(&output, native, "recipient observation differs");
        } else {
            native = Some(output);
        }
    }
}

pub(crate) fn canonical_token_cases_match_oracle_through_both_paths() {
    macro_rules! paired {
        ($path:literal) => {{
            let facts = include_str!(concat!("../../../compliance/cases/sets/", $path, ".check"))
                .lines()
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>();
            verify(source!($path), CaseCategory::Legal, &facts);
        }};
    }
    paired!("TLA/pretending-poxbearers");
    paired!("SOI/weirding-wood");
    paired!("DKA/elgaud-inquisitor");
    paired!("DFT/nesting-bot");
}

pub(crate) fn canonical_choice_cases_match_oracle_through_both_paths() {
    macro_rules! paired {
        ($path:literal) => {{
            let facts = include_str!(concat!("../../../compliance/cases/sets/", $path, ".check"))
                .lines()
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>();
            verify(source!($path), CaseCategory::Legal, &facts);
        }};
    }
    paired!("MH2/revolutionist");
    paired!("ONS/mistform-stalker");
    paired!("LGN/krosan-vorine");
    paired!("M21/shipwreck-dowser");
}

pub(crate) fn stalker_type_pump_flying_repeat_and_expiry() {
    verify(
        &append(
            STALKER,
            "A attack [$stalker] at B hold; B block [$blocker -> $stalker];",
        ),
        CaseCategory::Illegal,
        &[],
    );
    let flying_blocker = STALKER.replace("colorless: 3, blue: 2", "colorless: 3, blue: 3");
    verify(
        &append(
            &flying_blocker,
            "A cast \"Flight\" as $flight targeting $blocker; A attack [$stalker] at B hold; B block [$blocker -> $stalker];",
        ),
        CaseCategory::Legal,
        &["$blocker.damage = 3;", "$stalker.damage = 1;"],
    );
    let repeated = STALKER.replace("colorless: 3, blue: 2", "colorless: 6, blue: 4");
    verify(
        &append(
            &repeated,
            "A activate $stalker ability printed 1; A choose for $stalker choice 0 = Goblin; A activate $stalker ability printed 2;",
        ),
        CaseCategory::Legal,
        &[
            "$stalker.power = 5;",
            "$stalker.toughness = 5;",
            "$stalker.subtypes = [\"Goblin\"];",
        ],
    );
    let expiry = STALKER
        .replace(
            "phase = precombat_main; step = none; upcoming = [B, A]",
            "phase = ending; step = end; upcoming = [A, B]",
        )
        .replace(
            "mana A =",
            "card \"Island\" as $draw { owner = A; zone = A.library; } mana A =",
        );
    let expired = append(&expiry, "A pass priority; B pass priority;");
    verify(
        &expired,
        CaseCategory::Legal,
        &[
            "turn.number = 3;",
            "$stalker.power = 1;",
            "$stalker.toughness = 1;",
            "$stalker.subtypes = [\"Illusion\"];",
        ],
    );
    verify(
        &append(
            &expired,
            "A attack [$stalker] at B hold; B block [$blocker -> $stalker];",
        ),
        CaseCategory::Legal,
        &["$stalker.zone = A.graveyard;", "$blocker.damage = 1;"],
    );
    let underpaid = STALKER.replace("colorless: 3, blue: 2", "colorless: 3, blue: 1");
    verify(
        &actions(&underpaid, "A activate $stalker ability printed 2;"),
        CaseCategory::Illegal,
        &[],
    );
}

pub(crate) fn nesting_bot_starts_at_one_and_only_accelerates_once_per_own_turn() {
    let reporter = BOT.replace("definitions {", "definitions { card @reporter { name = \"Speed Reporter\"; types = [artifact]; oracle_text = \"At the beginning of your end step, you draw X cards and lose X life, where X is your speed.\"; }")
        .replace("state {", "state { card @reporter as $reporter { owner = A; controller = A; zone = battlefield; }");
    verify(
        &actions(
            &reporter,
            "A cast @remove as $remove targeting $doomed; A pass priority; B pass priority; A pass priority; B pass priority;",
        ),
        CaseCategory::Legal,
        &["A.life = 19;", "A.cards_drawn = 1;", "$bot.power = 1;"],
    );
    let before_four = format!("{} }}", BOT.split_once("A cast @loss as $loss3").unwrap().0);
    verify(
        &before_four,
        CaseCategory::Legal,
        &["$bot.power = 1;", "$bot.toughness = 1;", "B.life = 18;"],
    );
    verify(
        &actions(
            BOT,
            "A cast @loss as $one targeting B; A cast @loss as $two targeting B; A cast @loss as $three targeting B;",
        ),
        CaseCategory::Legal,
        &["$bot.power = 1;", "B.life = 17;"],
    );
    // Loss on an opponent's turn must not supply the third increase.
    let opponent_turn = BOT.replace("upcoming = [A, A, A, B]", "upcoming = [A, B, A, B]")
        .replace("card @filler as $draw6", "card @filler as $opponent_draw { owner = B; zone = B.library; } card @filler as $draw6");
    let before_third = format!(
        "{} }}",
        opponent_turn
            .split_once("A cast @loss as $loss3")
            .unwrap()
            .0
    );
    // The second transition belongs to B, so replace its scripted combat first.
    let before_third = before_third
        .rsplit_once("A pass priority; B pass priority;\n  A attack [] at B;")
        .map(|(head, tail)| {
            format!("{head}B pass priority; A pass priority;\n B attack [] at A;{tail}")
        })
        .unwrap();
    verify(
        &append(&before_third, "B cast @loss as $foreign_loss targeting B;"),
        CaseCategory::Legal,
        &["$bot.power = 1;", "B.life = 17;"],
    );
}

pub(crate) fn death_token_uses_last_controller_and_exile_is_not_death() {
    let stolen = POX.replace(
        "owner = A; controller = A; zone = battlefield;",
        "owner = A; controller = B; zone = battlefield;",
    );
    verify(
        &stolen,
        CaseCategory::Legal,
        &[
            "$poxbearers.zone = A.graveyard;",
            "$created_token_1.controller = B;",
            "$created_token_1.owner = B;",
        ],
    );
    verify(
        &POX.replace("black: 2, colorless: 2", "white: 1")
            .replace("Go for the Throat", "Swords to Plowshares"),
        CaseCategory::Legal,
        &["$poxbearers.zone = exile;", "battlefield.objects = [];"],
    );
}

pub(crate) fn inquisitor_spirit_can_block_a_flyer_without_inheriting_lifelink() {
    let source = INQUISITOR.replace(
        "state {",
        r#"state {
  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }
  priority { holder = A; started_with = A; passed = []; }
  card "Aven Envoy" as $flyer { counters = {"+1/+1": 1}; owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }
  card "Aven Envoy" as $draw { owner = B; zone = B.library; }"#,
    );
    verify(
        &append(
            &source,
            "A pass priority; B pass priority; A pass priority; B pass priority; B attack [$flyer] at A hold; A block [$created_token_1 -> $flyer];",
        ),
        CaseCategory::Legal,
        &["A.life = 22;", "$flyer.damage = 1;"],
    );
}

pub(crate) fn vorine_provoke_is_optional_but_blocker_limit_is_mandatory() {
    let setup = VORINE.replace(
        "state {",
        "state { card \"Dune Beetle\" as $other { owner = B; controller = B; zone = battlefield; }",
    );
    verify(
        &setup.replace(
            "B block [$target -> $vorine];",
            "B block [$target -> $vorine, $other -> $vorine];",
        ),
        CaseCategory::Illegal,
        &[],
    );
    verify(
        &VORINE.replace("B block [$target -> $vorine];", "B block [];"),
        CaseCategory::Illegal,
        &[],
    );
    let declined = VORINE
        .replace("choice 0 = true;", "choice 0 = false;")
        .replace("B block [$target -> $vorine];", "B block [];");
    verify(
        &declined,
        CaseCategory::Legal,
        &["B.life = 17;", "$target.tapped = true;"],
    );
}

pub(crate) fn revolutionist_madness_exiles_then_allows_declining_or_returning_a_sorcery() {
    let prefix = format!(
        "{} }}",
        REVOLUTIONIST
            .split_once("A choose for $revolutionist choice 0 = $revolutionist;")
            .unwrap()
            .0
    );
    let exiled = format!("{} }}", prefix.rsplit_once("B pass priority;").unwrap().0);
    verify(
        &exiled,
        CaseCategory::Legal,
        &[
            "$revolutionist.zone = exile;",
            "$target.zone = A.graveyard;",
        ],
    );
    verify(
        &append(&prefix, "A choose for $revolutionist choice 0 = [];"),
        CaseCategory::Legal,
        &[
            "$revolutionist.zone = A.graveyard;",
            "$target.zone = A.graveyard;",
            "stack.objects = [];",
        ],
    );
    verify(
        &REVOLUTIONIST.replace(
            "card \"Annul\" as $target",
            "card \"Divination\" as $target",
        ),
        CaseCategory::Legal,
        &[
            "$revolutionist.zone = battlefield;",
            "$target.zone = A.hand;",
            "$spare.zone = A.hand;",
        ],
    );
}

pub(crate) fn dowser_prowess_expires_and_return_rejects_wrong_types_owners_and_zones() {
    let cast_prowess = "A cast \"Dark Ritual\" as $prowess_spell;";
    assert!(
        DOWSER.contains(cast_prowess),
        "printed prowess spell anchor"
    );
    let no_prowess = DOWSER.replace(cast_prowess, "");
    verify(
        &no_prowess,
        CaseCategory::Legal,
        &["$dowser.power = 3;", "$dowser.toughness = 3;"],
    );
    let expiry = DOWSER.replace("phase = precombat_main; step = none", "phase = ending; step = end")
        .replace("card \"Shipwreck Dowser\" as $dowser { owner = A; controller = A; zone = A.hand; }", "card \"Shipwreck Dowser\" as $dowser { owner = A; controller = A; zone = battlefield; }")
        .replace("mana A =", "card \"Island\" as $draw { owner = B; zone = B.library; } mana A =");
    verify(
        &actions(
            &expiry,
            &format!("{cast_prowess} A pass priority; B pass priority;"),
        ),
        CaseCategory::Legal,
        &[
            "turn.number = 3;",
            "$dowser.power = 3;",
            "$dowser.toughness = 3;",
        ],
    );
    for (definition, owner, zone) in [
        ("\"Dwarven Trader\"", "A", "A.graveyard"),
        ("\"Unsummon\"", "B", "B.graveyard"),
        ("\"Unsummon\"", "A", "A.hand"),
    ] {
        let source = DOWSER.replace(
            "state {",
            &format!("state {{ card {definition} as $wrong {{ owner = {owner}; zone = {zone}; }}"),
        );
        let prefix = format!(
            "{} A choose for $dowser choice 0 = $wrong; }}",
            source
                .split_once("A choose for $dowser choice 0 = $target;")
                .unwrap()
                .0
        );
        verify(&prefix, CaseCategory::Illegal, &[]);
    }
    verify(
        &DOWSER.replace(
            "card \"Unsummon\" as $target",
            "card \"Divination\" as $target",
        ),
        CaseCategory::Legal,
        &["$target.zone = A.hand;"],
    );
}

pub(crate) fn weirding_wood_makes_each_single_color() {
    for color in ["white", "blue", "black", "red", "green"] {
        let source = WOOD
            .replace("colored green 2", &format!("colored {color} 2"))
            .replace("producing green;", &format!("producing {color};"));
        verify(
            &source,
            CaseCategory::Legal,
            &[
                "$green_spell.zone = A.graveyard;",
                "$drawn.zone = A.hand;",
                "$land.tapped = true;",
            ],
        );
    }
}

pub(crate) fn weirding_wood_only_enchants_lands_and_grant_ends_on_departure() {
    verify(
        &actions(WOOD, "A cast $wood targeting $witness;"),
        CaseCategory::Illegal,
        &[],
    );
    let opponent_land = WOOD.replace(
        "card \"Forest\" as $land { owner = A; controller = A;",
        "card \"Forest\" as $land { owner = B; controller = B;",
    );
    let prefix = format!(
        "{} }}",
        opponent_land.split_once("A activate $land").unwrap().0
    );
    verify(
        &prefix,
        CaseCategory::Legal,
        &[
            "$wood.zone = battlefield;",
            "$land.controller = B;",
            "$created_token_1.card_types = [\"Artifact\"];",
            "$created_token_1.subtypes = [\"Clue\"];",
        ],
    );
    let source = WOOD.replace("definitions {", "definitions { card @remove { name = \"Aura Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }");
    let prefix = format!(
        "{} A cast @remove as $remove targeting $wood; A activate $land ability printed 2 producing green; }}",
        source.split_once("A activate $land").unwrap().0
    );
    verify(&prefix, CaseCategory::Illegal, &[]);
}
