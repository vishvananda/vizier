//! Effects a resolving spell or ability creates on the objects it names
//! (rules 608.2, 611.2 and 613).

use crate::gather::Gather as _;
use vizier_content_magic::{DefinitionCatalog, StaticOperation, decode_static_operation};

use super::CompilePath;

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

/// The contributions of every ability, in the order an effect creates them.
fn contributions(catalog: &DefinitionCatalog) -> Vec<StaticOperation> {
    catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| catalog.program(*program))
        .map(|program| decode_static_operation(program).expect("a supported contribution"))
        .gather()
}

/// The durations that the operations and their blocks state, in order.
fn stated_durations(operations: &[vizier_rules::Operation]) -> Vec<vizier_rules::DurationKind> {
    use vizier_rules::Operation;
    let mut found = Vec::new();
    for operation in operations {
        if let Operation::ConstDuration { value, .. } = operation {
            found.push(value.clone());
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. } = operation
        {
            found.extend(stated_durations(operations));
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            found.extend(stated_durations(then_operations));
            found.extend(stated_durations(else_operations));
        }
    }
    found
}

fn removes_abilities(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::RemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves: false
        }
    )
}

#[test]
fn ability_loss_precedes_a_grant_of_the_same_effect() {
    let found = contributions(&catalog(
        "Instant",
        "Until end of turn, target creature loses all abilities and gains flying.",
    ));
    let [loss, grant] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert!(removes_abilities(loss), "{loss:?}");
    assert!(
        matches!(grant, StaticOperation::GrantCapturedKeyword { .. }),
        "{grant:?}"
    );
}

#[test]
fn ability_loss_applies_to_one_target_and_to_a_group() {
    for text in [
        "Until end of turn, target creature loses all abilities and has base power and toughness 0/1.",
        "Creatures your opponents control lose all abilities until end of turn.",
    ] {
        let found = contributions(&catalog("Instant", text));
        assert!(found.iter().any(removes_abilities), "{text}: {found:?}");
    }
}

/// A creature type without "in addition" sets the card type, so an artifact
/// stops being one (rule 205.1a). A "[creature type] artifact creature"
/// keeps its prior types and replaces its creature types (rule 205.1b).
#[test]
fn a_set_creature_type_replaces_the_card_types_unless_the_pair_retains_them() {
    let modes = |text: &str| -> Vec<vizier_content_magic::CardTypeChangeMode> {
        contributions(&catalog("Instant", text))
            .into_iter()
            .filter_map(|operation| {
                if let StaticOperation::ChangeCapturedCardTypes {
                    type_change,
                    card_types,
                    ..
                } = operation
                    && card_types.iter().any(Option::is_some)
                {
                    Some(type_change)
                } else {
                    None
                }
            })
            .gather()
    };
    assert_eq!(
        modes(
            "Target artifact or creature loses all abilities and becomes a green Elk creature \
             with base power and toughness 3/3."
        ),
        [vizier_content_magic::CardTypeChangeMode::Replace]
    );
    assert_eq!(
        modes(
            "Until end of turn, target artifact or creature loses all abilities and becomes an \
             Elk artifact creature with base power and toughness 3/3."
        ),
        [vizier_content_magic::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes]
    );
}

/// The pair that a set of card types names (rule 205.1b).
#[test]
fn a_set_artifact_creature_pair_keeps_the_prior_types_unless_it_is_exact() {
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    use vizier_content_magic::CardTypeChangeMode as Mode;
    let types = vec![CardType::Artifact, CardType::Creature];
    let change = ir::Change::SetCardTypes(types.clone());
    for (exact, expected) in [(false, Mode::RetainExisting), (true, Mode::Replace)] {
        let (mask, mode) = super::characteristic_changes::set_card_types(
            &mut super::context::Lowering::default(),
            &change,
            &types,
            exact,
        )
        .expect("card types");
        assert_eq!(
            mask,
            crate::PermanentType::Artifact.runtime_bit()
                | crate::PermanentType::Creature.runtime_bit()
        );
        assert_eq!(mode, expected, "{exact}");
    }
}

/// A card type that no permanent type bit names has no engine operand.
#[test]
fn a_card_type_that_the_effect_cannot_set_still_refuses() {
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    let types = vec![CardType::Instant];
    let change = ir::Change::SetCardTypes(types.clone());
    assert!(
        super::characteristic_changes::set_card_types(
            &mut super::context::Lowering::default(),
            &change,
            &types,
            false,
        )
        .is_err()
    );
}

#[test]
fn a_group_block_prohibition_keeps_its_predicate_and_players() {
    for (text, players, operands) in [
        ("Creatures without flying can't block this turn.", 1, 0),
        (
            "Creatures your opponents control can't block this turn.",
            1,
            1,
        ),
        (
            "Creatures target player controls can't block this turn.",
            2,
            1,
        ),
    ] {
        let found = contributions(&catalog("Instant", text));
        assert!(
            matches!(found.as_slice(), [StaticOperation::RuleMatching {
                value_captures,
                operands: read,
                ..
            }] if value_captures.len() == players && read.len() == operands),
            "{text}: {found:?}"
        );
    }
}

#[test]
fn a_group_block_prohibition_has_its_own_creation() {
    let found = contributions(&catalog(
        "Instant",
        "All creatures gain menace until end of turn. Creatures can't block this turn.",
    ));
    assert!(
        matches!(
            found.as_slice(),
            [
                StaticOperation::GrantCapturedKeyword { .. },
                StaticOperation::RuleMatching { .. }
            ]
        ),
        "{found:?}"
    );
}

#[test]
fn a_group_block_prohibition_takes_another_duration() {
    assert!(!refused(
        "Instant",
        "Creatures can't block until your next turn."
    ));
}

#[test]
fn a_fixed_group_of_permanents_gains_an_activated_ability() {
    for text in [
        "Until end of turn, creatures you control gain \"{T}: This creature deals 1 damage to any target.\"",
        "Until end of turn, lands you control gain \"{T}: Add one mana of any color.\"",
        "Until end of turn, all creatures gain \"{T}: Tap target creature.\"",
    ] {
        let pack = catalog("Instant", text);
        assert!(
            contributions(&pack)
                .iter()
                .any(|operation| matches!(operation, StaticOperation::GrantAbility { .. })),
            "{text}"
        );
    }
}

#[test]
fn an_ability_for_a_card_outside_the_battlefield_still_refuses() {
    use vizier_content_magic::{GrantedCasting, ManaKind};

    let catalog = catalog(
        "Artifact",
        "{T}: Until end of turn, each creature card in your graveyard gains \"Escape—{3}{B}, Exile four other cards from your graveyard.\"",
    );
    let grant = GrantedCasting::FixedEscape {
        generic: 3,
        kind: ManaKind::Black,
        exile_count: 4,
    };
    let expected = grant.program();
    assert!(
        catalog
            .programs
            .iter()
            .any(|program| program.operations == expected.operations)
    );
    let cost = grant.fixed_cost_id(&catalog).expect("linked escape cost");
    assert_eq!(catalog.cost(cost), grant.fixed_cost().as_ref());

    // A second colored symbol cannot fit the fixed escape price.
    assert!(refused(
        "Artifact",
        "{T}: Until end of turn, each creature card in your graveyard gains \"Escape—{3}{B}{B}, Exile four other cards from your graveyard.\""
    ));
}

#[test]
fn one_chosen_color_serves_every_recipient_of_the_ordinary_creation() {
    for text in [
        "Choose a color. Creatures you control gain protection from the chosen color until end of turn.",
        "Target creature you control gains protection from the color of your choice until end of turn.\nDraw a card.",
    ] {
        let pack = catalog("Instant", text);
        assert!(
            contributions(&pack).iter().any(|operation| matches!(
                operation,
                StaticOperation::ProtectionFromCapturedColors { .. }
            )),
            "{text}"
        );
    }
}

#[test]
fn a_chosen_creature_type_selects_the_fixed_set() {
    let pack = catalog(
        "Instant",
        "Creatures of the creature type of your choice get +0/+4 until end of turn.",
    );
    assert!(
        pack.abilities
            .iter()
            .filter_map(|ability| ability.programs.resolution)
            .filter_map(|id| pack.program(id))
            .flat_map(|program| &program.operations)
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::Choose {
                    kind: vizier_rules::DecisionKind::CreatureType,
                    ..
                }
            ))
    );
}

/// An effect without a stated end lasts (rule 611.2a), over the creatures
/// that it found (rule 611.2c).
#[test]
fn a_chosen_color_protection_without_an_end_lasts() {
    let text = "Choose a color. Creatures you control gain protection from the chosen color.";
    let pack = catalog("Instant", text);
    assert!(
        contributions(&pack).iter().any(|operation| matches!(
            operation,
            StaticOperation::ProtectionFromCapturedColors { .. }
        )),
        "{text}"
    );
    // The creation of each creature's effect is in the loop over them.
    let durations: Vec<_> = pack
        .abilities
        .iter()
        .filter_map(|ability| ability.programs.resolution)
        .filter_map(|id| pack.program(id))
        .flat_map(|program| stated_durations(&program.operations))
        .gather();
    assert_eq!(durations, [vizier_rules::DurationKind::Permanent], "{text}");
    // A second quality beside the chosen color has no capture.
    assert!(refused(
        "Instant",
        "Choose a color. Creatures you control gain protection from the chosen color and from artifacts."
    ));
}
