//! Counterexamples use the catalog cards and canonical packet fixtures.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const DAYBREAK: &str = include_str!("../../../compliance/cases/sets/VOW/daybreak-combatants.mtg");
const JWARI: &str =
    include_str!("../../../compliance/cases/sets/ZNR/jwari-disruption-jwari-ruins.mtg");
const RECOVERY: &str =
    include_str!("../../../compliance/cases/sets/ZNR/bala-ged-recovery-bala-ged-sanctuary.mtg");
const ELIXIR: &str = include_str!("../../../compliance/cases/sets/MIR/elixir-of-vitality.mtg");

fn execute_case(
    source: &str,
    count: usize,
    expected: CaseCategory,
) -> (crate::ExecutedFixture, proto::ComplianceInput) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Daybreak Combatants",
            "Jwari Disruption // Jwari Ruins",
            "Bala Ged Recovery // Bala Ged Sanctuary",
            "Twiddle",
            "Gut Shot",
            "Elixir of Vitality",
            "Island",
            "Mountain",
            "Forest",
            "Plains",
            "Swamp",
            "Lightning Bolt",
        ])
        .unwrap()
    });
    let mut parsed = parse_input(source, "reviewed-card-packet.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(executed.report.category, expected, "{:?}", executed.report);
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding].iter().all(|outcome| {
            matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )
        }),
        "{:?}",
        executed.report
    );
    if expected == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    }
    (executed, input)
}

fn run(source: &str, count: usize, expected: CaseCategory) -> String {
    let (executed, input) = execute_case(source, count, expected);
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn actions(source: &str, body: &str) -> String {
    let prefix = source.split_once("actions {").unwrap().0;
    format!("{prefix}actions {{ {body} }}")
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn modal_lands_enter_tapped_before_any_untap_or_mana_payment() {
    for source in [JWARI, RECOVERY] {
        facts(
            &run(source, 1, CaseCategory::Legal),
            &["$land.zone = battlefield;", "$land.tapped = true;"],
        );
        run(
            &actions(
                source,
                "A play $land face back; A activate $land ability printed 2;",
            ),
            usize::MAX,
            CaseCategory::Illegal,
        );
    }
}

pub(crate) fn jwari_requires_exactly_one_from_the_target_spells_controller() {
    // B keeps `count` Wastes beside the Mountain. The empty declared pool
    // keeps default completion from paying for B.
    let with_wastes = |count: usize| {
        let mut source = JWARI.replacen("state {", "state {\n  mana B = { red: 0 };", 1);
        for index in count + 1..=2 {
            let line = format!(
                "card \"Wastes\" as $b_wastes_{index} {{ owner = B; controller = B; zone = battlefield; }}"
            );
            assert!(source.contains(&line));
            source = source.replace(&line, "");
        }
        source
    };
    let exact_payment = with_wastes(1);
    facts(
        &run(&exact_payment, 15, CaseCategory::Legal),
        &["A.life = 17;", "$bolt.zone = B.graveyard;"],
    );
    let no_payment = with_wastes(0);
    run(&no_payment, 13, CaseCategory::Illegal);
    let permanent_target = JWARI.replace("targeting $bolt hold", "targeting $land hold");
    run(&permanent_target, 10, CaseCategory::Illegal);
}

pub(crate) fn elixir_entry_costs_and_each_life_amount_are_distinct() {
    facts(
        &run(ELIXIR, 1, CaseCategory::Legal),
        &["$entry.tapped = true;", "A.life = 20;"],
    );
    run(
        &actions(
            ELIXIR,
            "A cast $entry; A activate $entry ability printed 2;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    facts(
        &run(ELIXIR, 5, CaseCategory::Legal),
        &[
            "A.life = 24;",
            "$four_life.zone = A.graveyard;",
            "$eight_life.zone = battlefield;",
        ],
    );
    facts(
        &run(ELIXIR, usize::MAX, CaseCategory::Legal),
        &["A.life = 32;"],
    );
    // Eleven Wastes cannot pay the cast and then the last activation.
    let last = "card \"Wastes\" as $a_wastes_12 { owner = A; controller = A; zone = battlefield; }";
    assert!(ELIXIR.contains(last));
    // The empty declared pool keeps default completion from paying the cast.
    let short_payment = ELIXIR.replace(last, "mana A = { red: 0 };");
    facts(
        &run(&short_payment, 6, CaseCategory::Illegal),
        &["A.life = 24;", "$eight_life.zone = battlefield;"],
    );
}

pub(crate) fn both_elixir_abilities_tap_before_sacrificing() {
    let witnessed = ELIXIR.replace(
        "state {",
        r#"definitions {
          card @tap_witness {
            name = "Generic Elixir Tap Witness";
            types = [enchantment]; subtypes = [aura];
            abilities {
              spell aura_enchant_artifact;
              trigger attached_permanent_becomes_tapped effect deal_damage attached_controller 2;
            }
          }
        }
        state {"#,
    );
    for (alias, ability, life) in [
        ("four_life", 2, "A.life = 22;"),
        ("eight_life", 3, "A.life = 26;"),
    ] {
        let body = format!(
            "A cast @tap_witness as $witness targeting ${alias};\n\
             A attack [] at B; A activate ${alias} ability printed {ability};\n\
             A pass priority; B pass priority;"
        );
        facts(
            &run(&actions(&witnessed, &body), usize::MAX, CaseCategory::Legal),
            &[life],
        );
    }
}

pub(crate) fn daybreak_pumps_only_its_chosen_creature_including_self_or_opponent() {
    facts(
        &run(DAYBREAK, 6, CaseCategory::Legal),
        &[
            "$target.power = 4;",
            "$target.toughness = 2;",
            "$combatant.power = 2;",
            "$combatant.toughness = 2;",
        ],
    );
    let opponent = DAYBREAK.replace(
        "card @target as $target { owner = A; controller = A;",
        "card @target as $target { owner = B; controller = B;",
    );
    facts(
        &run(&opponent, 6, CaseCategory::Legal),
        &["$target.power = 4;", "$target.toughness = 2;"],
    );
    let self_target = DAYBREAK.replace("choice 0 = $target", "choice 0 = $combatant");
    facts(
        &run(&self_target, 6, CaseCategory::Legal),
        &[
            "$combatant.power = 4;",
            "$combatant.toughness = 2;",
            "$target.power = 2;",
        ],
    );
}

pub(crate) fn daybreak_rejects_a_noncreature_entry_target() {
    let noncreature = DAYBREAK
        .replace(
            "state {",
            "state { card \"Island\" as $invalid { owner = A; controller = A; zone = battlefield; }",
        )
        .replace("choice 0 = $target", "choice 0 = $invalid");
    execute_case(&noncreature, 4, CaseCategory::Illegal);
}

pub(crate) fn recovery_rejects_another_players_graveyard_and_cards_in_hand() {
    for location in ["owner = B; zone = B.graveyard", "owner = A; zone = A.hand"] {
        let source = RECOVERY.replace("owner = A; zone = A.graveyard", location);
        facts(
            &run(&source, 8, CaseCategory::Illegal),
            &["$recovery.zone = A.hand;"],
        );
    }
}
