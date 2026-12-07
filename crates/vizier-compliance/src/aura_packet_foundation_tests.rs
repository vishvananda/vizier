//! Recipient impact: typed attachment detachment, graveyard scaling, and the
//! composition of granted combat and attached-artifact triggers. Production
//! owners are reconfigure/attachment, `static_contribution_spell_cards`, and the
//! ordinary damage/zone trigger observers. Unified integration admission is
//! unverified until the source-bound recipient tests pass on that checkout.
//! Base: 1cba9fe805af5c4ea04b9726306ed5c8214706f6. Positive cases are
//! `foundation.effects.attached_equipment_entry_detach`,
//! `foundation.effects.attached_equipment_control_reuse`,
//! `foundation.effects.attached_graveyard_power_updates`,
//! `foundation.effects.attached_combat_token_controller`,
//! `foundation.effects.attached_combat_token_multiple_grants`, and
//! `foundation.effects.attached_artifact_end_step_death`. Counterexamples are
//! `foundation.effects.attached_equipment_entry_detach_departed` and
//! `foundation.effects.attached_combat_token_blocked`. `PlayerView` execution checks
//! both recipients, serialized views, independent roots and issued actions at
//! initial state and every affected payment, departure and resolution boundary.
use crate::ExecutionPath;

type Case = (&'static str, &'static str, &'static str);

fn cases() -> [Case; 4] {
    macro_rules! case {
        ($name:literal) => {
            (
                $name,
                include_str!(concat!(
                    "../../../compliance/cases/foundation/05-effects/",
                    $name,
                    ".mtg"
                )),
                include_str!(concat!(
                    "../../../compliance/cases/foundation/05-effects/",
                    $name,
                    ".check"
                )),
            )
        };
    }
    [
        case!("attached-equipment-entry-detach"),
        case!("attached-graveyard-power-updates"),
        (
            "attached-combat-token-controller",
            include_str!("testdata/attached-combat-token-controller-probe.mtg"),
            include_str!("testdata/attached-combat-token-controller-probe.check"),
        ),
        (
            "attached-artifact-end-step-death",
            include_str!("testdata/attached-artifact-end-step-death-probe.mtg"),
            include_str!("testdata/attached-artifact-end-step-death-probe.check"),
        ),
    ]
}

fn check(result: &crate::adapter::AdapterResult, name: &str, expected: &str) {
    let output = String::from_utf8_lossy(&result.output);
    assert_eq!(result.code, 0, "{name}: {output}");
    for fact in expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        assert!(
            output.lines().any(|line| line == fact),
            "{name}: missing {fact}\n{output}"
        );
    }
}

pub(crate) fn parsed_aura_foundations_run_natively() {
    crate::aura_trigger_review_tests::aura_trigger_foundations_run_natively();
    let cases = cases();
    let sources: Vec<_> = cases
        .iter()
        .map(|(_, source, _)| source.as_bytes())
        .collect();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, expected) in cases {
        check(
            &execute(source.as_bytes(), name, ExecutionPath::Native),
            name,
            expected,
        );
    }
}

pub(crate) fn parsed_aura_foundations_agree_through_recipients() {
    crate::aura_trigger_review_tests::aura_trigger_foundations_run_through_player_views();
    let cases = cases();
    let sources: Vec<_> = cases
        .iter()
        .map(|(_, source, _)| source.as_bytes())
        .collect();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, expected) in cases {
        let native = execute(source.as_bytes(), name, ExecutionPath::Native);
        let recipient = execute(source.as_bytes(), name, ExecutionPath::PlayerView);
        check(&recipient, name, expected);
        assert_eq!(
            native.output, recipient.output,
            "recipient observations: {name}"
        );
    }
}

pub(crate) fn attachment_departure_and_blocked_damage_agree_through_recipients() {
    crate::aura_trigger_review_tests::page_counter_choices_and_departures_run_through_player_views(
    );
    let cases = [
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-entry-detach-departed.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-entry-detach-departed.check"
            ),
        ),
        (
            include_str!("testdata/attached-combat-token-blocked-probe.mtg"),
            include_str!("testdata/attached-combat-token-blocked-probe.check"),
        ),
    ];
    let sources: Vec<_> = cases.iter().map(|(source, _)| source.as_bytes()).collect();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, expected) in cases {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            check(
                &execute(source.as_bytes(), "aura-counterexample", path),
                "aura-counterexample",
                expected,
            );
        }
    }
}

pub(crate) fn equipment_control_and_repeated_granted_triggers_use_their_own_sources() {
    crate::aura_trigger_review_tests::independent_untap_grants_run_through_player_views();
    crate::aura_trigger_review_tests::untap_limit_lifetimes_run_through_player_views();
    let equipment = include_str!("testdata/carry-away-legacy.mtg")
        .replace("definitions {", "definitions {\n card @aura { name = \"Generic Equipment Control Aura\"; mana_cost = [colored blue 2]; types = [enchantment]; subtypes = [aura]; oracle_text = \"Enchant Equipment\\nWhen this Aura enters, unattach enchanted Equipment.\\nYou control enchanted Equipment.\"; }")
        .replace("A cast \"Carry Away\"", "A cast @aura");
    let combat = include_str!("testdata/attached-combat-token-multiple-grants-probe.mtg");
    let sources = [equipment.as_bytes(), combat.as_bytes()];
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        check(
            &execute(equipment.as_bytes(), "equipment-control", path),
            "equipment-control",
            "legal;\n$equipment.controller = A;\n$carrier.power = 2;\n$aura.zone = battlefield;",
        );
        check(
            &execute(combat.as_bytes(), "repeated-grant", path),
            "repeated-grant",
            "legal;\n$host.power = 6;\nA.life = 14;\n$created_token_1.controller = B;\n$created_token_2.controller = B;",
        );
    }
}

pub(crate) fn noncombat_damage_does_not_trigger_and_pending_artifact_damage_uses_lki() {
    crate::aura_trigger_review_tests::attack_thresholds_and_cleanup_run_through_player_views();
    crate::aura_trigger_review_tests::hand_size_condition_is_rechecked_at_resolution();
    let combat = include_str!(
        "../../../compliance/cases/foundation/05-effects/attached-combat-token-controller.mtg"
    );
    let noncombat = combat
        .replace(
            "card \"Balduvian Bears\" as $host",
            "card \"Prodigal Sorcerer\" as $host",
        )
        .replace(
            "B attack [$host] at A;",
            "A pass priority; B activate $host ability printed 1 targeting A;",
        );
    let attached_artifact = include_str!(
        "../../../compliance/cases/foundation/05-effects/attached-artifact-end-step-death.mtg"
    );
    let pending = attached_artifact.replace(
        "  A pass priority;\n  B pass priority;\n  A cast \"Smelt\"",
        "  A cast \"Smelt\"",
    );
    let sources = [noncombat.as_bytes(), pending.as_bytes()];
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        check(
            &execute(noncombat.as_bytes(), "noncombat", path),
            "noncombat",
            "legal;\nA.life = 19;\nB.life = 20;\nbattlefield.objects = [$aura, $host];",
        );
        check(
            &execute(pending.as_bytes(), "pending-artifact", path),
            "pending-artifact",
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-artifact-end-step-death.check"
            ),
        );
    }
}

#[test]
fn equipment_reuse_and_control_expiration_agree_through_recipients() {
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/attached-equipment-control-reuse.mtg"
    );
    let expected = include_str!(
        "../../../compliance/cases/foundation/05-effects/attached-equipment-control-reuse.check"
    );
    let mut execute = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        check(
            &execute(source.as_bytes(), "equipment-reuse", path),
            "equipment-reuse",
            expected,
        );
    }
}
