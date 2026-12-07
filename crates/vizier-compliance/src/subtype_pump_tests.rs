use crate::*;

pub(crate) fn knight_target_pump_rejects_a_nonknight_creature() {
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/activated-knight-pump-rejects-nonknight.mtg"
    );
    let compiler =
        CasePackCompiler::for_named_cards(&["Zhalfirin Commander", "Prodigal Sorcerer"]).unwrap();
    let parsed = parse_input(source, "subtype-pump.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Illegal);
    assert_eq!(result.report.outcomes.len(), 1);
    assert_eq!(
        result.report.diagnostic.as_deref(),
        Some("illegal_target_decision")
    );
}
