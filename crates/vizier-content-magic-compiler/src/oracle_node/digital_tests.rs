//! The instructions of digital cards: perpetual changes and conjure.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, ConjureZone, Operation, ProgramKind};

use super::NodeAbility;
use super::bindings::{Resolution, Scope};
use super::context::Lowering;
use super::group::PartRole;
use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

/// The digital actions of an accepted spell, in order.
fn actions(text: &str) -> Vec<ActionKind> {
    actions_of("Sorcery", text)
}

/// The digital actions of an accepted spell or triggered ability, in order.
fn actions_of(type_line: &str, text: &str) -> Vec<ActionKind> {
    assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    let program = match audit(type_line, text)
        .into_iter()
        .find_map(|row| row.lowered)
    {
        Some(NodeAbility::Spell(body)) => body.program,
        Some(NodeAbility::Triggered(triggered)) => triggered.body.program,
        other => panic!("{text}: {other:?}"),
    };
    digital_actions(&program.operations)
}

fn digital_actions(operations: &[Operation]) -> Vec<ActionKind> {
    operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction { kind, .. } = operation
                && matches!(
                    kind,
                    ActionKind::PerpetualPowerToughness
                        | ActionKind::PerpetualKeyword
                        | ActionKind::PerpetualCost
                        | ActionKind::PerpetualAnyMana
                        | ActionKind::PerpetualCharacteristic
                        | ActionKind::PerpetualSubtype
                        | ActionKind::PerpetualAbility
                        | ActionKind::ConjureCards
                        | ActionKind::ConjureDuplicate
                        | ActionKind::ShuffleLibrary
                )
            {
                Some(*kind)
            } else {
                None
            }
        })
        .collect()
}

/// Whether a refusal of this text names the gap.
fn refused_for(type_line: &str, text: &str, gap: &str) -> bool {
    refusals(type_line, text)
        .iter()
        .any(|refusal| refusal.contains(gap))
}

#[test]
fn perpetual_power_and_toughness_act_on_one_object_and_on_a_set() {
    for text in [
        "Creature cards in your hand perpetually get +1/+1.",
        "Target creature an opponent controls perpetually gets -0/-3.",
    ] {
        assert_eq!(
            actions(text),
            [ActionKind::PerpetualPowerToughness],
            "{text}"
        );
    }
}

#[test]
fn a_perpetual_keyword_and_a_cost_change_of_the_card_itself_lower() {
    assert_eq!(
        actions("Target creature you control perpetually gains flying."),
        [ActionKind::PerpetualKeyword]
    );
    assert_eq!(
        actions_of(
            "Creature \u{2014} Plant Druid",
            "At the beginning of your end step, nonland cards in your hand perpetually gain \"This spell costs {1} less to cast.\""
        ),
        [ActionKind::PerpetualCost]
    );
    // The change follows the returned card into the hand.
    assert_eq!(
        actions_of(
            "Creature \u{2014} Human Rogue",
            "When this creature enters, return target nonland permanent an opponent controls to its owner's hand. It perpetually gains \"This spell costs {2} more to cast.\""
        ),
        [ActionKind::PerpetualCost]
    );
}

#[test]
fn a_card_can_perpetually_be_paid_for_with_any_mana() {
    // "Prismatic" is the printed name of this casting rule. The card takes
    // it also when it has left the zone in which it was chosen.
    for text in [
        "Exile target creature. It perpetually gains prismatic.",
        "Target creature card in your graveyard perpetually gains prismatic.",
    ] {
        assert_eq!(actions(text), [ActionKind::PerpetualAnyMana], "{text}");
    }
}

#[test]
fn base_values_types_colors_and_a_loss_of_abilities_lower() {
    use ActionKind::PerpetualCharacteristic as Characteristic;
    for (text, expected) in [
        (
            "Target tapped creature perpetually loses all abilities.",
            &[Characteristic][..],
        ),
        (
            "Target creature's base power perpetually becomes 0.",
            &[Characteristic][..],
        ),
        (
            "Target creature perpetually has base power and toughness 4/4.",
            &[Characteristic, Characteristic][..],
        ),
        (
            "Target creature card in your graveyard perpetually becomes an artifact. You may cast that card this turn.",
            &[Characteristic][..],
        ),
        (
            "Target creature perpetually becomes a Goat in addition to its other types.",
            &[ActionKind::PerpetualSubtype][..],
        ),
    ] {
        assert_eq!(actions(text), expected, "{text}");
    }
}

#[test]
fn a_quoted_ability_is_a_companion_that_the_card_gains() {
    for text in [
        "Target creature you control perpetually gains \"When this creature dies, draw a card.\"",
        "Target creature you control perpetually gains \"{T}: Draw a card.\"",
        "Creature cards in your hand perpetually gain \"This creature can't block.\"",
    ] {
        assert_eq!(actions(text), [ActionKind::PerpetualAbility], "{text}");
        let lowered = audit("Sorcery", text)
            .into_iter()
            .find_map(|row| row.lowered);
        let Some(NodeAbility::Spell(body)) = lowered else {
            panic!("{text}: {lowered:?}");
        };
        let [companion] = body.continuous_grants.as_slice() else {
            panic!("{text}: companion definition");
        };
        assert_eq!(companion.role, PartRole::ContinuousGrantCompanion, "{text}");
    }
}

#[test]
fn other_perpetual_changes_still_refuse() {
    for text in [
        "Target creature perpetually loses flying.",
    ] {
        assert!(!refusals("Sorcery", text).is_empty(), "{text}");
    }
}

#[test]
fn a_named_card_is_conjured_into_a_hand_or_a_graveyard() {
    for text in [
        "Conjure two cards named Forest into your hand.",
        "Conjure a card named Reassembling Skeleton into your graveyard.",
    ] {
        assert_eq!(actions(text), [ActionKind::ConjureCards], "{text}");
    }
}

#[test]
fn a_conjure_into_the_library_is_on_top_or_shuffled_in() {
    // No printed text conjures on top with no later instruction, so the
    // instruction is built here.
    let operation = ir::Operation::Conjure {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        card: ir::ConjuredCard::Named("Forest".to_owned()),
        count: ir::Expr::Constant(2),
        owner: None,
        destination: ir::ConjureDestination::Library {
            position: ir::ConjurePosition::Top,
            arrival: ir::CardArrival {
                counters: Vec::new(),
                states: Vec::new(),
            },
        },
    };
    let mut scope = Scope {
        resolution: Resolution::Spell,
        ..Scope::default()
    };
    super::keyword_action::conjure_cards(&mut Lowering::default(), &mut scope, &operation)
        .expect("a conjure on top");
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    assert_eq!(
        digital_actions(&program.operations),
        [ActionKind::ConjureCards]
    );
    assert!(program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ConstInt { value, .. } if *value == ConjureZone::LibraryTop.tag()
        )
    }));
    assert_eq!(
        actions("Conjure two cards named Forest into your library, then shuffle."),
        [ActionKind::ConjureCards, ActionKind::ShuffleLibrary]
    );
}

#[test]
fn a_duplicate_is_of_a_card_in_a_graveyard() {
    assert_eq!(
        actions_of(
            "Creature \u{2014} Insect Horror",
            "At the beginning of combat on your turn, choose target creature card in your graveyard. Conjure a duplicate of it into your graveyard."
        ),
        [ActionKind::ConjureDuplicate]
    );
    // A creature on the battlefield can be a token, which is no card.
    assert!(refused_for(
        "Sorcery",
        "Conjure a duplicate of target creature into your hand.",
        "need not be a card"
    ));
}

#[test]
fn a_named_card_is_conjured_onto_the_battlefield() {
    assert_eq!(
        actions("Conjure a card named Forest onto the battlefield."),
        [ActionKind::ConjureCards]
    );
}

#[test]
fn a_conjure_at_an_unknown_place_refuses() {
    for (type_line, text) in [
        (
            "Creature \u{2014} Kavu",
            "When this creature enters, conjure a card named Flametongue Kavu into the top eight cards of your library at random. It perpetually gains \"You may pay {0} rather than pay this spell's mana cost.\"",
        ),
        (
            "Creature \u{2014} Djinn",
            "When you discard this card, conjure a card named Forest into your library seventh from the top.",
        ),
    ] {
        assert!(
            refused_for(type_line, text, "counted library position"),
            "{text}"
        );
    }
}

#[test]
fn double_team_is_an_attack_trigger_that_conjures_a_duplicate() {
    assert_eq!(
        refusals("Creature — Soldier", "Double team"),
        Vec::<String>::new()
    );
    let body = match audit("Creature — Soldier", "Double team")
        .into_iter()
        .find_map(|row| row.lowered)
    {
        Some(NodeAbility::Group(group)) => group,
        other => panic!("{other:?}"),
    };
    let [part] = body.parts.as_slice() else {
        panic!("{body:?}");
    };
    let NodeAbility::Triggered(triggered) = &part.ability else {
        panic!("{body:?}");
    };
    assert!(vizier_content_magic::named_conjure::applies(
        &triggered.body.program.operations,
        ActionKind::DoubleTeam,
    ));
}

#[test]
fn a_conjure_after_combat_damage_captures_the_controller() {
    // The damage event supplies the damaged player, who must not own the card.
    let text = "Whenever this creature deals combat damage to a player, conjure a card named Forest into your hand.";
    assert_eq!(
        refusals("Creature — Rogue", text),
        Vec::<String>::new(),
        "{text}"
    );
    let body = match audit("Creature — Rogue", text)
        .into_iter()
        .find_map(|row| row.lowered)
    {
        Some(NodeAbility::Triggered(triggered)) => triggered.body,
        other => panic!("{other:?}"),
    };
    assert!(
        body.program
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::ControllerAtCreation),
        "{:?}",
        body.program.captures
    );
}

#[test]
fn a_seek_is_a_chance_selection_without_a_shuffle() {
    let text = "Seek a creature card.";
    assert_eq!(refusals("Sorcery", text), Vec::<String>::new(), "{text}");
    let program = match audit("Sorcery", text)
        .into_iter()
        .find_map(|row| row.lowered)
    {
        Some(NodeAbility::Spell(body)) => body.program,
        other => panic!("{other:?}"),
    };
    let applies =
        |action| vizier_content_magic::named_conjure::applies(&program.operations, action);
    assert!(applies(ActionKind::ObjectSelection), "{program:?}");
    assert!(!applies(ActionKind::ShuffleLibrary), "{program:?}");
    assert!(refused_for(
        "Sorcery",
        "If you have no land cards in your hand, seek a land card and a nonland card. Otherwise, seek two nonland cards.",
        "never draws a card twice"
    ));
}
