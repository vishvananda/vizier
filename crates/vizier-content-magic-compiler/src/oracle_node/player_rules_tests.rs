//! Static rules that say which acts players can do and when, with near
//! misses that must refuse.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    DefinitionCatalog, StaticOperation, StaticRestriction, decode_static_operation,
    decode_static_restriction,
};
use vizier_rules::{
    ActionKind, ActivationClass, CastOrigin, Operation, ProhibitedAct, ProhibitedPlayers,
    SpellAbility, SpellChange, SpellFrequency, StandingSpells,
};

use super::CompilePath;
use super::context::Lowering;
use super::rule_change::player_static;
use super::rule_change::prohibition::activation_class;

fn source(type_line: &str, text: &str) -> crate::CardSource {
    super::tests::probe_source(type_line, text)
}

fn catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn refused(type_line: &str, text: &str) -> bool {
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source(type_line, text))
        .expect("readable faces")
        .iter()
        .any(|audit| !audit.refusals.is_empty())
}

fn restrictions(catalog: &DefinitionCatalog) -> Vec<StaticRestriction> {
    catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| catalog.program(*program))
        .filter_map(|program| decode_static_restriction(program).ok())
        .gather()
}

#[test]
fn next_spell_life_alternative_reads_the_spell_at_announcement() {
    let catalog = catalog(
        "Creature — Vampire Warlock",
        "Flying\n{1}{B}, {T}: Rather than pay the mana cost of the next spell you cast this turn, you may pay life equal to that spell's mana value.",
    );
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| ability.activation.is_some())
        .expect("activated ability");
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    assert!(program.operations.iter().any(|operation| {
        matches!(operation, Operation::ChangeSpell { inputs, next: Some(next), changes }
            if inputs.len() == 1
                && inputs[0].value_type == vizier_rules::ValueType::Player
                && next.this_turn
                && next.standing.is_none()
                && next.predicate.is_none()
                && next.origin.is_none()
                && changes == &[SpellChange::OfferLifeByManaValue])
    }));
}

#[test]
fn a_flash_permission_is_a_standing_spell_rule() {
    use ProhibitedPlayers::{Controller, EachPlayer};
    use SpellFrequency::{Every, FirstEachTurn};
    for (text, players, frequency, filtered, subtypes) in [
        (
            "You may cast spells as though they had flash.",
            Controller,
            Every,
            false,
            &[][..],
        ),
        (
            "You may cast creature spells as though they had flash.",
            Controller,
            Every,
            true,
            &[][..],
        ),
        (
            "Any player may cast creature and enchantment spells as though they had flash.",
            EachPlayer,
            Every,
            true,
            &[][..],
        ),
        (
            "You may cast Aura and Equipment spells as though they had flash.",
            Controller,
            Every,
            true,
            &["Aura", "Equipment"][..],
        ),
        (
            "You may cast the first creature spell you cast each turn as though it had flash.",
            Controller,
            FirstEachTurn,
            true,
            &[][..],
        ),
    ] {
        let found = restrictions(&catalog("Enchantment", text));
        let [
            StaticRestriction::SpellRule {
                rule,
                changes,
                predicate,
                words,
                bound: None,
            },
        ] = found.as_slice()
        else {
            panic!("{text}: {found:?}");
        };
        let expected = StandingSpells {
            players,
            frequency,
            origin: None,
            span: vizier_rules::StandingSpan::Static,
        };
        assert_eq!(*rule, expected, "{text}");
        assert_eq!(changes, &[SpellChange::AsThoughFlash], "{text}");
        assert_eq!(predicate.is_some(), filtered, "{text}");
        assert_eq!(words, subtypes, "{text}");
    }
}

#[test]
fn a_time_limit_on_casting_is_a_prohibition() {
    for (text, act) in [
        (
            "Players can cast spells only during their own turns.",
            ProhibitedAct::CastSpellOutsideOwnTurn(ProhibitedPlayers::EachPlayer),
        ),
        (
            "Each opponent can cast spells only any time they could cast a sorcery.",
            ProhibitedAct::CastSpellOutsideSorceryTiming(ProhibitedPlayers::Opponents),
        ),
    ] {
        let found = restrictions(&catalog("Creature — Bear", text));
        assert_eq!(
            found,
            [StaticRestriction::Prohibition {
                act,
                predicate: None,
                words: Vec::new(),
            }],
            "{text}"
        );
    }
}

#[test]
fn a_spell_timing_rule_refuses_what_it_cannot_hold() {
    // The host that the spell could enchant is not a fact of the spell.
    assert!(refused(
        "Creature — Bear",
        "You may cast Aura spells with enchant creature as though they had flash."
    ));
    let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let opponents = ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController);
    let nth = |ordinal, by: &ir::PlayerSet, scope| ir::ObjectFilter::NthCast {
        ordinal: ir::Expr::Constant(ordinal),
        spells: Box::new(ir::ObjectFilter::Any),
        by: Some(by.clone()),
        scope,
    };
    let lower = |players: &ir::PlayerSet, spells, timing| {
        let rule = ir::PlayerRule::SpellTiming { spells, timing };
        player_static(&mut Lowering::default(), players, &rule)
    };
    let flash = ir::SpellTiming::Flash;
    assert!(
        lower(
            &controller,
            nth(1, &controller, ir::CastScope::Turn),
            flash.clone()
        )
        .is_ok()
    );
    for spells in [
        nth(2, &controller, ir::CastScope::Turn),
        nth(1, &opponents, ir::CastScope::Turn),
        nth(1, &controller, ir::CastScope::Game),
    ] {
        assert!(lower(&controller, spells, flash.clone()).is_err());
    }
    // A limit on the time of a cast has no ordinal.
    assert!(
        lower(
            &controller,
            nth(1, &controller, ir::CastScope::Turn),
            ir::SpellTiming::OwnTurnOnly
        )
        .is_err()
    );
    let chosen = ir::PlayerSet::One(ir::PlayerRef::Chosen);
    assert!(lower(&chosen, ir::ObjectFilter::Any, flash).is_err());
}

#[test]
fn a_player_act_is_a_described_prohibition() {
    use ProhibitedPlayers::{Controller, EachPlayer};
    for (text, act, filtered) in [
        (
            "You can't play lands.",
            ProhibitedAct::PlayLand(Controller),
            false,
        ),
        (
            "Players can't cycle cards.",
            ProhibitedAct::Activate(ActivationClass::Cycling, Some(EachPlayer)),
            false,
        ),
        (
            "Players can't activate planeswalkers' loyalty abilities.",
            ProhibitedAct::Activate(ActivationClass::Loyalty, Some(EachPlayer)),
            true,
        ),
        (
            "Creature spells can't be cast.",
            ProhibitedAct::CastSpell(EachPlayer),
            true,
        ),
    ] {
        let found = restrictions(&catalog("Enchantment", text));
        let [
            StaticRestriction::Prohibition {
                act: found_act,
                predicate,
                ..
            },
        ] = found.as_slice()
        else {
            panic!("{text}: {found:?}");
        };
        assert_eq!(*found_act, act, "{text}");
        assert_eq!(predicate.is_some(), filtered, "{text}");
    }
}

#[test]
fn a_rule_of_affected_permanents_is_a_prohibition_contribution() {
    let text = "Activated abilities of artifacts and creatures can't be activated \
                unless they're mana abilities.";
    let catalog = catalog("Artifact", text);
    let operations = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|contribution| catalog.program(contribution.program))
        .map(decode_static_operation)
        .gather::<Vec<_>>();
    assert_eq!(
        operations,
        [Ok(StaticOperation::Prohibited(ProhibitedAct::Activate(
            ActivationClass::NonMana,
            None
        )))],
        "{text}"
    );
}

#[test]
fn an_activation_filter_names_one_class_or_none() {
    use ir::ActivationFilter as F;
    let not = |excluded| F::Not(Box::new(excluded));
    let loyalty = || F::Is(ir::StackTrait::Loyalty);
    for (filter, class) in [
        (F::Any, Some(ActivationClass::All)),
        (not(F::Mana), Some(ActivationClass::NonMana)),
        (loyalty(), Some(ActivationClass::Loyalty)),
        (
            F::All(vec![not(F::Mana), not(loyalty())]),
            Some(ActivationClass::NeitherManaNorLoyalty),
        ),
        (F::Cycling, Some(ActivationClass::Cycling)),
        (F::Mana, None),
        (not(loyalty()), None),
        (F::All(vec![F::Cycling, not(F::Mana)]), None),
        (F::Either(vec![F::Mana, loyalty()]), None),
        (F::HasReminderText, None),
    ] {
        let found = activation_class(&filter).map(|(class, _)| class);
        assert_eq!(found, class, "{filter:?}");
    }
}

/// Whether each defender exception of the card holds a condition.
fn defender_exceptions(type_line: &str, text: &str) -> Vec<bool> {
    let catalog = catalog(type_line, text);
    catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter(|contribution| {
            catalog
                .program(contribution.program)
                .map(decode_static_operation)
                == Some(Ok(StaticOperation::CanAttackAsThoughNoDefender))
        })
        .map(|contribution| contribution.condition.is_some())
        .gather()
}

#[test]
fn a_defender_exception_is_a_contribution_that_keeps_its_condition() {
    for (text, guarded) in [
        (
            "Creatures you control can attack as though they didn't have defender.",
            false,
        ),
        // The group reads the keyword after the ability layer (rule 613.11).
        (
            "Creatures you control with defender can attack as though they didn't have \
             defender.",
            false,
        ),
        (
            "Defender\nThis creature can attack as though it didn't have defender as long as \
             you control a Gate.",
            true,
        ),
        (
            "Defender\nAs long as you control three or more artifacts, this creature gets +2/+2 \
             and can attack as though it didn't have defender.",
            true,
        ),
    ] {
        assert_eq!(
            defender_exceptions("Creature — Wall", text),
            [guarded],
            "{text}"
        );
    }
    // The exception against some defending players is another rule.
    assert!(refused(
        "Creature — Wall",
        "This creature can attack players who attacked you during their last turn as though it \
         didn't have defender."
    ));
}

#[test]
fn a_temporary_combat_requirement_names_one_creature() {
    for (text, expected) in [
        (
            "Target creature blocks this turn if able.",
            ActionKind::CreateRuleEffect,
        ),
        (
            "Target creature an opponent controls attacks you this turn if able.",
            ActionKind::RequireAttackAtPlayer,
        ),
    ] {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source("Sorcery", text), &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction { kind, .. } if *kind == expected
                )),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
    // A group takes later members, so the rule stays about the description
    // (rule 611.2c) and no member is captured.
    let rules = crate::default_ruleset().unwrap();
    let text = "Each creature your opponents control blocks this turn if able.";
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source("Sorcery", text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let live: Vec<_> = catalog
        .programs
        .iter()
        .filter_map(
            |program| match vizier_content_magic::decode_static_operation(program) {
                Ok(vizier_content_magic::StaticOperation::RuleMatching {
                    act: vizier_rules::ProhibitedAct::Live(rule, window),
                    ..
                }) => Some((rule, window)),
                _ => None,
            },
        )
        .gather();
    assert_eq!(
        live,
        [(
            vizier_rules::LiveRule::BlocksIfAble,
            vizier_rules::LiveWindow::Lasting
        )]
    );
    // A directed attack is one action on one announced creature.
    assert!(refused(
        "Sorcery",
        "Each creature your opponents control attacks target opponent this turn if able."
    ));
}

#[test]
fn an_ability_of_spells_is_a_standing_spell_rule() {
    let convoke = SpellChange::GrantAbility(SpellAbility::Convoke);
    for (text, change, origin, filtered) in [
        (
            "Spells you cast from exile have convoke.",
            convoke.clone(),
            Some(CastOrigin::Exile),
            false,
        ),
        (
            "Noncreature spells you cast from exile have convoke.",
            convoke,
            Some(CastOrigin::Exile),
            true,
        ),
        (
            "Spells you cast have delve.",
            SpellChange::GrantAbility(SpellAbility::Delve),
            None,
            false,
        ),
        (
            "Spells you cast with mana value 5 or greater cost {1} less to cast and can't be countered.",
            SpellChange::CantBeCountered,
            None,
            true,
        ),
    ] {
        let found: Vec<_> = restrictions(&catalog("Enchantment", text))
            .into_iter()
            .filter_map(|restriction| {
                if let StaticRestriction::SpellRule {
                    rule,
                    changes,
                    predicate,
                    ..
                } = restriction
                {
                    Some((rule, changes, predicate.is_some()))
                } else {
                    None
                }
            })
            .gather();
        let rule = StandingSpells {
            players: ProhibitedPlayers::Controller,
            frequency: SpellFrequency::Every,
            origin,
            span: vizier_rules::StandingSpan::Static,
        };
        assert_eq!(found, vec![(rule, vec![change], filtered)], "{text}");
    }
}

#[test]
fn an_ability_that_the_engine_cannot_give_remains_refused() {
    // A recorded cast names no owner of the graveyard that it left.
    let text = "The first spell you cast from your graveyard each turn has cascade.";
    assert!(refused("Enchantment", text), "{text}");
}

/// "You gain protection from the color of your choice" keeps the color that
/// the resolution chose (rules 608.2d and 702.16a). A protection from a color
/// that no resolution chooses stays refused.
#[test]
fn a_player_takes_protection_from_the_chosen_color() {
    let lowers = |text: &str| {
        super::tests::audit("Instant", text)
            .iter()
            .all(|row| row.refusals.is_empty())
    };
    assert!(lowers(
        "You gain protection from the color of your choice until end of turn."
    ));
    assert!(!lowers(
        "You gain protection from the chosen color until end of turn."
    ));
}

/// "When this land enters, choose a land card name" is the record that the
/// linked static abilities read (rules 607.2d and 603.6a). A name choice of
/// another trigger stays refused.
#[test]
fn an_enters_trigger_records_the_name_that_it_chooses() {
    let lowers = |text: &str| {
        super::tests::audit("Land", text)
            .iter()
            .all(|row| row.refusals.is_empty())
    };
    assert!(lowers("When this land enters, choose a land card name."));
    assert!(!lowers(
        "When this land leaves the battlefield, choose a land card name."
    ));
}

/// A creature that has no name is a description that a block restriction can
/// read (rules 509.1b and 708.2a). A history that no record holds stays
/// refused.
#[test]
fn a_block_restriction_can_describe_creatures_without_a_name() {
    let lowers = |text: &str| {
        super::tests::audit("Creature — Human", text)
            .iter()
            .all(|row| row.refusals.is_empty())
    };
    assert!(lowers(
        "This creature can't be blocked by creatures that don't have a name."
    ));
    assert!(!lowers(
        "This creature can't be blocked by creatures that blocked this turn."
    ));
}

/// "Creatures your opponents control" is a quality of a source: permanents,
/// and "you" of the object with the protection (rules 109.2, 109.5 and
/// 702.16a). A quality that reads an ability stays refused.
#[test]
fn protection_reads_the_creatures_of_opponents() {
    let lowers = |quality: &str| {
        let text = format!(
            "Target creature you control gains protection from {quality} until end of turn."
        );
        super::tests::audit("Instant", &text)
            .iter()
            .all(|row| row.refusals.is_empty())
    };
    assert!(lowers("creatures your opponents control"));
    assert!(!lowers("modified creatures"));
}

/// "Blocked or was blocked this turn" names both sides of a block (rules
/// 509.1g and 509.1h). "That was blocked this turn" alone is one reading of
/// "that blocked", so it stays refused here.
#[test]
fn a_destruction_reads_both_sides_of_the_blocks_of_the_turn() {
    let rows = super::tests::audit(
        "Enchantment",
        "At end of combat, destroy each creature that blocked or was blocked this turn.",
    );
    assert!(rows.iter().all(|row| row.refusals.is_empty()));
}
