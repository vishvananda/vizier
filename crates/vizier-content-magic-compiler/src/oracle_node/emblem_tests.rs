//! Emblem abilities lower as a recipient's abilities in the command zone.
use super::{CompilePath, emblem::quoted, tests::probe_source};
use crate::{AbilityKind, AbilityZone, CompiledCard, SourceDisplay, SourceToken};
use vizier_content_magic::RulesTextToken;

fn source(text: &str) -> crate::CardSource {
    let mut source = probe_source("Legendary Planeswalker — Nixilis", text);
    source.loyalty = Some("5".into());
    source
}

fn accepted(text: &str) -> CompiledCard {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    result.unwrap()
}

/// The pack loader checks the creating ability against its template.
fn load(card: CompiledCard) -> crate::LoadedCardPack {
    let rules = crate::default_ruleset().unwrap();
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &rules).unwrap();
    crate::load_cardpack(&bytes).unwrap()
}

#[test]
fn emblem_binds_a_distinct_command_trigger_and_preserves_its_quote() {
    let quote = "Whenever a player draws a card, you lose 2 life.";
    let card = accepted(&format!(
        "−8: Target opponent gets an emblem with \"{quote}\""
    ));
    let creator = &card.abilities[0];
    assert!(creator.spec.effects.is_empty());
    assert_eq!(creator.program, crate::compiler_emblem::program());
    let children = &card.emblems[&(0, 0)];
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].spec.active_zones, [AbilityZone::Command]);
    assert!(children[0].spec.targets.is_empty());
    assert!(children[0].spec.effects.is_empty());
    let mut changed = card.clone();
    changed.emblems.get_mut(&(0, 0)).unwrap()[0]
        .program
        .operations
        .pop();
    assert_ne!(
        changed.structured_evidence_hash(),
        card.structured_evidence_hash()
    );

    let identity = crate::compiler_emblem::template_identity(&card.card, 0, 0).unwrap();
    let pack = load(card);
    let catalog = &pack.catalog;
    let id = catalog
        .abilities
        .iter()
        .find_map(|ability| ability.emblem_definition)
        .unwrap();
    assert_eq!(catalog.card(id).unwrap().local_id.as_ref(), Some(&identity));
    let rendered =
        crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None).render_card(id);
    assert_eq!(rendered.plain_text(catalog).unwrap(), quote);
}

#[test]
fn emblem_recipient_is_the_controller_or_one_targeted_player() {
    let quote = "At the beginning of your end step, draw a card.";
    let you = accepted(&format!("−8: You get an emblem with \"{quote}\""));
    assert!(you.abilities[0].spec.targets.is_empty());
    assert_eq!(
        you.abilities[0].program,
        crate::compiler_emblem::controller_program()
    );
    load(you);
    let player = accepted(&format!(
        "−8: Target player gets an emblem with \"{quote}\""
    ));
    assert_eq!(player.abilities[0].spec.targets.len(), 1);
    assert_eq!(
        player.abilities[0].program,
        crate::compiler_emblem::program()
    );
    load(player);
}

#[test]
fn emblem_static_ability_functions_in_the_command_zone() {
    for quote in [
        "Creatures you control get +1/+0.",
        "Creatures you control get +2/+2 and have flying.",
        "Creatures you control have double strike, trample, hexproof, and haste.",
    ] {
        let card = accepted(&format!("−2: You get an emblem with \"{quote}\""));
        let children = &card.emblems[&(0, 0)];
        assert_eq!(children.len(), 1, "{quote}");
        assert_eq!(children[0].spec.kind, AbilityKind::Static, "{quote}");
        assert_eq!(children[0].spec.active_zones, [AbilityZone::Command]);
        load(card);
    }
}

#[test]
fn emblem_zone_change_trigger_can_target_and_deal_damage() {
    let card = accepted(
        "−7: You get an emblem with \"Whenever a Mountain you control enters, this emblem deals 4 damage to any target.\"",
    );
    let children = &card.emblems[&(0, 0)];
    assert_eq!(children[0].spec.kind, AbilityKind::Triggered);
    assert_eq!(children[0].spec.targets.len(), 1);
    load(card);
}

#[test]
fn emblem_schedules_an_ability_that_does_not_read_the_emblem() {
    for quote in [
        "Whenever an artifact is put into your graveyard from the battlefield, return that card to the battlefield at the beginning of the next end step.",
        "Whenever a creature dies, draw a card at the beginning of the next end step.",
    ] {
        let card = accepted(&format!("−10: You get an emblem with \"{quote}\""));
        let children = &card.emblems[&(0, 0)];
        assert_eq!(children[0].spec.kind, AbilityKind::Triggered, "{quote}");
        load(card);
    }
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "−10: You get an emblem with \"At the beginning of your upkeep, sacrifice this emblem at the beginning of the next end step.\"";
    let (_, result) = grammar.compile_with_path(&source(text), &rules);
    let reason = format!("{:?}", result.unwrap_err());
    assert!(
        reason.contains("the source as an object in this frame"),
        "{reason}"
    );
}

#[test]
fn emblem_grants_abilities_and_counts_for_its_controller() {
    for text in [
        "−6: You get an emblem with \"Creatures you control have haste and '{T}: This creature deals damage equal to its power to any target.'\"",
        "−7: You get an emblem with \"Creatures you control have trample and haste and get +2/+2 for each differently named dungeon you've completed.\"",
        "−7: You get an emblem with \"Instant and sorcery cards in your graveyard have retrace.\"",
    ] {
        load(accepted(text));
    }
}

#[test]
fn emblem_holds_each_quoted_ability_in_printed_order() {
    let card = accepted(
        "−6: You get an emblem with \"At the beginning of your draw step, draw two additional cards\" and \"At the beginning of your end step, discard your hand.\"",
    );
    let children = &card.emblems[&(0, 0)];
    assert_eq!(
        children
            .iter()
            .map(|child| child.ordinal)
            .collect::<Vec<_>>(),
        [0, 1]
    );
    load(card);
}

#[test]
fn emblem_abilities_that_the_command_zone_cannot_run_refuse() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        // A grant to spells that needs a second definition.
        "−8: You get an emblem with \"Instant and sorcery spells you cast have storm.\"",
        // No collector of this event reads the command zone.
        "−8: You get an emblem with \"Whenever a creature you control becomes tapped, you gain 1 life.\"",
        // An emblem has no characteristics to read (114.3).
        "−8: You get an emblem with \"At the beginning of your upkeep, sacrifice this emblem.\"",
        // A player rule, and a cost that taps the emblem.
        "−8: You get an emblem with \"You have no maximum hand size.\"",
        "−8: You get an emblem with \"{T}: Draw a card.\"",
        // One emblem for one player.
        "−8: Each opponent gets an emblem with \"At the beginning of your upkeep, you lose 1 life.\"",
        // One refused ability refuses the whole emblem.
        "−8: You get an emblem with \"At the beginning of your end step, draw a card\" and \"You have no maximum hand size.\"",
    ] {
        assert!(grammar.compile(&source(text), &rules).is_err(), "{text}");
    }
}

#[test]
fn emblem_display_copies_each_complete_quotation() {
    let display = |text: &str| SourceDisplay {
        tokens: vec![SourceToken::Fixed(RulesTextToken::Text(text.to_owned()))],
    };
    for text in ["no quote", "\"open", "\"\"", "\"one\" and \"two"] {
        assert!(quoted(&display(text)).is_none(), "{text}");
    }
    assert_eq!(
        quoted(&display("with \"one\" and \"two\"")),
        Some(vec![display("one"), display("two")])
    );
}
