// Atomic life payment for Phyrexian activation costs.
fn append_phyrexian_life_payment(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    amount: u32,
    mutations: &mut Vec<MagicEventKind>,
) -> bool {
    if amount == 0 {
        return true;
    }
    let Some(payment) = super::additional_cost::life_payment_mutation(
        engine.player(player).expect("validated player").life,
        engine.state.active_game_id(),
        player,
        mutations,
        amount,
    ) else {
        return false;
    };
    mutations.push(payment);
    true
}

struct ActivatedAbilityObject {
    object: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
    definition: vizier_content_magic::AbilityDefId,
    source: ObjectReference,
    program: vizier_content_magic::ProgramId,
    choices: StackChoices,
    captured: Vec<TypedValue>,
    cost: LockedCost,
    payment: crate::state::PaymentRecord,
}

struct PaidManaActivation {
    activation: AbilityActivation,
    selected: ManaAbilityActivation,
    ability_source: ObjectReference,
    evaluation_choices: StackChoices,
    before_mana: Vec<ManaUnit>,
    after_mana: Vec<ManaUnit>,
    source_plan: super::payment::ManaSourcePaymentPlan,
    random_discards: Vec<super::random_discard::RandomDiscardInstruction>,
    suspended: Option<super::in_flight::InFlightAction>,
}

struct ManaActivationCommit<'a> {
    meta: MagicCommandMeta,
    activation: AbilityActivation,
    choices: &'a StackChoices,
    selected_mana_kind: Option<crate::state::ManaPick>,
    ability_source: ObjectReference,
    before_mana: Vec<ManaUnit>,
    after_mana: Vec<ManaUnit>,
    source_plan: super::payment::ManaSourcePaymentPlan,
    random_discards: Vec<super::random_discard::RandomDiscardInstruction>,
    suspended: Option<super::in_flight::InFlightAction>,
}

struct RegularActivationCommit {
    meta: MagicCommandMeta,
    activation: AbilityActivation,
    source: vizier_core::ObjectId,
    ability_source: ObjectReference,
    object: vizier_core::ObjectId,
    definition: vizier_content_magic::AbilityDefId,
    program: vizier_content_magic::ProgramId,
    choices: StackChoices,
    captured: Vec<TypedValue>,
    cost: LockedCost,
    payment: crate::state::PaymentRecord,
    before_mana: Vec<ManaUnit>,
    after_mana: Vec<ManaUnit>,
    source_plan: super::payment::ManaSourcePaymentPlan,
    random_discards: Vec<super::random_discard::RandomDiscardInstruction>,
    suspended: Option<super::in_flight::InFlightAction>,
}
