//! Cast-line target choices must be consumed by the selected announcement.
use crate::ExecutionPath;

const MASS: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/mass-damage-all-creatures.mtg");
const TARGETLESS_MODE: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/choose-one-or-more-targetless.mtg"
);
const TWO_MODES: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/choose-one-or-more-first-second.mtg"
);
const BUYBACK: &str =
    include_str!("../../../compliance/cases/foundation/02-casting/buyback-mana-paid.mtg");
const TEAMWORK: &str =
    include_str!("../../../compliance/cases/foundation/02-casting/teamwork-conditional-damage.mtg");

fn mass_cast(card: &str, action: &str) -> String {
    MASS.replace("\"Pyroclasm\"", &format!("\"{card}\""))
        .replace("red: 2, colorless: 2", "red: 2, green: 1, colorless: 2")
        .replace("  A cast $spell;\n  A cast $player_spell;", action)
}

fn native_source(source: &str) -> String {
    source.replace(", \"boundary:recipient-root-order\"", "")
}

#[test]
fn printed_targetless_spell_refuses_a_named_creature() {
    let legal = mass_cast("Kindle the Carnage", "  A cast $spell hold;");
    let extra = mass_cast(
        "Kindle the Carnage",
        "  A cast $spell targeting $B_creature hold;",
    );
    let row =
        include_str!("../../vizier-magic/tests/printed_recipient_roots/carnage_sources.jsonl")
            .lines()
            .find(|row| row.contains("6562f141-7f57-4218-b873-f2fc0211e124"))
            .unwrap();
    let oracle = serde_json::from_str(row).unwrap();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &[legal.as_bytes(), extra.as_bytes()],
        &[oracle],
    )
    .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = run(legal.as_bytes(), "printed-targetless", path);
        assert_eq!(
            result.code,
            0,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
        let result = run(extra.as_bytes(), "printed-targetless-extra", path);
        assert_eq!(
            result.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
        assert_eq!(
            result.output, b"spell did not offer the declared target choice",
            "{path:?}"
        );
    }
}

#[test]
fn cast_choices_are_consumed_after_selecting_the_form() {
    let paid = mass_cast("Pyroclasm", "  A cast $spell;");
    let paid_extra = mass_cast("Pyroclasm", "  A cast $spell targeting $B_creature;");
    let paid_group = mass_cast(
        "Pyroclasm",
        "  A cast $spell choosing { target_group 1 = [$B_creature]; };",
    );
    let manual = mass_cast(
        "Pyroclasm",
        "  A cast $spell; A payment spend red; A payment spend colorless; A payment commit;",
    );
    let manual_extra = mass_cast(
        "Pyroclasm",
        "  A cast $spell targeting $B_creature; A payment spend red; A payment spend colorless; A payment commit;",
    );
    let free = mass_cast("Ornithopter", "  A cast $spell;");
    let free_extra = mass_cast("Ornithopter", "  A cast $spell targeting $B_creature;");
    let targeted = mass_cast("Giant Growth", "  A cast $spell targeting $B_creature;");
    let invalid_target = mass_cast("Giant Growth", "  A cast $spell targeting $artifact;");
    let extra_group = mass_cast(
        "Giant Growth",
        "  A cast $spell choosing { target_group 1 = [$B_creature]; target_group 2 = [$A_creature]; };",
    );
    let modal_extra = TARGETLESS_MODE.replace(
        "as $spell choosing { mode_group 1 = [mode 3];",
        "as $spell targeting $creature choosing { mode_group 1 = [mode 3];",
    );
    let cases = [
        ("paid-targetless", paid.as_str(), 0, false),
        ("paid-extra", paid_extra.as_str(), 1, true),
        ("paid-group", paid_group.as_str(), 1, true),
        ("manual-payment", manual.as_str(), 0, false),
        ("manual-payment-extra", manual_extra.as_str(), 1, true),
        ("free-targetless", free.as_str(), 0, false),
        ("free-extra", free_extra.as_str(), 1, true),
        ("targeted", targeted.as_str(), 0, false),
        ("invalid-target", invalid_target.as_str(), 1, false),
        ("extra-group", extra_group.as_str(), 1, false),
        ("targetless-mode", TARGETLESS_MODE, 0, false),
        ("targetless-mode-extra", modal_extra.as_str(), 1, true),
        ("two-targeted-modes", TWO_MODES, 0, false),
        ("buyback", BUYBACK, 0, false),
        ("teamwork", TEAMWORK, 0, false),
    ];
    let sources = cases
        .iter()
        .map(|(_, source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, code, unused) in cases {
        let native_input = native_source(source);
        let native = run(native_input.as_bytes(), name, ExecutionPath::Native);
        let view = run(source.as_bytes(), name, ExecutionPath::PlayerView);
        for (path, result) in [
            (ExecutionPath::Native, &native),
            (ExecutionPath::PlayerView, &view),
        ] {
            assert_eq!(
                result.code,
                code,
                "{name} {path:?}: {}",
                String::from_utf8_lossy(&result.output)
            );
            if unused {
                assert_eq!(
                    result.output, b"spell did not offer the declared target choice",
                    "{name} {path:?}"
                );
            }
        }
        if code == 0 {
            assert_eq!(native.output, view.output, "{name}");
        }
    }
}

#[test]
fn rejected_extra_target_cancels_pending_payment() {
    use crate::{
        CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture_with_path,
        parse_input,
    };
    for card in ["Pyroclasm", "Ornithopter"] {
        let source = mass_cast(card, "  A cast $spell targeting $B_creature;");
        let parsed = parse_input(&source, "extra-target-payment.mtg").unwrap();
        let pack = CasePackCompiler::for_named_cards(&[
            card,
            "Kraken Hatchling",
            "Silent Observer",
            "Crimson Kobolds",
            "Urza's Bauble",
            "Rain of Embers",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let fixture = build_fixture(&input, pack.clone()).unwrap();
            let before = fixture.engine.state().clone();
            let result = execute_fixture_with_path(fixture, &input, path).unwrap();
            assert_eq!(result.report.category, CaseCategory::Illegal, "{path:?}");
            assert_eq!(&before, result.fixture.engine.state(), "{path:?}");
            assert!(
                result.fixture.engine.pending_payment().is_none(),
                "{path:?}"
            );
        }
    }
}

#[test]
fn a_declaration_of_no_target_needs_no_target_offer() {
    let source = mass_cast(
        "Pyroclasm",
        "  A cast $spell choosing { target_group 1 = []; };",
    );
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = native_source(&source);
    for (input, path) in [
        (native.as_str(), ExecutionPath::Native),
        (source.as_str(), ExecutionPath::PlayerView),
    ] {
        let result = run(input.as_bytes(), "no-declared-target", path);
        assert_eq!(
            result.code,
            0,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}
