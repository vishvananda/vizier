//! Canonical Oracle sources available before publication normalizes the base.
use super::{
    ALLIANCE_FOUNDATION_CANDIDATES, BTreeMap, CARD_SET_CANDIDATES, CASTING_FOUNDATION_EXEMPLARS,
    CREATURE_TYPE_ENTRY_EXEMPLARS, CardSource, ComplianceError, ECHO_FOUNDATION_CANDIDATES,
    EXPLOIT_FOUNDATION_EXEMPLARS, LEARN_FOUNDATION_CANDIDATES, MODAL_DRAW_EXEMPLARS,
    PLANESWALKER_FOUNDATION_CANDIDATES, REPLICATE_FOUNDATION_EXEMPLARS,
    SOULBOND_FOUNDATION_EXEMPLARS, SOURCE_COMBAT_COUNTER_EXEMPLARS, WARD_FOUNDATION_CANDIDATES,
    WARP_FOUNDATION_CANDIDATES, foundation_exemplars,
};

pub(super) fn candidate_sources() -> Result<BTreeMap<String, CardSource>, ComplianceError> {
    [
        CARD_SET_CANDIDATES,
        include_str!("../../../../fixtures/cards/foundation-companion-real.jsonl"),
        include_str!("../../../../fixtures/cards/foundation-companion-lutri.jsonl"),
        include_str!("../../../../fixtures/cards/foundation-cleave-exemplars.jsonl"),
        include_str!("../../../../fixtures/cards/foundation-prismatic-lace.jsonl"),
        include_str!("../../../../fixtures/cards/foundation-reknit.jsonl"),
        include_str!("../../../../fixtures/cards/entry-tap-stun-exemplars.jsonl"),
        include_str!("../../../../fixtures/cards/foundation/face-down-inspection-exemplars.jsonl"),
        include_str!("../../../../fixtures/cards/foundation/library-movement-exemplars.jsonl"),
        include_str!("../../../../fixtures/cards/foundation/keyword-damage-exemplars.jsonl"),
        include_str!("../../../../fixtures/cards/foundation/node-lowering-exemplars.jsonl"),
        include_str!(
            "../../../../fixtures/cards/foundation/source-trigger-alternatives-exemplars.jsonl"
        ),
        include_str!(
            "../../../../fixtures/cards/foundation/public-object-selection-exemplars.jsonl"
        ),
        include_str!(
            "../../../../fixtures/cards/foundation/bounded-public-choices-exemplars.jsonl"
        ),
        super::DESCEND_FOUNDATION_EXEMPLARS,
        super::MELD_EXEMPLAR_CARDS,
        foundation_exemplars::SUSPECT_FOUNDATION_EXEMPLARS,
        foundation_exemplars::MONARCH_FOUNDATION_EXEMPLARS,
        foundation_exemplars::BOLSTER_FOUNDATION_EXEMPLARS,
        foundation_exemplars::CRAFT_FOUNDATION_EXEMPLARS,
        include_str!("../../../../fixtures/cards/conspire-grant.jsonl"),
        include_str!("../../../../fixtures/cards/conspire.jsonl"),
        ALLIANCE_FOUNDATION_CANDIDATES,
        include_str!("../../../../fixtures/cards/squad.jsonl"),
        REPLICATE_FOUNDATION_EXEMPLARS,
        foundation_exemplars::MULTIKICKER_FOUNDATION_EXEMPLARS,
        EXPLOIT_FOUNDATION_EXEMPLARS,
        SOURCE_COMBAT_COUNTER_EXEMPLARS,
        foundation_exemplars::COLLECT_EVIDENCE_ADDITIONAL_CANDIDATES,
        foundation_exemplars::COLLECT_EVIDENCE_FOUNDATION_CANDIDATES,
        CREATURE_TYPE_ENTRY_EXEMPLARS,
        super::MENTOR_FOUNDATION_EXEMPLARS,
        foundation_exemplars::LIVING_WEAPON_FOUNDATION_EXEMPLARS,
        MODAL_DRAW_EXEMPLARS,
        include_str!("../../../../fixtures/cards/escalate-exemplars.jsonl"),
        include_str!("../../../../fixtures/cards/temporary-control-exemplars.jsonl"),
        foundation_exemplars::BEHOLD_FOUNDATION_EXEMPLARS,
        foundation_exemplars::DASH_FOUNDATION_CANDIDATES,
        foundation_exemplars::MODULAR_FOUNDATION_EXEMPLARS,
        ECHO_FOUNDATION_CANDIDATES,
        foundation_exemplars::IMPROVISE_FOUNDATION_EXEMPLARS,
        foundation_exemplars::MYRIAD_FOUNDATION_EXEMPLARS,
        foundation_exemplars::INTIMIDATE_FOUNDATION_EXEMPLARS,
        foundation_exemplars::IMPRINT_FOUNDATION_CANDIDATES,
        foundation_exemplars::ATTACHED_COMBAT_PROHIBITION_FOUNDATION_CANDIDATES,
        LEARN_FOUNDATION_CANDIDATES,
        foundation_exemplars::BLOODTHIRST_FOUNDATION_CANDIDATES,
        PLANESWALKER_FOUNDATION_CANDIDATES,
        super::prototype::EXEMPLARS,
        foundation_exemplars::INSPIRED_FOUNDATION_EXEMPLARS,
        SOULBOND_FOUNDATION_EXEMPLARS,
        include_str!("../../../../fixtures/cards/spectacle-exemplars.jsonl"),
        foundation_exemplars::AMPLIFY_FOUNDATION_EXEMPLARS,
        foundation_exemplars::DEVOUR_FOUNDATION_EXEMPLARS,
        foundation_exemplars::OFFSPRING_FOUNDATION_EXEMPLARS,
        foundation_exemplars::RENOWN_FOUNDATION_EXEMPLARS,
        foundation_exemplars::SKULK_FOUNDATION_EXEMPLARS,
        foundation_exemplars::STRIVE_FOUNDATION_EXEMPLARS,
        foundation_exemplars::CHOOSE_ONE_OR_MORE_EXEMPLARS,
        foundation_exemplars::JOB_SELECT_EXEMPLARS,
        foundation_exemplars::UNDYING_FOUNDATION_EXEMPLARS,
        WARD_FOUNDATION_CANDIDATES,
        WARP_FOUNDATION_CANDIDATES,
        foundation_exemplars::BARGAIN_FOUNDATION_EXEMPLARS,
        CASTING_FOUNDATION_EXEMPLARS,
        foundation_exemplars::EVOLVE_FOUNDATION_EXEMPLARS,
        foundation_exemplars::LAND_COUNT_FOUNDATION_EXEMPLARS,
    ]
    .into_iter()
    .flat_map(str::lines)
    .filter(|line| !line.trim().is_empty())
    .map(|line| {
        let source = serde_json::from_str::<CardSource>(line).map_err(|error| {
            ComplianceError::fault(format!("decode checked card source: {error}"))
        })?;
        Ok((source.name.clone(), source))
    })
    .collect()
}
