use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, RegionKind, Register, ValueType,
};

use crate::{AbilitySpec, EffectSpec, ZoneMoveDestination, ZoneMovePlacement};

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    if spec.effects.as_slice()
        != [EffectSpec::Primitive(
            crate::EffectPrimitive::MoveAttachedObject {
                policy: crate::MagicAttachedMovementPolicy {
                    tapped: false,
                    shuffle_library: true,
                },
                destination: ZoneMoveDestination::OwnerRegion {
                    region: RegionKind::Library,
                    placement: ZoneMovePlacement::Top,
                },
            },
        )]
    {
        return lower_position_effects(spec);
    }
    Some(lower_program())
}

pub(crate) fn lower_program() -> Program {
    let attached = Register::new(0, ValueType::Target);
    let owner = Register::new(1, ValueType::Player);
    let library = Register::new(2, ValueType::Region);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![attached],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ShuffleLibrary),
            Capability::OwnerQuery,
            Capability::RegionQuery,
        ]),
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![attached],
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![attached, library, owner],
            },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs: vec![owner],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn lower_position_effects(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::PositionAttachedObjectInLibrary { from_top }] = spec.effects.as_slice() else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Activated || *from_top == 0 || !spec.targets.is_empty() {
        return None;
    }
    let position = vizier_rules::Register::new(0, vizier_rules::ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::PositionAttachedObjectInLibrary,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: position,
                value: i64::from(*from_top),
            },
            Operation::ApplyAction {
                kind: ActionKind::PositionAttachedObjectInLibrary,
                inputs: vec![position],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use vizier_rules::{ActionKind, Operation};

    pub(crate) fn shattered_ego_oracle_compiles() {
        let source = serde_json::json!({
            "id": null,
            "oracle_id": "829436df-a48b-4535-84ec-64682a16949b",
            "name": "Shattered Ego",
            "original_set_codes": ["MH2"],
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature gets -3/-0.\n{3}{U}{U}: Put enchanted creature into its owner's library third from the top.",
            "power": null,
            "toughness": null,
            "loyalty": null,
            "defense": null,
            "keywords": ["Enchant"],
            "produced_mana": null,
            "colors": ["U"],
            "color_identity": ["U"],
            "color_indicator": null,
            "games": ["paper"],
            "set": "MH2",
            "collector_number": "62",
            "scryfall_uri": null,
            "all_parts": [],
            "card_faces": []
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = serde_json::from_value(source).expect("card source");
        let compiled = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile(&source, &ruleset)
            .unwrap_or_else(|coverage| panic!("Shattered Ego coverage: {coverage:#?}"));
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("attached-library activation");
        assert!(ability.spec.targets.is_empty());
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ConstInt { out, value: 3 },
            Operation::ApplyAction { kind: ActionKind::PositionAttachedObjectInLibrary, inputs, continuation_slot: None, item_bound: 1 },
            Operation::Return,
        ] if inputs == &vec![*out]));
    }
}
