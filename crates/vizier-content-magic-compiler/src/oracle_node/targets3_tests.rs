//! Target predicates over the player of the event, a damage recipient and a
//! spell or ability on the stack (rules 601.2c and 608.2b).

use vizier_content_magic::TargetObjectDomain;

use super::CompilePath;
use super::context::NodeCapability;
use super::tests::probe_source;
use crate::{TargetSpecPredicate, TargetSpecPredicateInput};

/// The card, if each of its abilities lowers, after the artifact admits it.
fn compiled(type_line: &str, mana_cost: &str, text: &str) -> crate::CompiledCard {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = probe_source(type_line, text);
    source.mana_cost = Some(mana_cost.to_owned());
    let (path, result) = grammar.compile_with_path(&source, &rules);
    let card = result.unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

fn predicates(card: &crate::CompiledCard) -> Vec<TargetSpecPredicate> {
    card.abilities
        .iter()
        .flat_map(|ability| &ability.spec.targets)
        .map(|target| target.predicate.clone())
        .collect()
}

fn refusals(type_line: &str, text: &str) -> Vec<NodeCapability> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    grammar
        .audit_nodes(&probe_source(type_line, text))
        .unwrap()
        .into_iter()
        .flat_map(|ability| ability.refusals)
        .map(|refusal| refusal.capability)
        .collect()
}

#[test]
fn a_target_reads_the_player_of_the_event() {
    // The defending player of an attack has a predicate of its own (rule
    // 508.5).
    let card = compiled(
        "Creature \u{2014} Ogre",
        "{4}{R}{R}",
        "Whenever this creature attacks, destroy target artifact defending player controls \
         and draw a card.",
    );
    let found = predicates(&card);
    assert!(
        matches!(
            found.as_slice(),
            [TargetSpecPredicate::DefendingPlayerPermanentTypes(types)]
                if types.as_slice() == [crate::PermanentType::Artifact]
        ),
        "{found:?}"
    );
    for text in [
        "Whenever this creature deals combat damage to a player, destroy target artifact \
         that player controls.",
        "At the beginning of each opponent's upkeep, tap target creature that player controls.",
    ] {
        let card = compiled("Creature \u{2014} Ogre", "{4}{R}{R}", text);
        let found = predicates(&card).into_iter().any(|predicate| {
            matches!(predicate, TargetSpecPredicate::ObjectMatching { inputs, .. }
                if inputs.contains(&TargetSpecPredicateInput::EventPlayer))
        });
        assert!(found, "{text}");
    }
}

#[test]
fn a_player_that_an_earlier_target_names_is_not_the_event_player() {
    let card = compiled(
        "Instant",
        "{R}{R}",
        "Node Probe deals 1 damage to target player or planeswalker and 1 damage to target \
         creature that player or that planeswalker's controller controls.",
    );
    let found = predicates(&card);
    assert!(
        matches!(
            found.as_slice(),
            [
                TargetSpecPredicate::PlayerOrPlaneswalker,
                TargetSpecPredicate::Related {
                    relation: vizier_content_magic::TargetRelation::ControlledByTargetPlayer {
                        target_group: 1
                    },
                    ..
                }
            ]
        ),
        "{found:?}"
    );
}

#[test]
fn an_excluding_filter_keeps_every_player() {
    for (text, domain) in [
        (
            "Whenever this creature is dealt damage, it deals that much damage to any other \
             target.",
            TargetObjectDomain::PermanentOrPlayer,
        ),
        (
            "Whenever a Dragon you control is dealt damage, it deals that much damage to any \
             target that isn't a Dragon.",
            TargetObjectDomain::PermanentOrPlayer,
        ),
    ] {
        let card = compiled("Creature \u{2014} Dragon", "{3}{R}{R}", text);
        let found = predicates(&card).into_iter().any(|predicate| {
            matches!(predicate, TargetSpecPredicate::ObjectMatching { domain: found, .. }
                if found == domain)
        });
        assert!(found, "{text}");
    }
}

#[test]
fn a_stack_target_reads_the_shared_predicate() {
    let text = "Counter target activated ability, triggered ability, or legendary spell.";
    let card = compiled("Instant", "{1}{U}", text);
    let found = predicates(&card);
    assert!(
        matches!(found.as_slice(), [TargetSpecPredicate::StackObject { .. }]),
        "{found:?}"
    );
    // Abilities alone have a predicate of their own.
    let card = compiled(
        "Instant",
        "{U}",
        "Counter target activated or triggered ability.",
    );
    let found = predicates(&card);
    assert!(
        matches!(
            found.as_slice(),
            [TargetSpecPredicate::ActivatedOrTriggeredAbility]
        ),
        "{found:?}"
    );
}

#[test]
fn one_target_can_be_a_spell_or_a_permanent() {
    let card = compiled(
        "Instant",
        "{U}",
        "Return target spell or creature to its owner's hand.",
    );
    let found = predicates(&card).into_iter().any(|predicate| {
        matches!(
            predicate,
            TargetSpecPredicate::ObjectMatching {
                domain: TargetObjectDomain::SpellOrPermanent,
                ..
            } | TargetSpecPredicate::KindsMatching { .. }
        )
    });
    assert!(found);
}

#[test]
fn a_single_graveyard_group_states_one_owner() {
    let card = compiled(
        "Sorcery",
        "{1}{B}",
        "Exile up to three target cards from a single graveyard.",
    );
    let found = predicates(&card);
    assert!(
        matches!(found.as_slice(), [TargetSpecPredicate::SameOwner(_)]),
        "{found:?}"
    );
}

#[test]
fn a_group_states_what_its_targets_hold_together() {
    use vizier_content_magic::{TargetLimit, TargetRelation, TargetTotal};
    let related = |card: &crate::CompiledCard| {
        predicates(card)
            .into_iter()
            .filter_map(|predicate| {
                if let TargetSpecPredicate::Related { relation, .. } = predicate {
                    Some(relation)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    for (type_line, mana_cost, text, expected) in [
        (
            "Sorcery",
            "{2}{W}",
            "Return up to three target creature cards with total mana value 3 or less from \
             your graveyard to the battlefield.",
            TargetRelation::TotalAtMost {
                property: TargetTotal::ManaValue,
                limit: TargetLimit::Constant(3),
            },
        ),
        (
            "Instant",
            "{1}{R}",
            "Node Probe deals 2 damage to any target and 1 damage to any other target.",
            TargetRelation::OtherThanTargets { target_group: 1 },
        ),
        (
            "Sorcery",
            "{2}{B}",
            "Return two target creature cards that share a creature type from your graveyard to \
             your hand.",
            TargetRelation::SharedCreatureType,
        ),
    ] {
        let card = compiled(type_line, mana_cost, text);
        assert_eq!(related(&card), vec![expected], "{text}");
    }
    // No engine part picks a target at random.
    let found = refusals(
        "Instant",
        "Destroy target creature an opponent controls chosen at random.",
    );
    assert!(
        found.contains(&NodeCapability::Engine("random target choice")),
        "{found:?}"
    );
}

#[test]
fn a_group_reads_how_many_targets_it_can_hold() {
    for (type_line, mana_cost, text) in [
        (
            "Sorcery",
            "{X}{X}{G}",
            "Destroy up to X target artifacts and/or enchantments.",
        ),
        (
            "Instant",
            "{X}{G}",
            "Put a +1/+1 counter on each of up to X target creatures you control.",
        ),
    ] {
        let card = compiled(type_line, mana_cost, text);
        let found = predicates(&card);
        assert!(
            matches!(
                found.as_slice(),
                [TargetSpecPredicate::UpToCount {
                    count: TargetSpecPredicateInput::ChosenX,
                    ..
                }]
            ),
            "{text}: {found:?}"
        );
    }
    // The X of a cycling cost is the X of the ability that it triggers (rule
    // 702.29c).
    let found = refusals(
        "Creature \u{2014} Elephant",
        "Cycling {X}{2}{R}\nWhen you cycle this card, destroy up to X target artifacts.",
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn each_opponent_takes_a_target_group_of_its_own() {
    let card = compiled(
        "Creature \u{2014} Human",
        "{3}{U}{U}",
        "When this creature enters, for each opponent, gain control of up to one target creature \
         that player controls with mana value 3 or less until end of turn.",
    );
    let found = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.spec.targets)
        .map(|target| target.chooser)
        .collect::<Vec<_>>();
    assert_eq!(
        found,
        [crate::TargetChooser::AbilityControllerForEachOpponent]
    );
}

#[test]
fn a_group_reads_the_amount_of_the_event() {
    let card = compiled(
        "Enchantment",
        "{3}{W}",
        "Whenever you gain life, choose up to that many target creatures you control. Put a \
         +1/+1 counter on each of them.",
    );
    let found = predicates(&card);
    assert!(
        matches!(
            found.as_slice(),
            [TargetSpecPredicate::UpToCount {
                count: TargetSpecPredicateInput::EventAmount,
                ..
            }]
        ),
        "{found:?}"
    );
}

#[test]
fn a_divided_group_takes_its_printed_bounds() {
    for (type_line, text, bounds) in [
        (
            "Sorcery",
            "Node Probe deals 3 damage divided as you choose among one, two, or three targets.",
            (1, 3),
        ),
        (
            "Instant",
            "Node Probe deals 2 damage divided as you choose among one or two targets.\nDraw a card.",
            (1, 2),
        ),
    ] {
        let card = compiled(type_line, "{1}{U}{R}", text);
        let found = card
            .abilities
            .iter()
            .flat_map(|ability| &ability.spec.targets)
            .map(|target| (target.minimum, target.maximum))
            .collect::<Vec<_>>();
        assert_eq!(found, [bounds], "{text}");
    }
}
