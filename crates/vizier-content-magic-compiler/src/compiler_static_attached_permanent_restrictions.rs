#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    tests::attached_permanent_lock_with_opponent_removal_round_trips();
    crate::compiler_attached_lock_tests::attachment_locks_compile_decode_and_render_with_each_printed_exception();
}

#[cfg(test)]
mod tests {

    pub(super) fn attached_permanent_lock_with_opponent_removal_round_trips() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000904",
            "name": "Generic Opponent Aura", "layout": "normal", "mana_cost": "{W}", "type_line": "Enchantment — Aura", "keywords": ["Enchant"],
            "oracle_text": "Enchant nonland permanent\nEnchanted permanent can't attack or block, and its activated abilities can't be activated.\n{3}: Destroy this Aura. Only your opponents may activate this ability and only as a sorcery.",
        }).to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
    }
}
