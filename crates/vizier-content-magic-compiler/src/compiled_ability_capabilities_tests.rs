use vizier_rules::{ActionKind, Capability};

use crate::{compiler_ruleset, ruleset_for_cards};

const MODAL_CHOOSER_DISCARD: &str = r#"{"oracle_id":"00000000-0000-0000-0000-00000000f001","name":"Modal chooser discard","layout":"normal","type_line":"Sorcery","mana_cost":"{1}{B}","oracle_text":"Choose one —\n• Target opponent discards two cards.\n• Target opponent reveals their hand. You choose a nonland card from it. That player discards that card."}"#;

pub(crate) fn assert_modal_program_capabilities_extend_ruleset() {
    let full = crate::default_ruleset().expect("full ruleset");
    let card = crate::compile_oracle_fixture(MODAL_CHOOSER_DISCARD, &full).expect("modal card");
    let capability = Capability::CoreAction(ActionKind::RevealHandDiscardByChooser);

    let stable = compiler_ruleset::stable_base_ruleset().expect("stable base ruleset");
    assert!(!stable.capabilities().contains(&capability));
    let ability = &card.abilities[0];
    assert!(!ability.program.required_capabilities.contains(&capability));
    assert!(
        ability
            .modes
            .iter()
            .any(|mode| { mode.program.required_capabilities.contains(&capability) })
    );
    let extended =
        ruleset_for_cards(&stable, std::slice::from_ref(&card)).expect("extended ruleset");

    assert!(extended.capabilities().contains(&capability));
    for mode in &ability.modes {
        extended.verify(&mode.program).expect("linked mode program");
    }
    let unchanged = ruleset_for_cards(&extended, &[card]).expect("repeated extension");
    assert_eq!(unchanged.hash(), extended.hash());
}
