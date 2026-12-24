//! Type-layer and color changes. A static ability and a resolving effect read
//! a change from the same owner.

use crate::gather::Gather as _;
use vizier_content_magic::{
    CardTypeChangeMode as Mode, StaticOperation, decode_static_operation, decode_static_operations,
};

use super::group::PartRole;
use super::tests::audit;
use super::{CompilePath, NodeAbility};
use vizier_rules::{ContributionKind, Operation, ProposalKind};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let mut source = super::tests::probe_source(type_line, text);
    if text.starts_with("Enchant ") {
        source.keywords = vec!["Enchant".to_owned()];
    }
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// The type-layer modes of a card, from its static and its resolving programs,
/// after the whole card passes catalog validation.
fn modes(type_line: &str, text: &str) -> Vec<Mode> {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let mut modes = Vec::new();
    for ability in &card.abilities {
        for program in &ability.continuous_programs {
            if let Ok(StaticOperation::ChangeCapturedCardTypes { type_change, .. }) =
                decode_static_operation(program)
            {
                modes.push(type_change);
            }
        }
        for operation in decode_static_operations(&ability.program)
            .into_iter()
            .flatten()
        {
            if let StaticOperation::ChangeSelectedCardTypes { type_change, .. } = operation {
                modes.push(type_change);
            }
        }
    }
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    modes
}

#[test]
fn every_creature_type_reads_alike_when_printed_and_when_resolving() {
    for (type_line, text) in [
        (
            "Enchantment — Aura",
            "Enchant creature\nEnchanted creature gets +2/+2, has reach, and is every creature type.",
        ),
        (
            "Instant",
            "Up to two target creatures each get +2/+0 and gain all creature types until end of turn.",
        ),
    ] {
        assert_eq!(
            modes(type_line, text),
            [Mode::AllCreatureSubtypes],
            "{text}"
        );
    }
}

#[test]
fn every_basic_land_type_is_five_additions() {
    for (type_line, text) in [
        (
            "Enchantment — Aura",
            "Enchant land\nEnchanted land is every basic land type in addition to its other types.",
        ),
        (
            "Instant",
            "Lands you control gain all basic land types until end of turn.",
        ),
    ] {
        assert_eq!(
            modes(type_line, text),
            std::iter::repeat_n(Mode::RetainExisting, 5).gather::<Vec<_>>(),
            "{text}"
        );
    }
}

#[test]
fn a_supertype_change_needs_no_other_change() {
    for text in [
        "Enchant creature\nEnchanted creature is legendary, gets +1/+1, and has flying, vigilance, and lifelink.",
        "All nonland permanents are legendary.",
    ] {
        let type_line = if text.starts_with("Enchant ") {
            "Enchantment — Aura"
        } else {
            "Enchantment"
        };
        assert!(modes(type_line, text).is_empty(), "{text}");
    }
}

#[test]
fn a_removed_card_type_and_an_added_color_resolve() {
    assert_eq!(
        modes(
            "Creature",
            "{U}: Until end of turn, target artifact creature becomes blue and isn't an artifact."
        ),
        [Mode::RemoveCardTypes]
    );
    for text in [
        "{U}: Target permanent becomes blue in addition to its other colors until end of turn.",
        "{U}: Target Forest becomes a 4/5 green Treefolk creature until end of turn. It's still a land.",
    ] {
        compile("Creature", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// Rules 604.3 and 613.4: a characteristic-defining ability states its
/// types in every zone, so it is no change of one permanent.
#[test]
fn every_creature_type_of_the_card_itself_is_a_defining_ability() {
    let card = compile(
        "Creature — Illusion",
        "Node Probe is every creature type (even if this card isn't on the battlefield).",
    )
    .unwrap();
    assert_eq!(card.abilities.len(), 1);
    assert!(
        matches!(
            vizier_content_magic::decode_static_operation(&card.abilities[0].program),
            Ok(
                vizier_content_magic::StaticOperation::DefineCharacteristics {
                    colors: 0,
                    choice: Some(vizier_content_magic::DefinedChoice::EveryCreatureType),
                    subtypes: [None, None, None, None],
                }
            )
        ),
        "{:?}",
        card.abilities[0].program
    );
}

#[test]
fn changes_that_no_engine_part_holds_refuse() {
    for (type_line, text) in [
        // Wall is the only creature type that the options can leave out.
        (
            "Enchantment",
            "{1}: Choose a creature type other than Goblin. Target creature becomes that type until end of turn.",
        ),
        // No effect adds a chosen type to the other types.
        (
            "Creature — Bird",
            "{T}: Choose a creature type. Target creature becomes that type in addition to its other types until end of turn.",
        ),
        // A cost change holds one constant amount.
        (
            "Enchantment",
            "Each artifact spell costs {1} more to cast for each artifact its controller controls.",
        ),
    ] {
        assert!(compile(type_line, text).is_err(), "{text}");
    }
}

#[test]
fn any_player_reference_can_be_the_new_controller() {
    for (type_line, text) in [
        (
            "Creature — Ogre",
            "Whenever a player casts an artifact spell, that player gains control of this creature.",
        ),
        (
            "Creature — Human Rogue",
            "{T}: Destroy target artifact or creature. That permanent's controller gains control of this creature.",
        ),
        (
            "Creature — Dinosaur",
            "Whenever a source deals damage to this creature, that source's controller gains control of this creature.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

#[test]
fn a_cost_change_of_named_spells_has_the_player_rule_owner() {
    for text in [
        "Red creature spells and green creature spells cost {1} more to cast.",
        "Green enchantment spells and white enchantment spells cost {2} more to cast.",
    ] {
        compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

#[test]
fn a_static_ability_sets_one_side_of_a_base_value() {
    for (text, toughness) in [
        ("Creatures your opponents control have base toughness 1.", 1),
        ("Creatures you control have base toughness 4.", 4),
    ] {
        let card = compile("Creature — Elemental Bird", text)
            .unwrap_or_else(|error| panic!("{text}: {error}"));
        let operations = card
            .abilities
            .iter()
            .flat_map(|ability| decode_static_operations(&ability.program).unwrap_or_default())
            .gather::<Vec<_>>();
        assert_eq!(
            operations,
            [StaticOperation::SetConstantBaseToughness { toughness }]
        );
    }
}

#[test]
fn a_static_ability_adds_the_type_chosen_for_its_source() {
    for (type_line, text, land) in [
        (
            "Enchantment",
            "As this enchantment enters, choose a creature type.\nEach creature you control is the chosen type in addition to its other types.",
            false,
        ),
        (
            "Creature — Vedalken Wizard",
            "As this creature enters, choose a basic land type.\nLands you control are the chosen type in addition to their other types.",
            true,
        ),
    ] {
        let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let added = card
            .abilities
            .iter()
            .flat_map(|ability| decode_static_operations(&ability.program).unwrap_or_default())
            .any(|operation| {
                operation
                    == StaticOperation::ChangeToSourceChosenSubtype {
                        land,
                        type_change: Mode::RetainExisting,
                    }
            });
        assert!(added, "{text}");
    }
}

#[test]
fn each_player_takes_control_of_what_they_own() {
    for (type_line, text) in [
        (
            "Land",
            "{T}: Each player gains control of all creatures they own.",
        ),
        (
            "Creature — Dinosaur",
            "At the beginning of each end step, each player gains control of all nontoken permanents they own.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

#[test]
fn an_unread_defining_value_is_not_named_as_a_static_base_value() {
    let source = super::tests::probe_source(
        "Creature — Beast",
        "Node Probe's power and toughness are each equal to the total power of other creatures you control.",
    );
    let refusals = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source)
        .expect("readable faces");
    let text = format!("{refusals:?}");
    assert!(
        text.contains("a static value cannot read this while layers apply"),
        "{text}"
    );
    assert!(
        !text.contains("base value that a static ability computes"),
        "{text}"
    );
}

#[test]
fn a_token_that_the_program_created_takes_a_granted_trigger() {
    let audits = audit(
        "Creature — Human Warrior",
        "{R}, {T}, Discard a card: Create a token that's a copy of another target creature you control. It gains haste and \"When this token dies, draw a card.\" Sacrifice it at the beginning of the next end step. Activate only as a sorcery.",
    );
    let [ability] = audits.as_slice() else {
        panic!("one ability: {audits:?}");
    };
    assert!(ability.refusals.is_empty(), "{audits:?}");
    let Some(NodeAbility::Activated(node)) = &ability.lowered else {
        panic!("an activated ability: {audits:?}");
    };
    assert_eq!(node.body.tokens.len(), 1);
    assert!(node.body.tokens[0].copy_target);
    assert!(
        node.body
            .continuous
            .iter()
            .flat_map(|program| &program.operations)
            .any(|operation| matches!(
                operation,
                Operation::EmitContribution {
                    kind: ContributionKind::GrantKeyword,
                    ..
                }
            )),
        "haste: {audits:?}"
    );
    let [granted] = node.body.continuous_grants.as_slice() else {
        panic!("a granted trigger");
    };
    assert_eq!(granted.role, PartRole::ContinuousGrantCompanion);
    let NodeAbility::Triggered(trigger) = &granted.ability else {
        panic!("a granted trigger: {:?}", granted.ability);
    };
    assert!(trigger.body.program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )
    }));
}

#[test]
fn an_attached_permanent_takes_any_one_artifact_subtype() {
    let program = |subtype: &str| {
        let text = format!(
            "Flash\nEnchant creature or {subtype}\nEnchanted permanent is a colorless {subtype} artifact with \"{{2}}, {{T}}, Sacrifice this artifact: You gain 3 life\" and loses all other card types and abilities."
        );
        let audits = audit("Enchantment — Aura", &text);
        assert!(
            audits
                .iter()
                .all(|ability| ability.lowered.is_some() && ability.refusals.is_empty()),
            "{audits:?}"
        );
        let Some(NodeAbility::Static(node)) = audits.last().and_then(|a| a.lowered.as_ref()) else {
            panic!("a static ability: {audits:?}");
        };
        assert!(node.grant.is_some(), "{audits:?}");
        for expected in [
            ContributionKind::RemoveAllAbilities,
            ContributionKind::ChangeCardTypes,
        ] {
            assert!(
                node.program.operations.iter().any(|operation| matches!(
                    operation,
                    Operation::EmitContribution { kind, .. } if *kind == expected
                )),
                "{expected:?}: {audits:?}"
            );
        }
        node.program.clone()
    };
    // The subtype is an operand of the replacement.
    assert_ne!(program("Food"), program("Clue"));
}

#[test]
fn abilities_gained_from_other_permanents_lower() {
    for text in [
        "Creatures your opponents control can't attack you.\nNode Probe has all activated abilities of creatures your opponents control. You may spend mana as though it were mana of any color to activate those abilities.",
        "Node Probe has all activated abilities of lands your opponents control except mana abilities.",
    ] {
        let source = super::tests::probe_source("Creature — Beast", text);
        let audits = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .audit_nodes(&source)
            .expect("readable faces");
        assert!(
            audits.iter().all(super::AbilityAudit::admitted),
            "{audits:?}"
        );
    }
}

#[test]
fn a_cost_of_the_next_spell_that_no_spell_change_holds_refuses() {
    let source = super::tests::probe_source(
        "Enchantment \u{2014} Saga",
        "I \u{2014} The next creature spell you cast this turn can be cast without paying its mana cost.",
    );
    let refusals = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source)
        .expect("readable faces");
    let refusals = format!("{refusals:?}");
    assert!(
        refusals.contains("alternative cost of the next spell"),
        "{refusals}"
    );
}

#[test]
fn a_chosen_type_and_a_chosen_player_are_read() {
    for (type_line, text) in [
        // Rule 613.1d: a static ability changes a card in a graveyard too.
        (
            "Artifact",
            "As this artifact enters, choose a creature type.\nEach creature card in your graveyard has the chosen creature type in addition to its other types.",
        ),
        // The resolution asks for the player who gains control.
        (
            "Creature — Human Rogue",
            "{2}{W}: Choose another player. That player gains control of target Treasure you control.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}
