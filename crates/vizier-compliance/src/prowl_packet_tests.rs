//! Recipient impact: prowl adds typed cost election and public damage-time
//! creature-type evidence. These native/recipient twins exercise both permitted
//! wire views, independent roots, issued casting/payment and resolution choices.
//! Unified integration admission remains unverified outside this source tree.
use crate::ExecutionPath;

fn verify(source: &str, check: &str) {
    // The corpus runner owns final checkpoints in published set cases. Exercise
    // that same private boundary in these focused native/recipient contracts.
    let checkpointed;
    let source = if check.starts_with("legal;") {
        let (body, tail) = source.rsplit_once('}').unwrap();
        checkpointed = format!("{body}  checkpoint;\n}}{tail}");
        checkpointed.as_str()
    } else {
        source
    };
    let sources = [source.as_bytes()];
    let oracle = include_str!("../../../fixtures/cards/registered-prowl.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    let mut session =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    let native = session(source.as_bytes(), "prowl-packet.mtg", ExecutionPath::Native);
    let expected = u8::from(check.starts_with("illegal;"));
    assert_eq!(
        native.code,
        expected,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    let output = String::from_utf8_lossy(&native.output);
    for line in check
        .lines()
        .filter(|line| !line.is_empty() && !matches!(*line, "legal;" | "illegal;"))
    {
        assert!(output.contains(line), "missing {line}\n{output}");
    }
    let recipient = session(
        source.as_bytes(),
        "prowl-packet.mtg",
        ExecutionPath::PlayerView,
    );
    assert_eq!(
        recipient.code,
        expected,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    if expected == 0 {
        assert_eq!(recipient.output, native.output);
    }
}

pub(crate) fn latchkey_entry_and_flying_agree_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/MOR/latchkey-faerie.mtg"),
        include_str!("../../../compliance/cases/sets/MOR/latchkey-faerie.check"),
    );
}
pub(crate) fn morsel_loss_gain_and_conditional_draw_agree_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/MOR/morsel-theft.mtg"),
        include_str!("../../../compliance/cases/sets/MOR/morsel-theft.check"),
    );
}
pub(crate) fn earwig_targeted_search_and_shuffle_agree_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/MOR/earwig-squad.mtg"),
        include_str!("../../../compliance/cases/sets/MOR/earwig-squad.check"),
    );
}
pub(crate) fn throng_damage_tokens_and_extra_turn_agree_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/MOR/notorious-throng.mtg"),
        include_str!("../../../compliance/cases/sets/MOR/notorious-throng.check"),
    );
}

pub(crate) fn foundation_blocked_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/blocked.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/blocked.check"),
    );
}

pub(crate) fn foundation_earwig_squad_payoff_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/earwig-squad-payoff.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/earwig-squad-payoff.check"),
    );
}

pub(crate) fn foundation_faerie_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/faerie.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/faerie.check"),
    );
}

pub(crate) fn foundation_goblin_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/goblin.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/goblin.check"),
    );
}

pub(crate) fn foundation_hybrid_cost_agrees_through_recipient_roots() {
    verify(
        include_str!("testdata/prowl-hybrid-cost-original.mtg"),
        include_str!("testdata/prowl-hybrid-cost-original.check"),
    );
}

pub(crate) fn foundation_latchkey_faerie_payoff_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/latchkey-faerie-payoff.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/latchkey-faerie-payoff.check"),
    );
}

pub(crate) fn foundation_morsel_theft_payoff_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/morsel-theft-payoff.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/morsel-theft-payoff.check"),
    );
}

pub(crate) fn foundation_noncombat_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/noncombat.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/noncombat.check"),
    );
}

pub(crate) fn foundation_normal_cost_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/normal-cost.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/normal-cost.check"),
    );
}

pub(crate) fn foundation_notorious_throng_payoff_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/notorious-throng-payoff.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/notorious-throng-payoff.check"),
    );
}

pub(crate) fn foundation_other_controller_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/other-controller.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/other-controller.check"),
    );
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/other-controller-normal-cost.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/prowl/other-controller-normal-cost.check"
        ),
    );
    verify(
        include_str!(
            "../../../compliance/cases/foundation/prowl/other-controller-owned-damage.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/prowl/other-controller-owned-damage.check"
        ),
    );
}

#[test]
fn synthetic_wrong_controller_prowl_refusal_remains_exact() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "synthetic Prowl from a Rogue controlled by another player",
        include_bytes!("testdata/prowl-other-controller-original.mtg"),
        include_str!("testdata/prowl-other-controller-original.check"),
    )]);
}

pub(crate) fn foundation_prevented_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/prevented.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/prevented.check"),
    );
}

pub(crate) fn foundation_previous_turn_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/previous-turn.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/previous-turn.check"),
    );
}

pub(crate) fn foundation_rogue_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/rogue.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/rogue.check"),
    );
}

pub(crate) fn foundation_source_left_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/source-left.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/source-left.check"),
    );
}

pub(crate) fn foundation_underpayment_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/underpayment.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/underpayment.check"),
    );
}

pub(crate) fn foundation_variable_cost_agrees_through_recipient_roots() {
    verify(
        include_str!("testdata/prowl-variable-cost-original.mtg"),
        include_str!("testdata/prowl-variable-cost-original.check"),
    );
}

pub(crate) fn foundation_wrong_type_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/wrong-type.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/wrong-type.check"),
    );
}

pub(crate) fn foundation_zero_cost_agrees_through_recipient_roots() {
    verify(
        include_str!("testdata/prowl-zero-cost-original.mtg"),
        include_str!("testdata/prowl-zero-cost-original.check"),
    );
}

#[test]
fn combat_entitlement_preserves_retained_mana_payment_roots() {
    verify(
        include_str!("../../../compliance/cases/foundation/prowl/retained-mana.mtg"),
        include_str!("../../../compliance/cases/foundation/prowl/retained-mana.check"),
    );
}

#[test]
fn hypothetical_prowl_cost_shapes_remain_exact_on_both_boundaries() {
    for (source, check) in [
        (
            include_str!("testdata/prowl-hybrid-cost-original.mtg"),
            include_str!("testdata/prowl-hybrid-cost-original.check"),
        ),
        (
            include_str!("testdata/prowl-variable-cost-original.mtg"),
            include_str!("testdata/prowl-variable-cost-original.check"),
        ),
        (
            include_str!("testdata/prowl-zero-cost-original.mtg"),
            include_str!("testdata/prowl-zero-cost-original.check"),
        ),
    ] {
        verify(source, check);
    }
}
