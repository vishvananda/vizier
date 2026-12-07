//! Announced choices and fenced state retained while an action is suspended.
use super::{
    DiscardPlacementSelection, InFlightStage, InFlightSubject, ObjectGroupSelection,
    RandomDiscardWitness, RuleReplacementSelection, SuspendedManaAbility,
};
use crate::game::{MagicCommandMeta, ManaAbilityActivation};
use crate::state::{EffectId, StackChoices, TransactionId};
use vizier_core::{DecisionId, EventSeq, Hash256, RngSnapshot, StateRevision};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InFlightAction {
    pub meta: MagicCommandMeta,
    pub address: crate::state::FlowAddress,
    pub decision_player: vizier_core::PlayerId,
    pub subject: InFlightSubject,
    /// The card face selected before its cast or land play commits.
    pub cast_face: Option<vizier_content_magic::FaceDefId>,
    /// Cast announcements retained across face and modal selection.
    pub cast_choices: StackChoices,
    pub stage: InFlightStage,
    pub evaluation: Option<crate::state::ProgramEvaluation>,
    pub boundary_damage: Option<Box<crate::game::mana_damage::BoundaryDamageProgress>>,
    pub assist: Option<crate::game::AssistProgress>,
    pub activated_mana_abilities: Vec<ManaAbilityActivation>,
    pub source_mana_rewards: crate::game::PaymentTriggeredMana,
    pub activated_special_mana: Vec<EffectId>,
    /// The floating mana the payer chose, one mana each: an index into the
    /// payer's pool, repeated for each mana taken from that unit. A payment
    /// spends floating mana only as chosen here, never by the pool's order.
    pub spent_floating: Vec<u32>,
    /// The mana ability this payment pays for, when a mana ability's own
    /// cost opened it: the kind of mana it adds and the optional triggered
    /// mana accepted with it, carried until the payment commits.
    pub mana_ability: Option<Box<SuspendedManaAbility>>,
    pub object_group_selections: Vec<ObjectGroupSelection>,
    pub batch_optional_payment_answers:
        Vec<crate::BatchOptionalPaymentAnswer<vizier_core::ObjectId>>,
    pub discard_placement_selections: Vec<DiscardPlacementSelection>,
    pub random_discard_witnesses: Vec<RandomDiscardWitness>,
    pub rule_replacement_selections: Vec<RuleReplacementSelection>,
    pub decision: DecisionId,
    pub decision_revision: StateRevision,
    pub base_event: EventSeq,
    pub base_transaction: TransactionId,
    pub base_event_chain_hash: Hash256,
    pub base_state_hash: Hash256,
    pub rng_checkpoint: RngSnapshot,
    pub resume_hash: Hash256,
}
