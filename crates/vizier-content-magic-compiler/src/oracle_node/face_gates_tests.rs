//! Card checks that must follow the parsed face, not the source metadata.

use crate::{CardCoverage, CompiledCard};

fn compile(
    type_line: &str,
    oracle_text: &str,
    keywords: &[&str],
) -> Result<CompiledCard, Box<CardCoverage>> {
    compile_costed("{1}{U}", type_line, oracle_text, keywords)
}

fn compile_costed(
    mana_cost: &str,
    type_line: &str,
    oracle_text: &str,
    keywords: &[&str],
) -> Result<CompiledCard, Box<CardCoverage>> {
    let creature = type_line.starts_with("Creature");
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000face",
        "name": "Face Gate Probe", "layout": "normal", "mana_cost": mana_cost,
        "type_line": type_line, "oracle_text": oracle_text, "keywords": keywords,
        "power": creature.then_some("2"), "toughness": creature.then_some("2"),
    }))
    .expect("source");
    crate::OracleGrammarCompiler::shared()
        .expect("pinned grammar")
        .compile(&source, &crate::default_ruleset().expect("ruleset"))
}

fn refusal(type_line: &str, oracle_text: &str, keywords: &[&str]) -> String {
    let coverage = compile(type_line, oracle_text, keywords).expect_err(oracle_text);
    coverage
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.detail.as_str())
        .collect::<Vec<_>>()
        .join("; ")
}

#[test]
fn mode_names_of_the_metadata_prove_nothing() {
    let card = compile(
        "Instant",
        "Choose one —\n• Kill — Destroy target creature.\n• Stun — Tap target creature.",
        &["Kill", "Stun"],
    )
    .expect("labelled modes");
    assert!(card.card.keywords.is_empty());
}

#[test]
fn keyword_actions_of_the_metadata_need_no_evidence() {
    for (type_line, text, action) in [
        (
            "Creature — Wizard",
            "When this creature enters, create a 1/1 blue Bird creature token with flying and \"Whenever this token attacks, surveil 1.\"",
            "Surveil",
        ),
        (
            "Creature — Cleric",
            "When this creature enters, transform target Incubator token you control.",
            "Transform",
        ),
        ("Instant", "Draw a card.", "Triple"),
    ] {
        compile(type_line, text, &[action]).unwrap_or_else(|coverage| {
            panic!("{action}: {:?}", coverage.diagnostics);
        });
    }
}

#[test]
fn a_keyword_ability_that_no_node_carries_still_refuses() {
    for (keyword, expected) in [
        ("Morph", "unsupported keyword data"),
        ("Fortify", "unsupported keyword data"),
        ("Gravestorm", "unsupported keyword data"),
        ("Cycling", "Cycling has no admitted AST ability"),
        ("Kicker", "Kicker metadata has no matching AST cost"),
    ] {
        let detail = refusal("Creature — Wizard", "{2}: Draw a card.", &[keyword]);
        assert!(detail.contains(expected), "{keyword}: {detail}");
    }
}

#[test]
fn a_battle_names_the_missing_engine_rules() {
    let detail = refusal(
        "Battle — Siege",
        "When this Siege enters, draw a card.",
        &["Transform"],
    );
    assert!(detail.contains("only a Siege with a back face"), "{detail}");
}

const LEAVE: &str = "When this creature leaves the battlefield, return the exiled card to the battlefield under its owner's control.";

fn admits(type_line: &str, oracle_text: &str, keywords: &[&str]) {
    compile(type_line, oracle_text, keywords).unwrap_or_else(|coverage| {
        panic!("{oracle_text}: {:?}", coverage.diagnostics);
    });
}

#[test]
fn an_optional_entry_exile_keeps_its_linked_return() {
    let text =
        format!("When this creature enters, you may exile another target creature.\n{LEAVE}");
    let card = compile("Creature — Cleric", &text, &[]).expect("optional linked exile");
    let entry = &card.abilities[0];
    assert_eq!(
        entry.program,
        vizier_content_magic::linked_target_exile_program::entry()
    );
    assert_eq!(
        entry.link.expect("link").role,
        crate::AbilityLinkRole::Exiler
    );
}

#[test]
fn an_entry_that_the_linked_program_cannot_hold_keeps_its_body_and_a_record() {
    // The linked program would replace the whole entry body. Such an entry
    // keeps its own program, and the return reads the engine's record of the
    // cards that this object exiled (rules 607.2a and 607.3).
    for entry in [
        "When this creature enters, exile target creature. You gain 2 life.",
        "When this creature enters, exile all other creatures.",
        "When this creature enters, exile two target lands.",
    ] {
        let text = format!("{entry}\n{LEAVE}");
        let card = compile("Creature — Cleric", &text, &[]).expect("record reader");
        assert_ne!(
            card.abilities[0].program,
            vizier_content_magic::linked_target_exile_program::entry(),
            "{entry}"
        );
        assert!(card.abilities[0].link.is_none(), "{entry}");
        assert!(
            vizier_content_magic::reads_exile_record(&card.abilities[1].program),
            "{entry}"
        );
    }
    // The second instruction is still part of the entry program.
    let text =
        format!("When this creature enters, exile target creature. You gain 2 life.\n{LEAVE}");
    let card = compile("Creature — Cleric", &text, &[]).expect("record reader");
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::LifeChange,
                        ..
                    }
                )
            })
    );
    // An exile that the engine does not record still names the gap.
    let text = format!(
        "Exile a creature card from your graveyard: Add {{C}}.\nWhen this creature enters, exile target creature. You gain 2 life.\n{LEAVE}"
    );
    let detail = refusal("Creature — Cleric", &text, &[]);
    assert!(
        detail.contains("record of the cards that a mana cost or a replacement exiles"),
        "{detail}"
    );
}

#[test]
fn a_permanent_announces_its_printed_additional_cost() {
    for cost in [
        "discard a card",
        "sacrifice a creature or pay {3}",
        "sacrifice a creature, discard a card, or pay 4 life",
    ] {
        admits(
            "Creature — Horror",
            &format!("As an additional cost to cast this spell, {cost}."),
            &[],
        );
    }
}

#[test]
fn a_kicker_belongs_to_any_permanent_spell() {
    admits(
        "Artifact",
        "Multikicker {2}\nThis artifact enters with a charge counter on it for each time it was kicked.",
        &["Multikicker"],
    );
    // Either cost of one kicker ability makes the spell kicked (rule
    // 702.33c).
    admits(
        "Creature — Angel",
        "Kicker {B} and/or {R}\nWhen this creature enters, if it was kicked, draw a card.",
        &["Kicker"],
    );
}

#[test]
fn a_cost_branch_beside_x_or_a_second_target_paragraph_names_the_gap() {
    admits(
        "Instant",
        "Cleave {3}{U}\nReturn target [Wolf or Werewolf] creature to its owner's hand.\nDraw a card.",
        &["Cleave"],
    );
    let detail = refusal(
        "Instant",
        "Cleave {3}{U}\nReturn target [Wolf or Werewolf] creature to its owner's hand.\nTap target creature.",
        &["Cleave"],
    );
    assert!(detail.contains("SpellBesideCostBranch"), "{detail}");
    let coverage = compile_costed(
        "{X}{R}",
        "Instant",
        "Face Gate Probe deals X damage to target creature you don't control.\nOverload {X}{X}{R}{R}",
        &["Overload"],
    )
    .expect_err("overload with X");
    let detail = format!("{:?}", coverage.diagnostics);
    assert!(detail.contains("VariableBesideCostBranch"), "{detail}");
}

#[test]
fn printed_costs_and_grants_without_quotes_are_admitted() {
    for (type_line, text, keywords) in [
        (
            "Instant",
            "Buyback—Discard two cards.\nCounter target spell.",
            &["Buyback"][..],
        ),
        (
            "Instant",
            "Cast this spell only during combat on your turn.\nChoose one —\n• Creatures you control gain double strike until end of turn.\n• Untap all creatures you control.\nEntwine {1}{R}",
            &["Entwine"][..],
        ),
        (
            "Sorcery",
            "As an additional cost to cast this spell, tap three untapped white creatures you control.\nExile target creature.\nFlashback {5}{W}",
            &["Flashback"][..],
        ),
        (
            "Creature — Human Pilot",
            "Vehicles you control have crew 2.",
            &[][..],
        ),
        (
            "Creature — Ape Berserker",
            "Trample; rampage 2\nThis creature can't be blocked except by three or more creatures.",
            &["Trample", "Rampage"][..],
        ),
    ] {
        admits(type_line, text, keywords);
    }
}

#[test]
fn a_mana_restriction_on_x_needs_no_damage_result() {
    let card = compile_costed(
        "{X}{1}{B}",
        "Sorcery",
        "Spend only black mana on X.\nFace Gate Probe deals X damage to any target and you gain X life.",
        &[],
    )
    .expect("restricted X");
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.spec.variable_mana_requirement.is_some())
    );
}

#[test]
fn a_repeated_branch_takes_its_own_continuation_slots() {
    // Two tests repeat the default branch, which asks for a card.
    admits(
        "Sorcery",
        "Look at the top three cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order. If there is an instant card and a sorcery card in your graveyard, instead put two of them into your hand and the rest on the bottom of your library in any order.",
        &[],
    );
}

#[test]
fn a_program_declares_the_capabilities_of_its_operations() {
    // A staged manifest dread asks no state query.
    admits(
        "Sorcery",
        "Return up to one target nonland permanent to its owner's hand. Manifest dread.",
        &["Manifest dread"],
    );
}

#[test]
fn an_ability_can_phase_out_and_replace_a_death() {
    admits(
        "Creature — Djinn",
        "Whenever this creature phases in, target creature phases out.",
        &[],
    );
    admits(
        "Creature — Beast",
        "When this creature enters, it fights up to one target creature an opponent controls. If that creature would die this turn, exile it instead.",
        &[],
    );
}
