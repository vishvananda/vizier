//! The equip mark, "attached to" in object descriptions and the rules of an
//! attached object.

use super::attachment::{equip_creature, equip_target};
use crate::gather::Gather as _;
use crate::{CardSource, CompiledAbility, CompiledCard};
use vizier_content_magic::AbilityTrait;
use vizier_rules::{ObjectPredicate, Operation};

fn equipment(text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "keywords": ["Equip"],
        "oracle_id": "00000000-0000-4000-8000-00000000f402",
        "name": "Attachment Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": "Artifact — Equipment",
        "oracle_text": text,
    }))
    .expect("card source")
}

fn compile(source: &CardSource) -> CompiledCard {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile_with_path(source, &ruleset);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    card.expect("node lowering")
}

fn activated(card: &CompiledCard) -> &CompiledAbility {
    card.abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .expect("activated ability")
}

fn marked(ability: &CompiledAbility) -> bool {
    ability
        .spec
        .activation
        .as_ref()
        .is_some_and(|activation| activation.equip)
}

/// The catalog marks every admitted equip ability from the declaration.
fn catalog_equip_count(card: CompiledCard) -> usize {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid catalog");
    catalog
        .abilities
        .iter()
        .filter(|ability| ability.traits.contains(&AbilityTrait::Equip))
        .count()
}

#[test]
fn a_non_mana_equip_cost_keeps_the_mark() {
    for text in [
        "Equipped creature gets +1/+1.\nEquip—Pay 3 life.",
        "Equipped creature gets +1/+1.\nEquip—Sacrifice a creature.",
        "Equipped creature gets +1/+1.\nEquip—Discard a card.",
    ] {
        let card = compile(&equipment(text));
        let equip = activated(&card);
        assert!(marked(equip), "{text}");
        assert!(!equip.spec.additional_costs.is_empty(), "{text}");
        assert_eq!(equip.spec.targets, vec![equip_target()], "{text}");
        assert_eq!(catalog_equip_count(card), 1, "{text}");
    }
}

#[test]
fn a_quality_narrows_the_announced_creature() {
    let card = compile(&equipment(
        "Equipped creature gets +1/+1.\nEquip legendary creature {3}\nEquip {7}",
    ));
    let targets: Vec<_> = card
        .abilities
        .iter()
        .filter(|ability| marked(ability))
        .map(|ability| ability.spec.targets.clone())
        .collect();
    assert_eq!(targets.len(), 2);
    assert_ne!(targets[0], vec![equip_target()]);
    assert_eq!(targets[1], vec![equip_target()]);
    assert_eq!(catalog_equip_count(card), 2);
}

/// Reconfigure attaches its source too, and is not an equip ability (rule
/// 702.151).
#[test]
fn reconfigure_carries_no_equip_mark() {
    let mut source = equipment("Equipped creature gets +1/+1.\nReconfigure {2}");
    source.type_line = Some("Artifact Creature — Equipment Lizard".into());
    source.keywords = vec!["Reconfigure".into()];
    source.power = Some("1".into());
    source.toughness = Some("1".into());
    let card = compile(&source);
    assert!(!card.abilities.iter().any(marked));
    assert_eq!(catalog_equip_count(card), 0);
}

fn announced(predicate: ObjectPredicate) -> crate::TargetSpec {
    crate::TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate: crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate,
            inputs: vec![crate::TargetSpecPredicateInput::Controller],
        },
        distinct: true,
        chooser: crate::TargetChooser::AbilityController,
    }
}

fn matching(target: crate::TargetSpec) -> ObjectPredicate {
    let crate::TargetSpecPredicate::ObjectMatching { predicate, .. } = target.predicate else {
        panic!("a matched target");
    };
    predicate
}

#[test]
fn an_equip_target_is_a_creature_its_controller_controls() {
    let creature = ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit());
    let yours = ObjectPredicate::ControlledBy(0);
    let plain = announced(ObjectPredicate::All(vec![creature.clone(), yours.clone()]));
    assert_eq!(equip_creature(&[plain]), Some(equip_target()));

    // A quality that names no card type still asks for a creature (702.6c).
    let token = ObjectPredicate::All(vec![ObjectPredicate::Token, yours.clone()]);
    let lowered = equip_creature(&[announced(token.clone())]).expect("token creature");
    assert_eq!(
        matching(lowered),
        ObjectPredicate::All(vec![creature.clone(), token])
    );

    // Near misses: another player's creature and "equip planeswalker".
    assert_eq!(equip_creature(&[announced(creature)]), None);
    let planeswalker = ObjectPredicate::CardTypes(crate::PermanentType::Planeswalker.runtime_bit());
    assert_eq!(
        equip_creature(&[announced(ObjectPredicate::All(vec![planeswalker, yours]))]),
        None
    );
}

fn printed(type_line: &str, keywords: &[&str], text: &str) -> CardSource {
    let mut source = equipment(text);
    source.type_line = Some(type_line.into());
    source.keywords = keywords.iter().map(|word| (*word).into()).collect();
    if type_line.contains("Creature") {
        source.power = Some("1".into());
        source.toughness = Some("1".into());
    }
    source
}

/// The description passes the codec and the validation of a loaded pack.
fn assert_pack_round_trips(source: &CardSource) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = serde_json::to_string(source).expect("source");
    let card = crate::compile_json_line(&source, &ruleset).expect("compiled");
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("encode");
    let loaded = crate::load_cardpack(&bytes).expect("decode");
    assert_eq!(crate::encode_cardpack(&loaded).expect("reencode"), bytes);
}

fn refused(source: &CardSource) -> bool {
    let audits = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .audit_nodes(source)
        .expect("audit");
    audits.iter().any(|audit| !audit.refusals.is_empty())
}

#[test]
fn attached_objects_are_one_predicate_atom() {
    for source in [
        printed(
            "Creature — Human Wizard",
            &[],
            "This creature gets +2/+2 for each Aura attached to it.",
        ),
        printed(
            "Artifact — Equipment",
            &["Equip"],
            "Equipped creature gets +1/+0 for each Equipment attached to it.\nEquip {2}",
        ),
        printed(
            "Instant",
            &[],
            "Destroy target creature and all Equipment attached to that creature.",
        ),
        printed(
            "Sorcery",
            &[],
            "Destroy all creatures and all permanents attached to creatures.",
        ),
    ] {
        assert_pack_round_trips(&source);
    }
}

/// A trigger counts what was attached to a host that left (rule 603.10a). No
/// part finds those objects again after the host moved (rule 608.2h).
#[test]
fn only_a_count_reads_the_attachments_of_a_departed_host() {
    let counted = printed(
        "Creature — Human Warrior",
        &[],
        "Whenever this creature attacks, draw a card for each Equipment attached to it.",
    );
    assert!(!refused(&counted), "{:?}", counted.oracle_text);
    let destroyed = printed(
        "Instant",
        &[],
        "Exile target creature. Destroy all Equipment attached to that creature.",
    );
    assert!(refused(&destroyed), "{:?}", destroyed.oracle_text);
}

/// Equipment attached to each affected creature lowers through
/// `CharacteristicCount::AttachedEquipment`; filtered attachment counts on
/// each affected creature still refuse.
#[test]
fn attachments_of_each_affected_creature_are_refused() {
    assert!(!refused(&printed(
        "Legendary Creature — Dwarf Warrior",
        &[],
        "Each creature you control gets +2/+0 for each Equipment attached to it.",
    )));
    assert!(refused(&printed(
        "Legendary Creature — Dwarf Warrior",
        &[],
        "Each creature you control gets +2/+0 for each white Equipment attached to it.",
    )));
}

/// The restriction and contribution operations of each ability after the
/// enchant or equip ability.
fn attached_contributions(source: &CardSource) -> Vec<Vec<Operation>> {
    compile(source)
        .abilities
        .iter()
        .filter(|ability| ability.spec.kind == crate::AbilityKind::Static)
        .map(|ability| {
            ability
                .program
                .operations
                .iter()
                .filter(|operation| {
                    matches!(
                        operation,
                        Operation::EmitRestriction { .. }
                            | Operation::EmitContribution { .. }
                            | Operation::EmitProhibition { .. }
                    )
                })
                .cloned()
                .collect()
        })
        .collect()
}

#[test]
fn each_attached_change_is_the_contribution_it_has_alone() {
    let aura = |text: &str| printed("Enchantment — Aura", &["Enchant"], text);
    for (together, alone) in [
        (
            "gets +2/+2 and can't attack.",
            ["gets +2/+2.", "can't attack."],
        ),
        (
            "has hexproof and can't be blocked by more than one creature.",
            [
                "has hexproof.",
                "can't be blocked by more than one creature.",
            ],
        ),
        (
            "gets +2/+0 and can't be blocked by creatures with flying.",
            ["gets +2/+0.", "can't be blocked by creatures with flying."],
        ),
        (
            "gets +3/+3 and can't be blocked by creatures with power 3 or less.",
            [
                "gets +3/+3.",
                "can't be blocked by creatures with power 3 or less.",
            ],
        ),
        (
            "gets +3/+2 and can't attack alone.",
            ["gets +3/+2.", "can't attack alone."],
        ),
        (
            "gets +2/+0 and can block an additional creature each combat.",
            [
                "gets +2/+0.",
                "can block an additional creature each combat.",
            ],
        ),
    ] {
        let text = format!("Enchant creature\nEnchanted creature {together}");
        let joined = attached_contributions(&aura(&text));
        let separate: Vec<_> = alone
            .iter()
            .flat_map(|change| {
                let text = format!("Enchant creature\nEnchanted creature {change}");
                attached_contributions(&aura(&text))
            })
            .gather();
        assert_eq!(joined.len(), 2, "{together}");
        assert_eq!(joined, separate, "{together}");
        assert_pack_round_trips(&aura(&text));
    }
}

#[test]
fn an_attached_rule_without_a_contribution_is_refused() {
    let text = "Enchant creature\nEnchanted creature gets +2/+0 and can't be blocked by Walls.";
    assert!(
        refused(&printed("Enchantment — Aura", &["Enchant"], text)),
        "{text}"
    );
}

/// Rule 509.1b: the attached creature holds "can block only creatures with
/// flying" as an ability that the Aura grants, beside the pump.
#[test]
fn a_block_limit_beside_an_attached_pump_is_granted_to_the_host() {
    let source = printed(
        "Enchantment — Aura",
        &["Enchant"],
        "Enchant creature\nEnchanted creature gets +1/+1 and can block only creatures with flying.",
    );
    let card = compile(&source);
    let programs: Vec<_> = card
        .abilities
        .iter()
        .filter(|ability| ability.spec.kind == crate::AbilityKind::Static)
        .map(|ability| &ability.program)
        .gather();
    assert_eq!(programs.len(), 3, "{programs:?}");
    assert_eq!(
        programs
            .iter()
            .filter(|program| matches!(
                program.operations.as_slice(),
                [
                    Operation::ConstInt { value: 1, .. },
                    Operation::ConstInt { value: 1, .. },
                    Operation::EmitContribution {
                        kind: vizier_rules::ContributionKind::ModifyPowerToughness,
                        ..
                    },
                    Operation::Return,
                ]
            ))
            .count(),
        1,
        "{programs:?}"
    );
    assert_eq!(
        programs
            .iter()
            .filter(|program| matches!(
                program.operations.as_slice(),
                [
                    Operation::EmitRestriction {
                        kind: vizier_rules::RestrictionKind::CanBlockOnlyFlying,
                        ..
                    },
                    Operation::Return,
                ]
            ))
            .count(),
        1,
        "{programs:?}"
    );
    assert_eq!(
        programs
            .iter()
            .filter(|program| matches!(
                vizier_content_magic::decode_static_operation(program),
                Ok(vizier_content_magic::StaticOperation::GrantAbility { .. })
            ))
            .count(),
        1,
        "{programs:?}"
    );
    assert_pack_round_trips(&source);
}
