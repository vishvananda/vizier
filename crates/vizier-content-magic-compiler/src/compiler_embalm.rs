//! CR 702.128: graveyard activation and the copiable exceptions of embalm.
use crate::{
    AbilityAst, AbilityZone, ActivationSourceDisposition, ActivationTiming, EffectPrimitive,
    EffectRecipient, EffectSpec,
};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn embalm(cost: crate::ManaCostExpr) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = crate::ability_spec::ordinary_activation(cost, false);
    activation.active_zones = Some(vec![AbilityZone::Graveyard]);
    activation.timing = ActivationTiming::Sorcery;
    activation.source_disposition = ActivationSourceDisposition::Exile;
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(EffectPrimitive::Copy {
                subject: EffectRecipient::Source,
                copy: crate::compiler_copy_token::CopyTokenSpec {
                    exception: crate::compiler_copy_token::CopyTokenException::Embalm,
                    token: crate::TokenSpec {
                        mana_cost: None,
                        name: "Embalmed Token".to_owned(),
                        transform_into: None,
                        entry_mode: crate::TokenEntryMode::Standard,
                        copy_target: true,
                        colors: vec![crate::ManaColor::White],
                        supertypes: Vec::new(),
                        permanent_types: vec![crate::PermanentType::Creature],
                        subtypes: vec!["Zombie".to_owned()],
                        power: 0,
                        toughness: 0,
                        keywords: Vec::new(),
                        abilities: Vec::new(),
                        abilities_as_sentence: false,
                        self_reference_is_creature: true,
                    },
                },
            })],
            duration: None,
        },
        "keyword.embalm_mana",
        "card_flow.embalm",
    )
}

pub(super) fn program() -> Program {
    let parameters = vec![
        Register::new(0, ValueType::Object),
        Register::new(1, ValueType::Definition),
        Register::new(2, ValueType::Player),
    ];
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(ActionKind::Embalm),
            Capability::CreateTokenProposal,
        ]
        .into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::Embalm,
                inputs: parameters.clone(),
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
        parameters,
    }
}

#[cfg(test)]
#[path = "compiler_embalm_tests.rs"]
pub(crate) mod tests;
