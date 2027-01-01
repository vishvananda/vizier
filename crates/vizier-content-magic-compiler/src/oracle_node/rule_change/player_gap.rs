//! What the engine lacks for each player rule that no reader states. A
//! refusal names the gap, so a new rule kind must say which one it is.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

/// The gap of a player rule that the reader of static rules does not state.
pub(super) fn gap(rule: &ir::PlayerRule) -> &'static str {
    use ir::PlayerRule as R;
    match rule {
        R::Prohibit(action) => prohibited(action),
        R::Primitive { .. } => "primitive player rule",
        R::PlayPermission { .. } => "play permission of another owner",
        R::LimitPerTurn { .. } => "per-turn limit of this act",
        R::HandSize(..) => "maximum hand size recipient or value",
        R::AdditionalLandPlays(..) => "land plays of another player or a variable number",
        R::SpellCost { .. } => "spell cost change of this player set",
        R::SpellTiming { .. } => "spell timing of this player set",
        R::Skip(..) => "skipped turn section of this player set",
        R::Visibility { .. } => "visibility of these objects",
        R::RetainMana { .. } => "no rule keeps mana as steps end",
        R::LifeTotalLocked => "life total lock of a permanent",
        R::DamageDoesNotCauseLifeLoss => "no damage result without life loss",
        R::UntapLimit { .. } => "untap limit of these permanents",
        R::GrantKeyword(keyword) => player_keyword(keyword),
        R::SpellsHaveAbilities { .. } => "abilities granted to spells",
        R::SpendManaAs { .. } => "no payment reads this mana spending rule",
        R::ActivationCost { .. } => "activation cost change",
        R::DamageLifeFloor(..) => "life floor of this player set or value",
        R::SpecialAction { .. } => "no special action of this form",
        R::ActivationGrant { .. } => "activation limit of these abilities",
        R::ActivationTiming(..) => "activation timing of a rule",
        R::KeywordCost { .. } => "no cost reader names this keyword cost",
        R::KeywordAccess { .. } => "keyword action from another zone",
        R::Decides(..) => "no other player makes this decision",
        R::MustAttack { .. } => "no attack requirement of a player rule",
        R::AttackOnly(..) => "unsupported group of allowed defenders",
        R::AttackedOnlyBy(..) => "no restriction of the attackers of a player",
        R::AttackWithoutTapping { .. } => "attack without tapping",
        R::BlockerLimit(..) => "no limit on the number of blockers",
        R::AdditionalVote { .. } => "no additional vote",
        R::UnspentManaBecomes(..) => "no rule converts unspent mana",
        R::SpendColorAs { .. } => "mana spending permission",
        R::RevealDraws { .. } => "no draw reveals the card",
        R::CantBeCaused { .. } => "no action reads which object causes it",
        R::TargetsMustInclude(..) => "targets that must be included",
        R::TargetableDespite { .. } => "targeting despite a keyword",
        R::DrawsDuringDrawStepOf(..) => "draws during another draw step",
        R::UntapsDuringUntapStepOf { .. } => "untaps during another untap step",
        R::UntapOnlyOneOfTypes(..) => "no untap choice of one type",
        R::LifeForMana { .. } => "life paid for a mana symbol",
        R::LifeForManaAction { .. } => "life for mana action of a permanent",
        R::TapOthersForMana { .. } => "unsupported mana source, player set or spending modifier",
        R::DiceChange { .. } => "no paid change of a die",
        R::SurveilBonus(..) => "no larger surveil",
        R::DevotionBonus(..) => "devotion increase outside a fixed controller bonus",
        R::CascadePut { .. } => "cascade result on the battlefield",
        R::AsManaEmpties { .. } => "no effect as mana empties",
        R::Unique(..) => "unique player rule",
        R::SpendManaAsLimited { .. } => "no counted mana spending permission",
        R::PrintedResourceOwnTurnOnly { .. } => "printed resource limit",
        R::PromptAsCast { .. } => "no prompt as a spell is cast",
    }
}

/// The gap of a keyword cost change that no reader states. The engine reads
/// a change of an equip, cycling or face-down cost only.
pub(super) fn keyword_cost(
    keyword: ir::CostedKeyword,
    change: &ir::KeywordCostChange,
) -> &'static str {
    use ir::CostedKeyword as K;
    if matches!(change, ir::KeywordCostChange::Alternate(_)) {
        return "no static offers an alternative to a keyword cost";
    }
    match keyword {
        K::Equip | K::Cycling => {
            "a keyword cost change with a card filter, a count or a turn limit"
        }
        K::Adventure
        | K::Bestow
        | K::Blitz
        | K::Buyback
        | K::Dash
        | K::Flashback
        | K::Mutate
        | K::Sneak
        | K::Warp => "no cost change reads which keyword cost a spell is cast with",
        K::Morph | K::TurnFaceUp => "a face-down cost change of this form",
        K::Boast | K::Crew | K::Ninjutsu | K::PowerUp | K::Unearth => {
            "no cost change of this activated keyword"
        }
        K::Echo | K::Foretell | K::Plot | K::Suspend | K::Unlock => {
            "no cost change of this keyword action"
        }
    }
}

fn player_keyword(keyword: &ir::PlayerKeyword) -> &'static str {
    match keyword {
        ir::PlayerKeyword::Protection(..) => "player protection of this form",
        ir::PlayerKeyword::HexproofFrom(..) => "no player hexproof from a quality",
        ir::PlayerKeyword::Hexproof => "hexproof of this player set",
        ir::PlayerKeyword::Shroud => "no rule gives a player shroud",
    }
}

/// The gap of a prohibition, which the act names.
fn prohibited(action: &ir::PlayerAction) -> &'static str {
    use ir::PlayerAction as A;
    match action {
        A::Draw => "optional or replaced draw",
        A::GainLife => "life gain of this player set",
        A::LoseLife => "life loss of this player set",
        A::WinGame => "game win of this player set",
        A::LoseGame { .. } => "game loss for this reason",
        A::SearchLibraries => "library search has no single place",
        A::BecomeMonarch => "monarch designation has no single place",
        A::ReceiveCounters(..) => "player counters have no single place",
        A::PlayLand { .. } => "land play zone or filter",
        A::CastSpell { .. } => "prohibited spell zone or filter",
        A::Activate(..) => "prohibited activated abilities",
        A::AttackWith(..) => "no attack prohibition of a player",
        A::BlockWith(..) => "no block prohibition of a player",
        A::AttackInto(..) | A::AttackDefender(..) => "no attack prohibition of a defender",
        A::PayLife(..) => "life payment has many places",
        A::Sacrifice { .. } => "sacrifice has many places",
        A::PlayCard(..) => "card play by any means",
        A::VentureIntoDungeon => "venture has no prohibition",
        A::ExileObjects(..) => "exile has many places",
        A::DiscardCards => "discard has many places",
        A::BeTargeted(..) => "no player targeting by this filter",
        A::CastOutside(..) => "casting from other zones",
        A::CommitCrime => "no prohibition of a crime",
        A::RepositionPermanents => "table positions are not modeled",
    }
}
