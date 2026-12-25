use super::NodeCapability;
use super::tests::{audit, probe_source};

fn compiles(type_line: &str, oracle_text: &str) {
    let audits = audit(type_line, oracle_text);
    assert!(
        audits.iter().all(|audit| audit.refusals.is_empty()),
        "{oracle_text}: {audits:?}"
    );
}

fn refuses_position(oracle_text: &str) {
    let audits = audit("Instant", oracle_text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.form == "MovementDestination::Library"
                && matches!(refusal.capability, NodeCapability::Engine(_))),
        "{oracle_text}: {audits:?}"
    );
}

#[test]
fn shuffled_positions_compile() {
    compiles(
        "Instant",
        "Shuffle target creature into its owner's library.",
    );
    compiles(
        "Instant",
        "The owner of target nonland permanent shuffles it into their library, then draws two cards.",
    );
    compiles(
        "Creature — Sphinx",
        "{U}: This creature's owner shuffles it into their library.",
    );
}

#[test]
fn fixed_depth_and_owner_choice_compile() {
    compiles(
        "Instant",
        "Put target creature into its owner's library second from the top.",
    );
    compiles(
        "Instant",
        "Target creature's owner puts it on their choice of the top or bottom of their library.",
    );
}

#[test]
fn an_owner_choice_emits_one_decision_and_both_edges() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation, ProposalKind};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Instant",
        "Target creature's owner puts it on their choice of the top or bottom of their library.",
    );
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let operations = &card.abilities[0].program.operations;
    assert_eq!(
        operations
            .iter()
            .filter(|operation| matches!(operation, Operation::Choose { .. }))
            .count(),
        1
    );
    assert!(operations.iter().any(|operation| matches!(operation,
        Operation::If { then_operations, else_operations, .. }
        if matches!(then_operations.as_slice(),
            [Operation::ProposeEvent { kind: ProposalKind::ZoneMove, .. }])
            && matches!(else_operations.as_slice(),
                [Operation::ApplyAction { kind: ActionKind::PlaceTargetAtLibraryBottom, .. }]))));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_counted_depth_compiles_and_unkept_orders_still_refuse() {
    use vizier_rules::{ActionKind, Operation, ProposalKind};

    compiles(
        "Instant",
        "Put target creature into its owner's library just beneath the top X cards of that library, where X is the number of Plains you control.",
    );
    // The draw would read the library before the move is planned.
    refuses_position(
        "Draw a card. Put target creature into its owner's library third from the top.",
    );
    // The instruction cursor runs an ability, so the draw follows the shuffle
    // as printed (rule 608.2c).
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature — Wizard",
        "{6}: Node Probe's owner shuffles him into their library and draws three cards.",
    );
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .unwrap();
    let steps: Vec<_> = card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction { kind, .. } = operation {
                Some(Ok(*kind))
            } else if let Operation::ProposeEvent { kind, .. } = operation {
                Some(Err(*kind))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        steps,
        [
            Ok(ActionKind::PlaceTargetAtLibraryBottom),
            Ok(ActionKind::ShuffleLibrary),
            Err(ProposalKind::Draw),
        ]
    );
    // A draw leaves the source where it is, so the shuffle can follow it.
    let audits = audit(
        "Creature — Wizard",
        "{6}: Draw three cards. Shuffle Node Probe into its owner's library.",
    );
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{audits:?}"
    );
    // The source can be one of the destroyed creatures.
    let audits = audit(
        "Creature — Wizard",
        "{6}: Destroy all creatures. Shuffle Node Probe into its owner's library.",
    );
    assert!(
        audits.iter().any(|audit| !audit.refusals.is_empty()),
        "{audits:?}"
    );
    // The owner's decision and the later scry are two waits of one sequence.
    let audits = audit(
        "Instant",
        "Target nonland permanent's owner puts it on their choice of the top or bottom of their library. Scry 2.",
    );
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{audits:?}"
    );
}
