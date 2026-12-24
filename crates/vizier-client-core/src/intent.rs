use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CounterManaInput {
    pub source: u64,
    pub counters_removed: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct FloatingManaInput {
    pub floating: u64,
    pub requirement: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProspectiveManaInput {
    pub source_index: u32,
    pub source: u64,
    pub ability_ordinal: u32,
    pub mana_kind: Option<i32>,
    /// A combination of colors, in place of `mana_kind`.
    #[serde(default)]
    pub mana_combination: Option<u32>,
    pub triggered_mana: Option<Vec<ProspectiveManaRewardInput>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ProspectiveManaRewardInput {
    pub source: u64,
    pub ability: u32,
    pub amount: u32,
    pub produced_kind: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiIntent {
    ClaimSeat {
        seat: i32,
        deck_preset_id: String,
        cardpack_hash: String,
    },
    ClaimSeatWithCustomDeck {
        seat: i32,
        cards: Vec<u32>,
        cardpack_hash: String,
    },
    TakeAction {
        offer_id: u64,
        #[serde(default)]
        objects: Vec<u64>,
        player: Option<u32>,
        #[serde(default)]
        blocks: Vec<BlockInput>,
        #[serde(default)]
        bands: Vec<BandInput>,
        #[serde(default)]
        damage_assignments: Vec<CombatDamageInput>,
    },
    ChooseTargets {
        decision_id: u64,
        decision_revision: u64,
        groups: Vec<TargetGroupInput>,
    },
    ChooseVariables {
        decision_id: u64,
        decision_revision: u64,
        variables: Vec<VariableInput>,
    },
    ChooseModes {
        decision_id: u64,
        decision_revision: u64,
        modes: Vec<u32>,
    },
    ChooseValue {
        decision_id: u64,
        decision_revision: u64,
        domain: String,
        value: u32,
    },
    ChooseVenture {
        decision_id: u64,
        decision_revision: u64,
        option_index: u32,
    },
    ChooseProliferate {
        decision_id: u64,
        decision_revision: u64,
        objects: Vec<u64>,
        players: Vec<u32>,
    },
    ChooseObject {
        decision_id: u64,
        decision_revision: u64,
        object: u64,
    },
    ChooseTappedState {
        decision_id: u64,
        decision_revision: u64,
        tapped: bool,
    },
    ChooseBasicLandType {
        decision_id: u64,
        decision_revision: u64,
        land_type: i32,
    },
    ChooseTextWordSubstitution {
        decision_id: u64,
        decision_revision: u64,
        domain: i32,
        from: i32,
        to: i32,
    },
    ChooseManaAbility {
        decision_id: u64,
        decision_revision: u64,
        offer_id: u64,
    },
    ChooseDamageInterception {
        decision_id: u64,
        decision_revision: u64,
        option_id: u32,
    },
    ChooseReplacement {
        decision_id: u64,
        decision_revision: u64,
        option_id: u32,
    },
    ChooseObjectGroup {
        decision_id: u64,
        decision_revision: u64,
        objects: Vec<u64>,
    },
    ChooseTriggerOrder {
        decision_id: u64,
        decision_revision: u64,
        order: Vec<u32>,
    },
    ChooseComponent {
        decision_id: u64,
        decision_revision: u64,
        component: u32,
    },
    ChooseDiscardPlacement {
        decision_id: u64,
        decision_revision: u64,
        library_top: Vec<u64>,
    },
    /// A whole payment: with `PAY`, every source (in activation order),
    /// floating mana and sacrifice the player chose, by offer; with
    /// `AUTO_PAY`, the sacrifices, the engine choosing the mana.
    ChoosePayment {
        assist_player: Option<u32>,
        assist_amount: Option<i64>,
        #[serde(default)]
        phyrexian_life: u32,
        decision_id: u64,
        decision_revision: u64,
        choice: i32,
        #[serde(default)]
        payment_offer_ids: Vec<u64>,
        #[serde(default)]
        counter_payments: Vec<CounterManaInput>,
        #[serde(default)]
        floating_assignments: Vec<FloatingManaInput>,
        #[serde(default)]
        prospective_sources: Vec<ProspectiveManaInput>,
    },
    CancelDecision {
        decision_id: u64,
        decision_revision: u64,
    },
    UpdateStops {
        revision: u64,
        phase_stops: Vec<PhaseStopInput>,
        conditions: Vec<i32>,
        auto_pass_without_useful_action: bool,
    },
    YieldPriority {
        yield_id: u64,
        yield_kind: i32,
        turn: i32,
        phase: Option<i32>,
        step: Option<i32>,
    },
    Resume {
        resume_token: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct BlockInput {
    pub blocker: u64,
    pub attacker: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BandInput {
    pub attackers: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct CombatDamageInput {
    pub source: u64,
    pub recipient: TargetInput,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TargetGroupInput {
    pub group_id: u32,
    pub targets: Vec<TargetInput>,
    #[serde(default)]
    pub divisions: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct VariableInput {
    pub variable: u32,
    pub value: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum TargetInput {
    Player(u32),
    Object(u64),
    Team(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct PhaseStopInput {
    pub turn: i32,
    pub phase: i32,
    pub step: Option<i32>,
}
