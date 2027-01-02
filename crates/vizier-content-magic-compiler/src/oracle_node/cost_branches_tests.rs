//! Casting facts that select the announced shape of a spell.

use crate::CastingBranchSpec;

fn source(type_line: &str, text: &str, keywords: &[&str]) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cb11",
        "name": "Cost Branch Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": type_line,
        "oracle_text": text,
        "keywords": keywords,
    }))
    .expect("card source")
}

/// Compiles one made card through the node compiler and its catalog.
fn admit(text: &str, keywords: &[&str]) -> crate::CompiledCard {
    let source = source("Instant", text, keywords);
    let grammar = crate::OracleGrammarCompiler::shared().expect("grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    let (_, result) = grammar.compile_with_path(&source, &rules);
    let card = result.unwrap_or_else(|_| panic!("{text}: {:?}", grammar.audit_nodes(&source)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

/// Whether the node compiler refuses a card text.
fn refused(text: &str, keywords: &[&str]) -> bool {
    let grammar = crate::OracleGrammarCompiler::shared().expect("grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    grammar
        .compile_with_path(&source("Instant", text, keywords), &rules)
        .1
        .is_err()
}

/// The branch fact and the number of targets of each form.
fn forms(card: &crate::CompiledCard) -> Option<(CastingBranchSpec, Vec<usize>)> {
    let choice = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.mode_choice.as_ref())?;
    Some((
        choice.extension.branch.clone()?,
        choice.modes.iter().map(|mode| mode.targets.len()).collect(),
    ))
}

#[test]
fn a_kicked_target_belongs_to_the_kicked_form_alone() {
    let card = admit(
        "Kicker {1}{R}\nReturn target creature to its owner's hand. If this spell was kicked, it deals 2 damage to another target creature.",
        &["Kicker"],
    );
    assert_eq!(forms(&card), Some((CastingBranchSpec::Kicker, vec![1, 2])));
}

#[test]
fn a_kicked_restriction_is_read_by_its_own_form() {
    let card = admit(
        "Kicker {1}{B}\nExile target artifact or enchantment. If this spell was kicked, exile target nonland permanent instead.",
        &["Kicker"],
    );
    assert_eq!(forms(&card), Some((CastingBranchSpec::Kicker, vec![1, 1])));
}

#[test]
fn equal_announcements_stay_one_program() {
    let card = admit(
        "Kicker {4}\nDraw a card. If this spell was kicked, draw three cards instead.",
        &["Kicker"],
    );
    assert_eq!(forms(&card), None);
}

#[test]
fn a_promise_selects_the_announced_targets() {
    let card = admit(
        "Gift a card\nCost Branch Probe deals 2 damage to each creature. If the gift was promised, instead Cost Branch Probe deals 1 damage to any target and 2 damage to each creature.",
        &["Gift"],
    );
    assert_eq!(forms(&card), Some((CastingBranchSpec::Gift, vec![0, 1])));
}

#[test]
fn a_bargained_target_belongs_to_the_bargained_form_alone() {
    let card = admit(
        "Bargain (You may sacrifice an artifact, enchantment, or token as you cast this spell.)\nIf this spell was bargained, target land you control becomes a 3/3 Elemental creature with haste that's still a land.\nSearch your library for a basic land card, reveal it, put it into your hand, then shuffle.",
        &["Bargain"],
    );
    assert_eq!(forms(&card), Some((CastingBranchSpec::Bargain, vec![0, 1])));
}

#[test]
fn a_kicked_delayed_trigger_has_no_form_of_its_own() {
    assert!(refused(
        "Kicker {2}\nDestroy target creature. If this spell was kicked, destroy target artifact and draw a card at the beginning of the next turn's upkeep.",
        &["Kicker"],
    ));
}

#[test]
fn an_optional_cost_is_the_election_of_the_paid_form() {
    let card = admit(
        "As an additional cost to cast this spell, you may sacrifice an artifact.\nCost Branch Probe deals 2 damage to target creature or planeswalker. If this spell's additional cost was paid, Cost Branch Probe deals 4 damage instead.",
        &[],
    );
    let Some((CastingBranchSpec::AdditionalCost(cost), targets)) = forms(&card) else {
        panic!("forms: {:?}", forms(&card));
    };
    assert_eq!(targets, vec![1, 1]);
    assert_eq!(cost.additional_costs.len(), 1);
}

#[test]
fn an_optional_waterbend_is_the_election_of_the_paid_form() {
    let card = admit(
        "As an additional cost to cast this spell, you may waterbend {4}.\nAll creatures get -2/-2 until end of turn. If this spell's additional cost was paid, you gain 1 life.",
        &[],
    );
    let Some((CastingBranchSpec::AdditionalCost(cost), targets)) = forms(&card) else {
        panic!("forms: {:?}", forms(&card));
    };
    assert_eq!(targets, vec![0, 0]);
    assert!(matches!(
        cost.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::Waterbend(4)
        )]
    ));
    // An amount that X fixes is not one announced cost of a form.
    assert!(refused(
        "As an additional cost to cast this spell, you may waterbend {X}.\nAll creatures get -2/-2 until end of turn. If this spell's additional cost was paid, you gain 1 life.",
        &[],
    ));
}

#[test]
fn a_kicked_contribution_belongs_to_the_kicked_form() {
    let card = admit(
        "Kicker {1}\nTarget creature gets +0/+3 until end of turn. If this spell was kicked, that creature also gains hexproof until end of turn.",
        &["Kicker"],
    );
    assert_eq!(forms(&card), Some((CastingBranchSpec::Kicker, vec![1, 1])));
}

#[test]
fn a_raised_mode_count_keeps_its_condition_and_ordinary_maximum() {
    let card = admit(
        "Choose one. If you control a Wizard as you cast this spell, you may choose two instead.\n• Draw a card.\n• Destroy target artifact.\n• You gain 2 life.",
        &[],
    );
    let choice = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.mode_choice.as_ref())
        .expect("modal spell");
    assert_eq!((choice.minimum, choice.maximum), (1, 2));
    let count = choice.extension.maximum_condition.as_ref().expect("count");
    assert_eq!(count.otherwise, 1);
}

/// Whether a permanent with this text compiles through the node compiler.
fn permanent(text: &str, keywords: &[&str]) -> bool {
    let source = source("Creature — Elf", text, keywords);
    let grammar = crate::OracleGrammarCompiler::shared().expect("grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    grammar.compile_with_path(&source, &rules).1.is_ok()
}

#[test]
fn a_cost_rule_counts_the_casts_that_its_filter_names() {
    for text in [
        "The second spell you cast each turn costs {1} less to cast.",
        "The first creature spell you cast each turn costs {2} less to cast.",
        "The first kicked spell you cast each turn costs {1} less to cast.",
        "The first face-down creature spell you cast each turn costs {3} less to cast.",
    ] {
        assert!(permanent(text, &[]), "{text}");
    }
}

/// "An opponent controls" applies to the spell and to the permanent, so one
/// predicate holds both: a spell, or a permanent that is no land.
#[test]
fn a_controller_of_a_spell_or_a_permanent_applies_to_both() {
    use crate::{TargetObjectDomain, TargetSpecPredicate};
    use vizier_rules::{ObjectPredicate, StackFact};
    let card = admit(
        "Return target spell or nonland permanent an opponent controls to its owner's hand.",
        &[],
    );
    let TargetSpecPredicate::ObjectMatching {
        domain: TargetObjectDomain::SpellOrPermanent,
        predicate: ObjectPredicate::All(parts),
        ..
    } = &card.abilities[0].spec.targets[0].predicate
    else {
        panic!("{:?}", card.abilities[0].spec.targets);
    };
    let spell = ObjectPredicate::OnStack(StackFact::Spell);
    let [
        ObjectPredicate::Any(kinds),
        ObjectPredicate::ControlledByOpponentOf(0),
    ] = parts.as_slice()
    else {
        panic!("{parts:?}");
    };
    assert_eq!(
        kinds.as_slice(),
        [
            spell.clone(),
            ObjectPredicate::All(vec![
                ObjectPredicate::Not(Box::new(spell)),
                ObjectPredicate::Not(Box::new(ObjectPredicate::CardTypes(
                    crate::PermanentType::Land.runtime_bit()
                ))),
            ]),
        ]
    );
}

#[test]
fn one_slot_over_a_spell_and_a_permanent_keeps_a_predicate_for_each() {
    for text in [
        "Choose target spell or permanent that's red or green. Its owner puts it on their choice of the top or bottom of their library.",
        "The owner of target spell or creature puts it on their choice of the top or bottom of their library.",
    ] {
        let card = admit(text, &[]);
        assert!(
            card.abilities
                .iter()
                .any(|ability| ability.spec.targets.iter().any(|target| matches!(
                    target.predicate,
                    crate::TargetSpecPredicate::KindsMatching { .. }
                ))),
            "{text}"
        );
    }
}

#[test]
fn an_awaken_spell_keeps_its_delayed_trigger_in_both_forms() {
    let card = admit(
        "Whenever a creature attacks this turn, it gains lifelink until end of turn.\nAwaken 4—{4}{W}",
        &["Awaken"],
    );
    assert!(card.abilities.iter().any(|ability| {
        ability
            .spec
            .mode_choice
            .as_ref()
            .is_some_and(|choice| choice.modes.len() == 2)
    }));
}

#[test]
fn an_entwined_spell_can_regenerate_in_one_mode() {
    let card = admit(
        "Choose one —\n• Regenerate each creature you control.\n• This spell deals 1 damage to each creature and each player.\nEntwine {B}",
        &["Entwine"],
    );
    let choice = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.mode_choice.as_ref())
        .expect("modal spell");
    assert_eq!(choice.maximum, 2);
}

#[test]
fn a_search_belongs_to_the_form_that_makes_it() {
    let card = admit(
        "Kicker {2}\nSearch your library for a basic land card, put it onto the battlefield, then shuffle. If this spell was kicked, instead search your library for two basic land cards, put them onto the battlefield, then shuffle.",
        &["Kicker"],
    );
    assert_eq!(forms(&card), Some((CastingBranchSpec::Kicker, vec![0, 0])));
}

#[test]
fn a_kicker_sacrifice_of_a_type_or_subtype_is_printed_from_its_form() {
    let card = admit(
        "Kicker\u{2014}Sacrifice an artifact or Goblin.\nCost Branch Probe deals 4 damage to target creature. If this spell was kicked, it also deals 4 damage to target player or planeswalker.",
        &["Kicker"],
    );
    assert_eq!(forms(&card), Some((CastingBranchSpec::Kicker, vec![1, 2])));
}

#[test]
fn teamwork_can_open_both_modes() {
    let card = admit(
        "Teamwork 3\nChoose one. If this spell was cast using teamwork, choose both instead.\n\u{2022} Put a +1/+1 counter on target creature.\n\u{2022} Target creature gets -2/-2 until end of turn.",
        &["Teamwork"],
    );
    let choice = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.mode_choice.as_ref())
        .expect("modal spell");
    assert_eq!((choice.minimum, choice.maximum), (1, 2));
    assert_eq!(
        choice.extension.branch,
        Some(CastingBranchSpec::TeamworkBoth)
    );
}

#[test]
fn an_optional_cost_can_open_every_mode() {
    let card = admit(
        "As an additional cost to cast this spell, you may blight 2. (You may put two -1/-1 counters on a creature you control.)\nChoose one. If this spell's additional cost was paid, choose both instead.\n• Destroy target artifact or enchantment.\n• Destroy target creature with mana value 3 or greater.",
        &[],
    );
    let choice = card
        .abilities
        .iter()
        .find_map(|ability| ability.spec.mode_choice.as_ref())
        .expect("modal spell");
    assert_eq!((choice.minimum, choice.maximum), (1, 2));
    assert_eq!(
        choice
            .extension
            .entwine
            .as_ref()
            .map(|cost| cost.additional_costs.len()),
        Some(1)
    );
}
