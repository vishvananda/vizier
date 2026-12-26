use vizier_content_magic::{ManaCostExpr, ManaSymbol};
use vizier_content_magic_compiler::{
    AbilityAst, ActivationAuthority, ActivationSourceDisposition, ActivationSpec, ActivationTiming,
    ActivationTracking, CardCompilerInput, EffectSpec, LibraryTopAction, StructuredAbility,
};

pub const DEVICE: &str = "00000000-0000-4000-8000-00000000dc01";
pub const KICKER: &str = "00000000-0000-4000-8000-00000000dc02";

pub fn inputs(base: &str) -> Vec<CardCompilerInput> {
    let base = base
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| CardCompilerInput::Oracle(serde_json::from_str(line).unwrap()));
    let device = serde_json::from_str(&format!(
        r#"{{"oracle_id":"{DEVICE}","name":"Generic Draw Cast Device","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact"}}"#
    )).unwrap();
    let kicker = serde_json::from_str(&format!(
        r#"{{"oracle_id":"{KICKER}","name":"Generic Free Kicker","layout":"normal","mana_cost":"{{3}}","type_line":"Sorcery","oracle_text":"Kicker {{1}}\nYou gain 1 life."}}"#
    )).unwrap();
    let activation = ActivationSpec {
        loyalty_cost: None,
        mana_cost: Some(ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(0)],
        }),
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source: false,
        untaps_source: false,
        active_zones: None,
        source_disposition: ActivationSourceDisposition::None,
        source_counter_cost: None,
        mana_ability: false,
        notes_mana_kind_slot: None,
        mana_kind_choices: Vec::new(),
        mana_spend_restrictions: Vec::new(),
        timing: ActivationTiming::Any,
        conditions: Vec::new(),
        graveyard_subtype: None,
        tracking: ActivationTracking::None,
        authority: ActivationAuthority::Controller,
        resolution_payment: None,
        resolution_object_choice: None,
        resolution_objects: Vec::new(),
        equip: false,
    };
    let ast = AbilityAst::ActivatedEffects {
        activation,
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::LibraryTop(LibraryTopAction::RevealedDraw {
            count: 3,
            disposition: vizier_rules::RevealedDrawDisposition::MayCastWithoutManaCost,
        })],
        duration: None,
    };
    base.chain([
        CardCompilerInput::Structured {
            source: device,
            abilities: vec![StructuredAbility {
                face_index: 0,
                ordinal: 0,
                ast,
            }],
        },
        CardCompilerInput::Oracle(kicker),
    ])
    .collect()
}
