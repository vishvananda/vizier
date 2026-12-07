use super::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectDuration, EffectSpec, TargetSpec,
};
use crate::{
    ActivationAuthority, ActivationTiming, CardCastingRestriction, ManaColor, ManaCostExpr,
    ManaKindSet,
};

/// Game quantity that fixes X while a spell is cast instead of letting its
/// controller choose the value (CR 107.3i). The same value pays the `{X}` in
/// the spell's mana cost (CR 107.3b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum VariableDefinition {
    /// The number of artifact and/or creature cards in an opponent's graveyard.
    OpponentGraveyardArtifactOrCreatureCards,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellEffectSpec {
    pub additional_costs: Vec<AdditionalCostSpec>,
    pub targets: Vec<TargetSpec>,
    pub target_count_cost_increase: Option<super::TargetCountCostIncreaseSpec>,
    pub mode_choice: Option<super::ModeChoiceSpec>,
    pub effects: Vec<EffectSpec>,
    pub duration: Option<EffectDuration>,
    pub casting_restriction: Option<CardCastingRestriction>,
    pub variable_mana_requirement: Option<ManaKindSet>,
    pub variable_maximum: Option<crate::VariableMaximum>,
    pub variable_definition: Option<VariableDefinition>,
    pub resolution_payment: Option<Box<super::ResolutionPaymentSpec>>,
    pub resolution_sacrifice: Option<Box<super::ResolutionSacrificeSpec>>,
    pub resolution_object_choice: Option<Box<super::ResolutionObjectChoiceSpec>>,
}

pub(crate) fn ordinary_activation(mana_cost: ManaCostExpr, taps_source: bool) -> ActivationSpec {
    ActivationSpec {
        loyalty_cost: None,
        mana_cost: Some(mana_cost),
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        taps_source,
        untaps_source: false,
        active_zones: None,
        source_disposition: crate::ActivationSourceDisposition::None,
        source_counter_cost: None,
        mana_ability: false,
        notes_mana_kind_slot: None,
        mana_kind_choices: Vec::<ManaColor>::new(),
        mana_spend_restrictions: Vec::new(),
        timing: ActivationTiming::Any,
        conditions: Vec::new(),
        graveyard_subtype: None,
        tracking: crate::ActivationTracking::None,
        authority: ActivationAuthority::Controller,
        resolution_payment: None,
        resolution_object_choice: None,
        resolution_objects: Vec::new(),
    }
}

pub(crate) fn activated_effects(
    activation: ActivationSpec,
    targets: Vec<TargetSpec>,
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
) -> AbilityAst {
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: Vec::new(),
        targets,
        mode_choice: None,
        effects,
        duration,
    }
}

pub(crate) fn mana_ability(
    mana_cost: Option<ManaCostExpr>,
    taps_source: bool,
    sacrifices_source: bool,
    colors: Vec<ManaColor>,
    amount: u32,
    chooses_kind: bool,
) -> AbilityAst {
    let mana_kind_choices = if chooses_kind {
        colors.clone()
    } else {
        Vec::new()
    };
    let amount = usize::try_from(amount).expect("bounded mana amount fits usize");
    let choices = colors
        .into_iter()
        .map(|color| vec![color; amount])
        .collect();
    AbilityAst::ActivatedEffects {
        activation: ActivationSpec {
            loyalty_cost: None,
            mana_cost,
            dynamic_mana_cost: None,
            variable_mana_cost_counter: None,
            taps_source,
            untaps_source: false,
            active_zones: None,
            source_disposition: if sacrifices_source {
                crate::ActivationSourceDisposition::Sacrifice
            } else {
                crate::ActivationSourceDisposition::None
            },
            source_counter_cost: None,
            mana_ability: true,
            notes_mana_kind_slot: None,
            mana_kind_choices,
            mana_spend_restrictions: Vec::new(),
            timing: ActivationTiming::Any,
            conditions: Vec::new(),
            graveyard_subtype: None,
            tracking: crate::ActivationTracking::None,
            authority: ActivationAuthority::Controller,
            resolution_payment: None,
            resolution_object_choice: None,
            resolution_objects: Vec::new(),
        },
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![crate::EffectSpec::Primitive(
            crate::EffectPrimitive::ProduceResources {
                choices,
                recipient: crate::ResourceRecipient::ActivatingPlayer,
                stored_kind: None,
                dynamic_count: None,
                validation: false,
            },
        )],
        duration: None,
    }
}

pub(crate) fn spell_effects(
    targets: Vec<TargetSpec>,
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
) -> AbilityAst {
    AbilityAst::SpellEffects(SpellEffectSpec {
        duration,
        ..spell_effects_spec(targets, effects)
    })
}

/// A spell whose printed instruction offers one of several modes. `effects`
/// stays the unchosen default the mode choice replaces once a mode is picked.
pub(crate) fn modal_spell_effects(
    targets: Vec<TargetSpec>,
    modes: Vec<super::ModeSpec>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    AbilityAst::SpellEffects(SpellEffectSpec {
        mode_choice: Some(super::ModeChoiceSpec {
            allow_repetition: false,
            extension: crate::ModeChoiceExtension {
                choose_on_resolution: false,
                commander_both: false,
                spree_costs: Vec::new(),
                awaken: None,
                cleave: None,
                overload: None,
                escalate: None,
                entwine: None,
            },
            minimum: 1,
            maximum: 1,
            modes,
        }),
        ..spell_effects_spec(targets, effects)
    })
}

pub(crate) fn spell_effects_spec(
    targets: Vec<TargetSpec>,
    effects: Vec<EffectSpec>,
) -> SpellEffectSpec {
    SpellEffectSpec {
        additional_costs: Vec::new(),
        targets,
        target_count_cost_increase: None,
        mode_choice: None,
        effects,
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    }
}
