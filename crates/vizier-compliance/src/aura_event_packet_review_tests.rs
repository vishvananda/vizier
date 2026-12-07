//! Recipient impact: attached `ZoneChange` token triggers reuse the existing LKI
//! object parameter; received Damage retains its observed attachment incarnation
//! in the trigger capture. Optional private discard extends the shared
//! `hand_selection` bounds and typed action 253, using the existing object-group
//! continuation and knowledge grant. The paired cases below cover initial views,
//! departure, trigger placement, private suspension, issued choices and resolution
//! through the adapter's serialized recipient views. Unified integration admission
//! remains unverified until integration runs this packet on its final base.
//! Positive proof: `foundation.effects.attached_death_token_lki_power`,
//! `foundation.effects.attached_leave_token_source_leaves`,
//! `foundation.effects.attached_damage_destroy_source_reattaches` and
//! `foundation.effects.optional_private_discard_targets_self`, plus all four
//! assigned set cases. Negative proof: `foundation.effects.attached_death_token_ignores_bounce`,
//! `foundation.effects.optional_private_discard_rejects_land` and
//! `foundation.effects.attached_own_creature_enchant_rejects_opponent`.
//! The independent-root proof is `aura_event_root_tests`; a nonacting recipient
//! receives the existing redacted private-wait marker and cannot answer it.
use crate::ExecutionPath;

fn check(cases: &[&str]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = cases
        .iter()
        .map(|name| std::fs::read(root.join(format!("compliance/cases/{name}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    let references = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/aura-event-review-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&references, &oracle).unwrap();
    let mut failures = Vec::new();
    for (name, source) in cases.iter().zip(&sources) {
        let expected =
            std::fs::read_to_string(root.join(format!("compliance/cases/{name}.check"))).unwrap();
        let code = u8::from(expected.starts_with("illegal;"));
        let native = run(source, name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        if native.code != code || recipient.code != code {
            failures.push(format!(
                "{name}: expected {code}; Native {}: {}; PlayerView {}: {}",
                native.code,
                String::from_utf8_lossy(&native.output),
                recipient.code,
                String::from_utf8_lossy(&recipient.output)
            ));
            continue;
        }
        if code == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
            let output = String::from_utf8_lossy(&native.output);
            for fact in expected.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line.trim() == fact.trim()),
                    "{name}: missing {fact}:\n{output}"
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub(crate) fn assigned_auras_agree_through_both_recipient_views() {
    check(&[
        "sets/TSP/griffin-guide",
        "sets/GTC/murder-investigation",
        "sets/KHM/valor-of-the-worthy",
        "sets/DSK/cracked-skull",
    ]);
}

pub(crate) fn attachment_departure_tokens_retain_lki_and_exclude_nondeath() {
    check(&[
        "foundation/05-effects/attached-death-token-lki-power",
        "foundation/05-effects/attached-death-token-negative-power",
        "foundation/05-effects/attached-death-token-ignores-bounce",
        "foundation/05-effects/attached-leave-token-source-leaves",
        "foundation/05-effects/attached-own-creature-enchant-rejects-opponent",
    ]);
}

pub(crate) fn private_optional_discard_admits_decline_and_refuses_lands() {
    check(&[
        "foundation/05-effects/optional-private-discard-declines",
        "foundation/05-effects/optional-private-discard-land-only",
        "foundation/05-effects/optional-private-discard-rejects-land",
        "foundation/05-effects/optional-private-discard-targets-self",
    ]);
}

pub(crate) fn damage_trigger_retains_the_observed_incarnation_after_departure() {
    check(&[
        "foundation/05-effects/attached-damage-destroy-source-leaves",
        "foundation/05-effects/attached-damage-destroy-source-reattaches",
        "foundation/05-effects/attached-damage-destroy-reattached-subject-leaves",
        "foundation/05-effects/attached-damage-destroy-subject-returns",
    ]);
}
