use {super::BOLT, crate::ComplianceErrorKind};

pub(super) fn assert_language_boundaries() {
    for retired in [1, 2] {
        let source = BOLT.replacen("compliance = 5;", &format!("compliance = {retired};"), 1);
        let error =
            super::parse_input(&source, "retired-version.mtg").expect_err("retired version");
        assert_eq!(error.kind(), ComplianceErrorKind::Unsupported);
    }

    for directive in ["disconnect A;", "resend prior_action;"] {
        let source = BOLT.replace("actions {", &format!("actions {{\n  {directive}"));
        let error = super::parse_input(&source, "removed-directive.mtg")
            .expect_err("removed transport directive");
        assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
    }

    for declaration in ["A declare attackers [] at B;", "B declare blockers [];"] {
        let source = BOLT.replace("actions {", &format!("actions {{\n  {declaration}"));
        let error = super::parse_input(&source, "removed-declaration.mtg")
            .expect_err("removed declaration spelling");
        assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
    }

    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/03-combat/bear-damages-player.mtg"
    ));
    let input = super::parse_input(source, "bear.mtg").expect("parse concise attack");
    let Some(super::proto::action::Kind::DeclareAttackers(action)) = input.actions[0].kind.as_ref()
    else {
        panic!("typed attackers action")
    };
    assert!(!action.hold);
}
