//! One owner for `ir::ObjectRef`: each reader takes the object at the moment
//! it needs (rules 400.7, 603.10a and 608.2h).

use vizier_content_magic::EventRole;
use vizier_rules::{ActionKind, ObjectNumber, Operation, QueryKind};

use super::{CompilePath, NodeCapability};

/// Lower one card through the node path and admit its catalog.
fn card(type_line: &str, text: &str) -> crate::CompiledCard {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

/// Every operation of every program, in the order of the program text.
fn operations(card: &crate::CompiledCard) -> Vec<Operation> {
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
    let mut out = Vec::new();
    for ability in &card.abilities {
        visit(&ability.program.operations, &mut out);
    }
    out
}

fn applies(operations: &[Operation], wanted: ActionKind) -> bool {
    operations.iter().any(
        |operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == wanted),
    )
}

fn reads(operations: &[Operation], wanted: QueryKind) -> bool {
    operations
        .iter()
        .any(|operation| matches!(operation, Operation::Query { kind, .. } if *kind == wanted))
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = super::tests::audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.form.starts_with("ObjectRef::")
                && refusal.capability == capability),
        "{text}: {audits:?}"
    );
}

#[test]
fn the_dealer_body_keeps_the_damaged_creature_that_it_names() {
    let card = card(
        "Creature — Human Scout",
        "Whenever this creature deals damage to a Vampire, destroy that creature.",
    );
    let program = &card.abilities[0].program;
    assert!(vizier_content_magic::event_parameter(program, EventRole::Object).is_some());
    assert!(vizier_content_magic::event_parameter(program, EventRole::Dealer).is_none());
}

#[test]
fn a_damaging_source_that_can_be_a_spell_keeps_no_damaged_creature() {
    refuses(
        "Enchantment",
        "Whenever a source you control deals damage to a creature, destroy that creature.",
        NodeCapability::Engine("an object of this damage event at its observer"),
    );
}

#[test]
fn an_announced_creature_leaves_combat() {
    let card = card(
        "Enchantment",
        "{0}: Remove target attacking creature you control from combat and untap it.",
    );
    let operations = operations(&card);
    assert!(reads(&operations, QueryKind::TargetObject));
    assert!(applies(&operations, ActionKind::ChangeCombatMembership));
}

#[test]
fn an_activated_or_triggered_ability_connives_a_target() {
    let card = card(
        "Creature — Human Rogue",
        "When this creature enters, target creature you control connives.",
    );
    assert!(applies(&operations(&card), ActionKind::Connive));
}

#[test]
fn an_up_to_one_permanent_is_read_as_a_set_of_one() {
    let card = card(
        "Creature — Elemental Horse",
        "When this creature enters, tap up to one target creature. You gain life equal to that creature's power.",
    );
    assert!(operations(&card).iter().any(|operation| matches!(
        operation,
        Operation::AggregateObjects { measure, maximum: 1, .. }
            if *measure == vizier_rules::ObjectMeasure::Number(ObjectNumber::Power)
    )));
}

#[test]
fn a_moved_card_gives_its_mana_value_and_not_its_power() {
    card(
        "Sorcery",
        "Put target creature card from a graveyard onto the battlefield under your control. You lose life equal to that card's mana value.",
    );
    // A card in a public zone is a new object there, which can have another
    // power (rule 400.7).
    refuses(
        "Sorcery",
        "Put target creature card from a graveyard onto the battlefield under your control. You lose life equal to that card's power.",
        NodeCapability::Engine("characteristic of a card after it moved"),
    );
    // A card that left for the hand is read as it last was (rule 608.2h),
    // so the program reads the power before the move.
    let card = card(
        "Sorcery",
        "Return target creature card from your graveyard to your hand. Node Probe deals damage equal to that card's power to target creature.",
    );
    let operations = operations(&card);
    let read = operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::TargetPower,
                ..
            }
        )
    });
    let moved = operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::ZoneMove,
                ..
            }
        )
    });
    assert!(
        read.is_some() && moved.is_some() && read < moved,
        "{operations:?}"
    );
}

#[test]
fn a_later_instruction_reads_the_host_of_a_destroyed_target() {
    let compiled = card(
        "Instant",
        "Destroy target Equipment. If that Equipment was attached to a creature, Node Probe deals \
         2 damage to that creature.",
    );
    assert!(format!("{compiled:?}").contains("AttachedObject"));
    // An instruction before the destroy can change what the Equipment is
    // attached to, so the host cannot be read early.
    let source = super::tests::probe_source(
        "Instant",
        "Draw a card. Destroy target Equipment. If that Equipment was attached to a creature, \
         Node Probe deals 2 damage to that creature.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    assert!(compiler.compile_with_path(&source, &rules).1.is_err());
}
