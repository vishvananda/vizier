//! A conditional scry needs the instruction cursor even without a preceding draw.
use vizier_rules::{ActionKind, Capability, Operation, Program, QueryKind};

pub(super) fn handles(program: &Program) -> bool {
    matches!(
        program.operations.get(1),
        Some(Operation::Query {
            kind: QueryKind::SpellManaSpent,
            ..
        })
    ) && program
        .required_capabilities
        .contains(&Capability::CoreAction(ActionKind::ReorderRegionTop))
}

#[cfg(test)]
pub(in crate::game) fn assert_guarded_scry_uses_the_cursor() {
    const ID: &str = "00000000-0000-4000-8000-00000000ad10";
    for (text, expected) in [
        (
            "Adamant — If at least three blue mana was spent to cast this spell, scry 3.",
            true,
        ),
        ("Scry 3.", false),
        ("Draw a card.", false),
    ] {
        let source = serde_json::json!({"oracle_id":ID, "name":"Generic Payment Cursor", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{4}", "oracle_text":text}).to_string();
        let pack = crate::CardPack::from_json_lines(&source).unwrap();
        let ability = pack
            .spell_ability_definition(pack.id_for_oracle(ID).unwrap())
            .unwrap();
        let program = pack
            .catalog()
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert_eq!(handles(program), expected, "{text}");
        assert_eq!(super::handles(program), expected, "{text}");
    }
}
