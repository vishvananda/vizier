//! Recipient review: Sorcerer Roles compose attached-token creation, Aura layers,
//! granted attack triggers and the shared scry action. The fixed-mana reflexive
//! cost adds a pinned catalog edge to a nonintrinsic companion; it uses the
//! existing payment cursor, pending-trigger event and target announcement.
//! Each foundation below and all four exact Oracle exemplars execute natively
//! and via `PlayerView`, which round-trips both recipients' views and constructs
//! independent recipient roots at each action and payment/target suspension.
//! Paid/declined, other-attacker, creature-cast and replacement cases protect
//! the new admission's boundary. Native executions retain replay validation.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn run_case(source: &str, expected: &str) {
    let compiler = CasePackCompiler::new().expect("published compliance cards");
    run_with_compiler(&compiler, source, expected);
}

fn run_with_compiler(compiler: &CasePackCompiler, source: &str, expected: &str) {
    let parsed = parse_input(source, "sorcerer-foundation.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        let category = if expected.starts_with("illegal;") {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        };
        assert_eq!(
            executed.report.category, category,
            "{path:?}: {:?}",
            executed.report
        );
        if category == CaseCategory::Legal {
            assert!(executed.report.replay_checked);
            let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
            for assertion in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                let matches = if let Some(field) = assertion.strip_suffix(" = absent;") {
                    !text
                        .lines()
                        .any(|line| line.starts_with(&format!("{field} = ")))
                } else {
                    text.lines().any(|line| line == assertion)
                };
                assert!(matches, "{path:?}: missing {assertion}\n{text}");
            }
            observations.push(text);
        }
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1]);
    }
}

pub(crate) fn attack_scry_and_other_attacker_near_miss() {
    run_case(
        include_str!("../../../compliance/cases/foundation/05-effects/role-sorcerer-attack.mtg"),
        include_str!("../../../compliance/cases/foundation/05-effects/role-sorcerer-attack.check"),
    );
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-other-attack-near-miss.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-other-attack-near-miss.check"
        ),
    );
}

pub(crate) fn entry_paid() {
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-entry-paid.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-entry-paid.check"
        ),
    );
}

pub(crate) fn entry_declined() {
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-entry-declined.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-entry-declined.check"
        ),
    );
}

pub(crate) fn replaced() {
    run_case(
        include_str!("../../../compliance/cases/foundation/05-effects/role-sorcerer-replaced.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-replaced.check"
        ),
    );
}

fn canonical_compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        let sources = CANONICAL
            .lines()
            .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
            .collect::<Vec<_>>();
        CasePackCompiler::for_named_cards_with_sources(
            &[
                "Unassuming Sage",
                "Splashy Spellcaster",
                "Spellbook Vendor",
                "Living Lectern",
                "Armored Warhorse",
                "Urza's Bauble",
                "Blessed Wine",
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
            ],
            &sources,
        )
        .unwrap()
    })
}
const CANONICAL: &str = r#"{"collector_number": "37", "keywords": ["Role token", "Scry"], "mana_cost": "{1}{W}", "oracle_text": "When this creature enters, you may pay {2}. If you do, create a Sorcerer Role token attached to it. (Enchanted creature gets +1/+1 and has \"Whenever this creature attacks, scry 1.\")", "power": "2", "set": "WOE", "toughness": "2", "type_line": "Creature \u2014 Human Peasant Wizard", "oracle_id": "1cf4e16b-2273-41c7-9bcd-0cdc78e12198", "name": "Unassuming Sage", "layout": "normal"}
{"collector_number": "70", "keywords": ["Role token", "Scry"], "mana_cost": "{3}{U}", "oracle_text": "Whenever you cast an instant or sorcery spell, create a Sorcerer Role token attached to up to one other target creature you control. (If you control another Role on it, put that one into the graveyard. Enchanted creature gets +1/+1 and has \"Whenever this creature attacks, scry 1.\")", "power": "2", "set": "WOE", "toughness": "4", "type_line": "Creature \u2014 Elemental Wizard", "oracle_id": "21486218-70ec-4c60-9844-8f7c80912333", "name": "Splashy Spellcaster", "layout": "normal"}
{"collector_number": "31", "keywords": ["Role token", "Vigilance", "Scry"], "mana_cost": "{1}{W}", "oracle_text": "Vigilance\nAt the beginning of combat on your turn, you may pay {1}. When you do, create a Sorcerer Role token attached to target creature you control. (If you control another Role on it, put that one into the graveyard. Enchanted creature gets +1/+1 and has \"Whenever this creature attacks, scry 1.\")", "power": "2", "set": "WOE", "toughness": "2", "type_line": "Creature \u2014 Human Peasant", "oracle_id": "51dad7d3-f91d-4bd8-aaed-235da42a448b", "name": "Spellbook Vendor", "layout": "normal"}
{"collector_number": "59", "keywords": ["Role token", "Scry"], "mana_cost": "{1}{U}", "oracle_text": "{1}, Sacrifice this creature: Draw a card. Create a Sorcerer Role token attached to up to one other target creature you control. Activate only as a sorcery. (If you control another Role on it, put that one into the graveyard. Enchanted creature gets +1/+1 and has \"Whenever this creature attacks, scry 1.\")", "power": "0", "set": "WOE", "toughness": "4", "type_line": "Artifact Creature \u2014 Construct", "oracle_id": "061e7fb2-2c04-4845-b60a-0e2512a2dec1", "name": "Living Lectern", "layout": "normal"}"#;

pub(crate) fn canonical_unassuming_sage() {
    run_with_compiler(
        canonical_compiler(),
        include_str!("../../../compliance/cases/sets/WOE/unassuming-sage.mtg"),
        include_str!("../../../compliance/cases/sets/WOE/unassuming-sage.check"),
    );
}

pub(crate) fn canonical_splashy_spellcaster() {
    run_with_compiler(
        canonical_compiler(),
        include_str!("../../../compliance/cases/sets/WOE/splashy-spellcaster.mtg"),
        include_str!("../../../compliance/cases/sets/WOE/splashy-spellcaster.check"),
    );
}

pub(crate) fn canonical_living_lectern() {
    run_with_compiler(
        canonical_compiler(),
        include_str!("../../../compliance/cases/sets/WOE/living-lectern.mtg"),
        include_str!("../../../compliance/cases/sets/WOE/living-lectern.check"),
    );
}

pub(crate) fn canonical_spellbook_vendor() {
    run_with_compiler(
        canonical_compiler(),
        include_str!("../../../compliance/cases/sets/WOE/spellbook-vendor.mtg"),
        include_str!("../../../compliance/cases/sets/WOE/spellbook-vendor.check"),
    );
}

pub(crate) fn reflexive_paid() {
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-reflexive-paid.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-reflexive-paid.check"
        ),
    );
}

pub(crate) fn reflexive_declined() {
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-reflexive-declined.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-reflexive-declined.check"
        ),
    );
}

pub(crate) fn sorcery() {
    run_case(
        include_str!("../../../compliance/cases/foundation/05-effects/role-sorcerer-sorcery.mtg"),
        include_str!("../../../compliance/cases/foundation/05-effects/role-sorcerer-sorcery.check"),
    );
}

pub(crate) fn zero_targets() {
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-zero-targets.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-zero-targets.check"
        ),
    );
}

pub(crate) fn creature_cast_near_miss() {
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-creature-cast-near-miss.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-creature-cast-near-miss.check"
        ),
    );
}

pub(crate) fn draw_without_target() {
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-draw-without-target.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-draw-without-target.check"
        ),
    );
}

pub(crate) fn host_controller() {
    run_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-host-controller.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/role-sorcerer-host-controller.check"
        ),
    );
}
