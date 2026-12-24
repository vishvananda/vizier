use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    Created,
    Connecting,
    Active,
    Reconnecting,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderDeckPreset {
    pub id: String,
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderSeat {
    pub seat: String,
    pub occupied: bool,
    pub own_seat: bool,
    pub deck_preset_id: Option<String>,
    pub custom_deck: Option<Vec<u32>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderLobby {
    pub seats: Vec<RenderSeat>,
    pub deck_presets: Vec<RenderDeckPreset>,
    pub match_started: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderMana {
    pub white: i64,
    pub blue: i64,
    pub black: i64,
    pub red: i64,
    pub green: i64,
    pub colorless: i64,
    pub unlimited: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderPlayer {
    pub id: u32,
    pub life: i64,
    pub hand_size: u32,
    pub library_size: u32,
    pub mana: RenderMana,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderCard {
    pub handle: u64,
    pub definition: u32,
    pub owner: u32,
    /// Identity that survives a zone change, so the client can tell that the
    /// card here is the one that left somewhere else. A handle cannot: an
    /// object becomes a new object when it changes zones.
    pub lineage: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printing_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderZone {
    pub kind: String,
    pub owner: Option<u32>,
    pub count: u32,
    pub cards: Vec<RenderCard>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderRulesTextToken {
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderRulesTextBlock {
    pub tokens: Vec<RenderRulesTextToken>,
    pub provenance: String,
    pub ability: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
// These independent bits mirror the stable flat browser model; nesting them
// would change its serialized field paths without reducing state complexity.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent protocol bits keep stable flat browser field paths"
)]
pub struct RenderPermanent {
    pub handle: u64,
    pub lineage: u64,
    pub definition: Option<i64>,
    pub face_down: bool,
    pub owner: u32,
    pub controller: u32,
    pub tapped: bool,
    pub phased_out: bool,
    pub summoning_sick: bool,
    pub cant_be_blocked: bool,
    pub blocking_restrictions: Vec<String>,
    pub damage: i64,
    pub power: Option<i64>,
    pub toughness: Option<i64>,
    pub counters: Vec<(u32, i64)>,
    pub attachments: Vec<u64>,
    pub rules_text: Vec<RenderRulesTextBlock>,
    pub rules_text_complete: bool,
    /// Conservative client continuity fence from the accepted typed recipe.
    /// This is not an action ID or a legality proof; no prose enters it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ability_identity: Option<String>,
    pub colors: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printing_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderTarget {
    pub kind: String,
    pub value: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderStackObject {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_face_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entered_at: Option<u64>,
    pub handle: u64,
    pub lineage: u64,
    pub owner: u32,
    pub controller: u32,
    pub definition: Option<u32>,
    pub face_down: bool,
    pub targets: Vec<RenderTarget>,
    pub rules_text: Vec<RenderRulesTextBlock>,
    pub rules_text_complete: bool,
    pub colors: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printing_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_definition: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderTurn {
    pub id: u64,
    pub ordinal: u64,
    pub active_player: Option<u32>,
    pub phase: String,
    pub step: Option<String>,
    pub step_ordinal: u64,
    pub upcoming_players: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderPriority {
    pub grant_id: u64,
    pub holder: Option<u32>,
    pub cause: String,
    pub stack_size: u32,
    pub has_useful_actions: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderDamageDefault {
    pub recipient: RenderTarget,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderAction {
    pub id: u64,
    pub kind: String,
    pub source: Option<u64>,
    pub mana_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect_handle: Option<u64>,
    pub ability_ordinal: Option<u32>,
    pub preview: Option<RenderActionPreview>,
    pub label: String,
    pub object_candidates: Vec<u64>,
    pub player_candidates: Vec<u32>,
    pub banding_candidates: Vec<u64>,
    pub auto_payment_sources: Vec<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub damage_defaults: Vec<RenderDamageDefault>,
    pub priority_grant_id: u64,
    pub expiry_revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderTargetGroup {
    pub id: u32,
    pub occurrence_id: u64,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub allow_repeated: bool,
    pub candidates: Vec<RenderTarget>,
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderDecision {
    pub id: u64,
    pub revision: u64,
    pub subject: u32,
    pub authority: u32,
    pub cancelable: bool,
    pub prompt: String,
    pub variables: Vec<RenderVariableRange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<u32>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub mode_labels: std::collections::BTreeMap<u32, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_minimum: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_allow_repetition: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_maximum: Option<u32>,
    pub groups: Vec<RenderTargetGroup>,
    pub object_candidates: Vec<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub value_candidates: Vec<RenderValueCandidate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_state_target: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub basic_land_types: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_word: Option<RenderTextWordDecision>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mana_abilities: Vec<RenderPaymentSource>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub damage_interceptions: Vec<RenderDamageInterception>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replacements: Vec<RenderReplacement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_group: Option<RenderObjectGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proliferate: Option<RenderProliferate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub venture: Vec<RenderVentureOption>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub component_candidates: Vec<RenderComponentCandidate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trigger_order: Vec<RenderTriggerOrderCandidate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub discard_placement: Vec<u64>,
    pub payment: Option<RenderPayment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderTextWordDecision {
    pub target: u64,
    pub domain: i32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub basic_land_types: Vec<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderDamageInterception {
    pub id: u32,
    pub kind: String,
    pub source: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderReplacement {
    pub id: u32,
    pub kind: String,
    pub source: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderObjectGroup {
    pub kind: String,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub candidates: Vec<u64>,
    pub prior_selections: Vec<RenderObjectGroupSelection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mulligan_again_available: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderProliferate {
    pub permanents: Vec<u64>,
    pub players: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderObjectGroupSelection {
    pub player: u32,
    pub objects: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderTriggerOrderCandidate {
    pub option_id: u32,
    pub source: Option<u64>,
    pub ability: Option<u32>,
    pub rules_text: Vec<RenderRulesTextBlock>,
    pub rules_text_complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RenderComponentCandidate {
    pub component: u32,
    pub definition: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderVariableRange {
    pub variable: u32,
    pub minimum: i64,
    pub maximum: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allowed_values: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderPaymentSource {
    pub offer_id: u64,
    pub source: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sacrifice: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect_handle: Option<u64>,
    pub mana_kind: Option<String>,
    pub ability: String,
    pub output: String,
    pub restriction: String,
    pub cost: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter_payment_limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter_payment_base: Option<u32>,
}

/// One floating mana the payment may spend, not yet chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderFloatingMana {
    pub offer_id: u64,
    pub unit: u32,
    pub mana_kind: String,
    pub snow: bool,
    pub restriction: String,
    pub source: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderSacrificeOffer {
    pub offer_id: u64,
    pub object: u64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is one offer of the payment"
)]
pub struct RenderPayment {
    pub assist_players: Vec<u32>,
    pub assist_maximum: Option<i64>,
    /// Zero when unavailable, one when a whole Phyrexian life payment is offered.
    pub phyrexian_life_available: u32,
    pub kicker_available: bool,
    pub second_kicker_available: bool,
    pub replicate_available: Vec<u32>,
    pub bargain_available: u32,
    pub teamwork_available: u32,
    pub buyback_available: bool,
    pub remaining: Vec<(u32, i64)>,
    pub sources: Vec<RenderPaymentSource>,
    pub sacrifices: Vec<RenderSacrificeOffer>,
    pub auto_pay_available: bool,
    pub suggested_sources: Vec<u64>,
    /// Floating mana a payment spends only as chosen, one offer a mana.
    pub floating: Vec<RenderFloatingMana>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderCombat {
    pub id: u64,
    pub stage: String,
    pub defenders: Vec<u32>,
    pub attackers: Vec<(u64, u32, Option<u64>)>,
    pub blockers: Vec<(u64, Vec<u64>)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderTerminal {
    pub winners: Vec<u32>,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RenderPhaseStop {
    pub turn: i32,
    pub phase: i32,
    pub step: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderStopProfile {
    pub revision: u64,
    pub phase_stops: Vec<RenderPhaseStop>,
    pub conditions: Vec<i32>,
    pub auto_pass_without_useful_action: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderModel {
    pub connection: ConnectionStatus,
    pub revision: u64,
    pub projected_event: u64,
    pub projection_epoch: u64,
    pub cardpack_hash: Option<String>,
    pub viewer: Option<u32>,
    pub lobby: Option<RenderLobby>,
    pub turn: Option<RenderTurn>,
    pub priority: Option<RenderPriority>,
    pub players: Vec<RenderPlayer>,
    pub zones: Vec<RenderZone>,
    pub battlefield: Vec<RenderPermanent>,
    pub stack: Vec<RenderStackObject>,
    pub combat: Option<RenderCombat>,
    pub actions: Vec<RenderAction>,
    pub decision: Option<RenderDecision>,
    /// The parent from the accepted `PlayerView`, never inferred from a UI choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision_parent: Option<String>,
    /// Exact server delivery of the current actionable `PlayerView`. Connection
    /// metadata only; omitted on legacy models and after admission expires.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_view_delivery: Option<String>,
    pub decision_source: Option<RenderDecisionSource>,
    pub terminal: Option<RenderTerminal>,
    pub stop_profile_revision: Option<u64>,
    pub stop_profile: Option<RenderStopProfile>,
    pub active_yield_id: Option<u64>,
    pub pending_commands: usize,
    pub error: Option<String>,
}

impl Default for RenderModel {
    fn default() -> Self {
        Self {
            connection: ConnectionStatus::Created,
            revision: 0,
            projected_event: 0,
            projection_epoch: 0,
            cardpack_hash: None,
            viewer: None,
            lobby: None,
            turn: None,
            priority: None,
            players: Vec::new(),
            zones: Vec::new(),
            battlefield: Vec::new(),
            stack: Vec::new(),
            combat: None,
            actions: Vec::new(),
            decision: None,
            decision_parent: None,
            player_view_delivery: None,
            decision_source: None,
            terminal: None,
            stop_profile_revision: None,
            stop_profile: None,
            active_yield_id: None,
            pending_commands: 0,
            error: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KernelEffect {
    InvalidatePlayerView,
    AcceptedPlayerView {
        /// Exact bytes used by the common render decoder, including extensions.
        bytes: Vec<u8>,
        /// Connection-local server sequence. Text replies must name this exact delivery.
        delivery: String,
    },
    Send {
        bytes: Vec<u8>,
    },
    CommandSubmitted {
        /// Decimal text preserves the browser nonce's full u64 identity in JSON.
        command_id: String,
    },
    CommandReceipt {
        command_id: String,
        revision: u64,
        rejection: Option<String>,
    },
    Render,
    PersistResumeToken {
        bytes: Vec<u8>,
    },
    PersistStopProfile {
        json: String,
    },
    PersistSession {
        json: String,
    },
    Reconnect,
    Close {
        code: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KernelOutput {
    pub model: RenderModel,
    pub effects: Vec<KernelEffect>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderActionPreview {
    pub variables: Vec<RenderVariableRange>,
    pub targets: Vec<RenderTargetGroup>,
    pub attacks: Vec<RenderAttackOption>,
    pub blocks: Vec<RenderBlockOption>,
    pub attack_limits: Vec<RenderAttackLimit>,
    /// The creatures that can still be declared as blockers.
    pub block_limit: Option<u32>,
    /// The requirement counts that a limited attack must reach.
    pub attack_requirement_count: u32,
    pub attack_demands: Vec<RenderAttackDemand>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderAttackDemand {
    /// `None` is any attack; else this player or their planeswalkers.
    pub defender: Option<u32>,
    pub count: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderAttackLimit {
    /// `None` limits all attackers.
    pub defender: Option<RenderTarget>,
    pub most: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderAttackOption {
    pub attacker: u64,
    pub defender: u32,
    pub required: bool,
    pub blockers: Vec<u64>,
    pub requirement_count: u32,
    pub other_requirement_count: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderBlockOption {
    pub blocker: u64,
    pub capacity: u32,
    pub required_count: u32,
    pub groups: Vec<RenderBlockGroup>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderBlockGroup {
    pub attacker: u64,
    pub members: Vec<u64>,
    pub requirement_count: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderDecisionSource {
    pub definition: u32,
    pub ability_ordinal: Option<u32>,
    pub is_ability: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderValueCandidate {
    pub domain: String,
    pub value: u32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderVentureOption {
    Dungeon(u32),
    Room(u16),
}
