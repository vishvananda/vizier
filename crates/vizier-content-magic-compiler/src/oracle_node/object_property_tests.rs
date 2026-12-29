//! The value of one characteristic of one object (rules 105.2, 202.3, 608.2h
//! and 701.10).

use crate::gather::Gather as _;
use vizier_content_magic::{DefinitionCatalog, StaticObjectRelation};
use vizier_rules::{ObjectNumber, Operation, QueryKind};

use super::CompilePath;
use super::context::NodeCapability;

fn catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

/// Every operation of every program, in the order of the program text.
fn operations(type_line: &str, text: &str) -> Vec<Operation> {
    fn visit(operations: &[Operation], out: &mut Vec<Operation>) {
        for operation in operations {
            out.push(operation.clone());
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                visit(then_operations, out);
                visit(else_operations, out);
            }
            if let Operation::ForEach { operations, .. } = operation {
                visit(operations, out);
            }
        }
    }
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let mut out = Vec::new();
    for ability in &card.abilities {
        visit(&ability.program.operations, &mut out);
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    out
}

fn reads(operations: &[Operation], wanted: QueryKind) -> bool {
    operations
        .iter()
        .any(|operation| matches!(operation, Operation::Query { kind, .. } if *kind == wanted))
}

fn aggregates(operations: &[Operation], wanted: ObjectNumber) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::AggregateObjects { measure, maximum: 1, .. }
                if *measure == vizier_rules::ObjectMeasure::Number(wanted)
        )
    })
}

fn clamps(operations: &[Operation]) -> bool {
    operations
        .iter()
        .any(|operation| matches!(operation, Operation::CheckedSubtractFloorZero { .. }))
}

fn refused(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = super::tests::audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| {
                refusal.form == "Expr::ObjectProperty" && refusal.capability == capability
            }),
        "{text}: {audits:?}"
    );
}

#[test]
fn a_tapped_cost_object_supplies_its_power_and_a_negative_power_adds_nothing() {
    let ops = operations(
        "Artifact Creature — Juggernaut",
        "Tap an untapped creature you control: This creature gets +X/+0 until end of turn, where X is the power of the creature tapped this way.",
    );
    assert!(reads(&ops, QueryKind::ObjectPower), "{ops:?}");
    assert!(clamps(&ops), "{ops:?}");
}

#[test]
fn a_discarded_cost_card_supplies_its_mana_value() {
    let ops = operations(
        "Creature",
        "{1}{B}, Discard a creature card: This creature gets +X/+X until end of turn, where X is the discarded card's mana value.",
    );
    assert!(reads(&ops, QueryKind::ObjectManaValue), "{ops:?}");
}

#[test]
fn a_card_exiled_to_pay_a_cost_supplies_its_power() {
    for (type_line, text) in [
        (
            "Creature",
            "{3}{C}, Exile a creature card from your graveyard: Target opponent loses life equal to the exiled card's power.",
        ),
        (
            "Instant",
            "As an additional cost to cast this spell, exile a creature card from your graveyard.\nNode Probe deals damage equal to the exiled card's power to target creature.",
        ),
    ] {
        let ops = operations(type_line, text);
        assert!(reads(&ops, QueryKind::ObjectPower), "{text}: {ops:?}");
    }
}

#[test]
fn the_colors_of_a_cast_spell_or_a_target_are_one_object_aggregate() {
    for (type_line, text, announced) in [
        (
            "Enchantment",
            "Whenever you cast a multicolored spell, this enchantment deals X damage to any target, where X is the number of colors that spell is.",
            false,
        ),
        (
            "Creature",
            "Whenever you cast a spell, put a +1/+1 counter on this creature for each of that spell's colors.",
            false,
        ),
        (
            "Instant",
            "Target creature gets +2/+2 until end of turn for each of its colors.",
            true,
        ),
    ] {
        let ops = operations(type_line, text);
        assert!(
            aggregates(&ops, ObjectNumber::ColorCount),
            "{text}: {ops:?}"
        );
        assert_eq!(
            reads(&ops, QueryKind::TargetObject),
            announced,
            "{text}: {ops:?}"
        );
    }
}

#[test]
fn a_destroyed_target_supplies_its_colors_from_before_it_left() {
    let ops = operations(
        "Instant",
        "Destroy target creature or planeswalker. You gain 1 life for each of its colors.",
    );
    let read = ops
        .iter()
        .position(|operation| matches!(operation, Operation::AggregateObjects { .. }))
        .expect("a color count");
    let effect = ops
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent { .. }
                    | Operation::ProposeEventWithResult { .. }
                    | Operation::ApplyAction { .. }
                    | Operation::NativeCall { .. }
            )
        })
        .expect("a destruction");
    assert!(read < effect, "{ops:?}");
}

#[test]
fn an_attached_creature_supplies_the_static_value_that_only_it_takes() {
    for (type_line, text, number) in [
        (
            "Enchantment — Aura",
            "Enchant creature\nEnchanted creature gets +1/+1 for each of its colors.",
            ObjectNumber::ColorCount,
        ),
        (
            "Artifact — Equipment",
            "Equipped creature gets +1/+0 for each of its colors.\nEquip {1}",
            ObjectNumber::ColorCount,
        ),
        (
            "Artifact — Equipment",
            "Equipped creature gets +X/+X, where X is its mana value.\nEquip {4}",
            ObjectNumber::ManaValue,
        ),
    ] {
        let catalog = catalog(type_line, text);
        let contribution = catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .find(|contribution| contribution.value.is_some())
            .expect("a counted value");
        assert_eq!(
            contribution.selector.object_relation,
            StaticObjectRelation::AttachedToSource,
            "{text}"
        );
        let value = contribution.value.expect("a counted value");
        let program = catalog.program(value.program).unwrap();
        assert!(vizier_content_magic::guards_static_ability(program));
        assert!(reads(&program.operations, QueryKind::AttachedObject));
        assert!(aggregates(&program.operations, number), "{text}");
    }
}

#[test]
fn doubling_reads_the_one_affected_creature() {
    for (text, read) in [
        (
            "Whenever equipped creature attacks, double its power until end of turn.\nEquip {1}{R}",
            QueryKind::ObjectPower,
        ),
        (
            "{3}, Sacrifice another artifact: Double equipped creature's power until end of turn.\nEquip {1}",
            QueryKind::TargetPower,
        ),
    ] {
        let ops = operations("Artifact — Equipment", text);
        assert!(reads(&ops, read), "{text}: {ops:?}");
        // A negative power stays negative when it is doubled (rule 701.10c).
        assert!(!clamps(&ops), "{text}: {ops:?}");
    }
}

#[test]
fn operands_without_a_bound_object_are_refused_by_name() {
    refused(
        "Artifact",
        "{T}, Sacrifice this artifact: Draw X cards, where X is half this artifact's intensity, rounded down. Activate only as a sorcery.",
        NodeCapability::Engine("intensity of a card without a starting intensity"),
    );
}

/// Each creature reads its own power and gets its own effect (rule 701.10b).
/// A negative power doubles downward, so nothing clamps it (rule 701.10c).
#[test]
fn each_member_of_a_set_doubles_its_own_power() {
    use vizier_rules::ActionKind;
    let text = "Double the power of each creature you control until end of turn.";
    let ops = operations("Instant", text);
    let bodies = ops
        .iter()
        .filter_map(|operation| {
            if let Operation::ForEach { operations, .. } = operation {
                Some(operations)
            } else {
                None
            }
        })
        .gather::<Vec<_>>();
    let [body] = bodies.as_slice() else {
        panic!("{ops:?}");
    };
    assert!(reads(body, QueryKind::ObjectPower), "{body:?}");
    assert_eq!(
        body.iter()
            .filter(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            ))
            .count(),
        1,
        "{body:?}"
    );
    assert!(!clamps(&ops), "{ops:?}");
    // The values of each member have no captures of their own beside those
    // of an earlier effect.
    let text = "Creatures you control gain trample until end of turn. Double the power of each creature you control until end of turn.";
    let audits = super::tests::audit("Instant", text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability
                == NodeCapability::Slot("values of each member beside another effect")),
        "{audits:?}"
    );
}

#[test]
fn explicit_double_both_reads_each_member_inside_the_creation() {
    let text = "Double the power and toughness of each creature you control until end of turn.";
    let ops = operations("Instant", text);
    let body = ops
        .iter()
        .find_map(|op| {
            if let Operation::ForEach { operations, .. } = op {
                Some(operations)
            } else {
                None
            }
        })
        .expect("one iteration for affected creatures");
    assert!(reads(body, QueryKind::ObjectPower), "{body:?}");
    assert!(reads(body, QueryKind::ObjectToughness), "{body:?}");
    assert!(!clamps(body), "negative values must stay signed: {body:?}");
    assert!(
        body.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )),
        "each creature receives its own effect: {body:?}"
    );
}

/// Rule 601.2b: the card that pays a reveal cost is bound for the spell.
#[test]
fn a_revealed_cost_card_gives_its_mana_value() {
    let text = "As an additional cost to cast this spell, reveal a creature card from your hand.\nYou gain life equal to the revealed card's mana value.";
    let audits = super::tests::audit("Instant", text);
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{text}: {audits:?}"
    );
}

#[test]
fn revealed_top_card_toughness_uses_the_revealed_incarnation_after_draw() {
    use vizier_rules::{ObjectMeasure, ObjectReduction, ProposalKind, Register};

    // This is the printed text, compiled through the grammar and node path.
    // Its observed result is the same one named by the two property reads.
    let ops = operations(
        "Sorcery",
        "Scry 5, then reveal the top card of your library. If it's a creature card, you draw cards equal to its power and you gain life equal to its toughness.",
    );
    let revealed = ops
        .iter()
        .find_map(|op| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs,
            } = op
            {
                inputs.first().copied()
            } else {
                None
            }
        })
        .expect("public reveal");
    let aggregate = |number| {
        ops.iter()
            .enumerate()
            .find_map(|(index, op)| {
                if let Operation::AggregateObjects {
                    out,
                    objects,
                    measure: ObjectMeasure::Number(actual),
                    reduction: ObjectReduction::Sum,
                    maximum: 1,
                } = op
                    && *actual == number
                    && *objects == revealed
                {
                    Some((index, *out))
                } else {
                    None
                }
            })
            .expect("one-card property read from the reveal")
    };
    let clamped = |value: Register| {
        ops.iter()
            .find_map(|op| {
                if let Operation::CheckedSubtractFloorZero { out, left, .. } = op
                    && *left == value
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .expect("nonnegative amount")
    };
    let proposal = |kind, amount| {
        ops.iter()
            .enumerate()
            .find_map(|(index, op)| {
                if let Operation::ProposeEvent {
                    kind: actual,
                    inputs,
                } = op
                    && *actual == kind
                    && inputs.get(1) == Some(&amount)
                {
                    Some(index)
                } else {
                    None
                }
            })
            .expect("proposal uses the property amount")
    };
    let (power_at, power) = aggregate(ObjectNumber::Power);
    let draw_at = proposal(ProposalKind::Draw, clamped(power));
    let (toughness_at, toughness) = aggregate(ObjectNumber::Toughness);
    let life_at = proposal(ProposalKind::LifeChange, clamped(toughness));
    assert!(
        power_at < draw_at && draw_at < toughness_at && toughness_at < life_at,
        "{ops:?}"
    );

    // The creature test guards both effects; a noncreature or empty reveal
    // must not execute either proposal.
    assert!(
        ops.iter().any(|op| {
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = op
            {
                let has = |body: &[Operation], kind| {
                    body.iter().any(|op| {
                        matches!(op,
                Operation::ProposeEvent { kind: actual, .. } if *actual == kind)
                    })
                };
                has(then_operations, ProposalKind::Draw)
                    && has(then_operations, ProposalKind::LifeChange)
                    && !has(else_operations, ProposalKind::Draw)
                    && !has(else_operations, ProposalKind::LifeChange)
            } else {
                false
            }
        }),
        "both effects must be in the creature branch: {ops:?}"
    );
}
