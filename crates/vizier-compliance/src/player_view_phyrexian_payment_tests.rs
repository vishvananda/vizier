//! The paired adapter checks both permitted recipients after every boundary.
pub(super) fn phyrexian_activations_and_exemplars_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/04-mana/phyrexian-activation-white-mana-and-life",
            0,
        ),
        (
            "foundation/04-mana/phyrexian-activation-blue-mana-and-life",
            0,
        ),
        (
            "foundation/04-mana/phyrexian-activation-black-mana-and-life",
            0,
        ),
        (
            "foundation/04-mana/phyrexian-activation-red-mana-and-life",
            0,
        ),
        (
            "foundation/04-mana/phyrexian-activation-green-mana-and-life",
            0,
        ),
        ("foundation/04-mana/phyrexian-activation-mixed", 0),
        ("foundation/04-mana/phyrexian-activation-source-life", 0),
        ("foundation/04-mana/phyrexian-cast-mana-then-life", 0),
        ("sets/NPH/vault-skirge", 0),
        ("sets/NPH/blinding-souleater", 0),
        ("sets/NPH/gut-shot", 0),
        ("sets/NPH/gitaxian-probe", 0),
    ]);
}

pub(super) fn ordinary_symbols_and_unaffordable_life_are_refused_by_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/04-mana/phyrexian-activation-unaffordable", 1),
        (
            "foundation/04-mana/phyrexian-activation-ordinary-near-miss",
            1,
        ),
    ]);
}

pub(super) fn phyrexian_payment_roots_preserve_both_recipients_and_selected_life() {
    use crate::player_view_sequence_tests::{ready, rebuild, submit};
    use vizier_magic::{AbilityActivation, MagicCommand, ManaPaymentChoice, PaymentSelection};
    let source = include_str!(
        "../../../compliance/cases/foundation/04-mana/phyrexian-activation-red-mana-and-life.mtg"
    );
    let mut fixture = ready(source);
    let payer = fixture.players["A"];
    submit(
        &mut fixture.engine,
        payer,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: fixture.objects["subject"],
                ability_ordinal: 0,
            },
        },
    );
    let graph = fixture.engine.semantic_reference_graph(payer).unwrap();
    let mut root = rebuild(&fixture.engine, &graph).expect("independent payment root");
    for engine in [&mut fixture.engine, &mut root] {
        let payment = engine.pending_payment().unwrap();
        submit(
            engine,
            payer,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    phyrexian_life: 2,
                    ..Default::default()
                }),
            },
        );
    }
    for viewer in fixture.engine.players() {
        let actual = root.semantic_reference_graph(viewer).unwrap();
        let expected = fixture.engine.semantic_reference_graph(viewer).unwrap();
        // Graph-local timestamp inventories can retain different unused setup
        // witnesses; compare the live facts and issued continuation they bind.
        assert_eq!(actual.players, expected.players);
        assert_eq!(actual.pending_payment, expected.pending_payment);
        assert_eq!(actual.stack, expected.stack);
        assert_eq!(actual.battlefield, expected.battlefield);
        assert_eq!(actual.effects, expected.effects);
    }
}

// This public proof uses one red Phyrexian symbol in two activations. It does
// not resolve the exact same-activation two-symbol shape: reviewed Dominus
// candidates remain pending while their additional costs or abilities are
// unsupported. Preserve the original synthetic shape below.
#[test]
fn original_two_symbol_same_activation_remains_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.mana.phyrexian_activation_mixed-original-two-symbol-activation",
        include_bytes!("testdata/phyrexian-activation-mixed-original/original.mtg"),
        include_str!("testdata/phyrexian-activation-mixed-original/original.check"),
    )]);
}
