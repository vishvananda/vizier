//! Keyword mechanics and cost parts: each case states the accepted reading
//! and a near reading that still refuses.
use super::context::NodeCapability;
use super::tests::audit;

fn lowers(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_tiered_spell_chooses_one_costed_mode() {
    lowers(
        "Instant",
        "Tiered (Choose one additional cost.)\n\u{2022} Cure \u{2014} {0} \u{2014} You gain 2 life.\n\u{2022} Curaga \u{2014} {3}{W} \u{2014} You gain 6 life.",
    );
}

#[test]
fn a_tiered_mode_cost_is_fixed_mana() {
    refuses(
        "Instant",
        "Tiered\n\u{2022} Cure \u{2014} {X} \u{2014} You gain 2 life.\n\u{2022} Curaga \u{2014} {3} \u{2014} You gain 6 life.",
        NodeCapability::Slot("fixed Spree cost"),
    );
}

#[test]
fn a_cost_exiles_the_stated_top_cards_of_the_library() {
    lowers(
        "Creature \u{2014} Human",
        "{2}, Exile the top card of your library: You gain 1 life.",
    );
    lowers(
        "Artifact",
        "{2}, Exile the top two cards of your library: You gain 1 life.",
    );
    // The cost moves a library card, so the ability is no mana ability and
    // uses the stack (rule 605.1a).
    let audits = audit(
        "Creature \u{2014} Human",
        "{T}, Exile the top card of your library: Add {C}.",
    );
    assert!(
        matches!(
            audits.as_slice(),
            [row] if matches!(
                &row.lowered,
                Some(super::frame::NodeAbility::Activated(activated)) if !activated.mana_ability
            )
        ),
        "{audits:?}"
    );
}

#[test]
fn earthbend_reads_a_computed_amount() {
    lowers(
        "Sorcery",
        "Earthbend X, where X is the number of creatures you control.",
    );
    lowers(
        "Creature \u{2014} Human",
        "When this creature enters, earthbend X, where X is its power.",
    );
}

#[test]
fn an_activated_ability_can_make_a_player_lose() {
    lowers("Artifact", "{T}: Target player loses the game.");
}

#[test]
fn connive_and_endure_are_instructions_of_a_sequence() {
    lowers(
        "Sorcery",
        "Target creature you control connives. You gain 2 life.",
    );
    lowers(
        "Instant",
        "You gain 2 life. Target creature you control connives.",
    );
    lowers(
        "Creature \u{2014} Bird",
        "Whenever this creature attacks, you lose 1 life and this creature endures 1.",
    );
}

#[test]
fn a_sole_instruction_ends_the_turn() {
    lowers("Instant", "End the turn.");
    lowers(
        "Instant",
        "End the turn. At the beginning of your next end step, you lose the game.",
    );
    refuses(
        "Sorcery",
        "Destroy all creatures. End the turn.",
        NodeCapability::Engine("end the turn after another effect or a condition"),
    );
}

#[test]
fn eternalize_takes_a_discard_beside_its_mana() {
    lowers(
        "Creature \u{2014} Snake Warrior",
        "Eternalize\u{2014}{3}{U}{U}, Discard a card. ({3}{U}{U}, Discard a card, Exile this card from your graveyard: Create a token that's a copy of it, except it's a 4/4 black Zombie Snake Warrior with no mana cost. Eternalize only as a sorcery.)",
    );
}

#[test]
fn an_unowned_keyword_names_the_part_that_it_lacks() {
    refuses(
        "Instant",
        "Ripple 4",
        NodeCapability::Engine("casting revealed cards of the same name"),
    );
}

#[test]
fn transfigure_sacrifices_and_searches_as_a_sorcery() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::tests::probe_source("Creature \u{2014} Human", "Transfigure {1}{B}{B}");
    let card = compiler.compile(&source, &rules).unwrap();
    let spec = &card.abilities[0].spec;
    let activation = spec.activation.as_ref().expect("an activated ability");
    // Rule 702.71a.
    assert_eq!(activation.timing, crate::ActivationTiming::Sorcery);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    let choice = activation
        .resolution_object_choice
        .as_deref()
        .or(spec.resolution_object_choice.as_ref())
        .expect("one search");
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue
    );
    assert_eq!((choice.minimum, choice.maximum), (0, 1));
}
