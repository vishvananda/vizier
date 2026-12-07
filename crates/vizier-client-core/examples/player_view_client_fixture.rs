//! Native expectations for client WASM decoding of a real exported root.
use prost::Message;
use serde_json::json;
use std::{env, error::Error, fs};
use vizier_client_core::{ClientKernel, UiIntent};
use vizier_protocol::{
    decode_player_view_client,
    vizier::{core::v1 as core, protocol::v1 as wire},
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let input = arguments
        .next()
        .ok_or("usage: player_view_client_fixture ROOT OUTPUT [TEXT]")?;
    let output = arguments
        .next()
        .ok_or("usage: player_view_client_fixture ROOT OUTPUT [TEXT]")?;
    let text = arguments.next().map(fs::read).transpose()?;
    let mut raw = fs::read(input)?;
    // Preserve an unknown additive extension in the bytes sent to the worker.
    raw.extend_from_slice(&[0xa0, 0x06, 0x01]);
    let view = decode_player_view_client(&raw)?;
    let scope = view
        .recipient
        .as_ref()
        .ok_or("recipient")?
        .header
        .as_ref()
        .ok_or("header")?
        .scope
        .as_ref()
        .ok_or("scope")?;
    let match_id = &scope.session;
    let connection = [4; 16];
    let nonce = [5; 8];
    let mut kernel = ClientKernel::new_browser(match_id, &connection, &nonce)?;
    kernel.enable_player_view()?;
    let mut steps = vec![json!({ "operation": "start", "expected": kernel.start()? })];
    let welcome = wire::ServerWelcome {
        selected: Some(wire::ProtocolVersion { major: 1, minor: 1 }),
        content: Some(wire::ContentVersion {
            engine_build: Some(core::Hash256 { value: vec![1; 32] }),
            ruleset_hash: Some(core::Hash256 {
                value: scope.rules.clone(),
            }),
            cardpack_hash: Some(core::Hash256 {
                value: scope.content.clone(),
            }),
            format_policy_hash: Some(core::Hash256 {
                value: view
                    .deck_context
                    .as_ref()
                    .ok_or("decks")?
                    .format_policy_hash
                    .clone(),
            }),
            rng_algorithm: 1,
            state_codec_version: 1,
            event_codec_version: 1,
            hash_profile: 1,
            ..wire::ContentVersion::default()
        }),
        capabilities: vec![1, 3],
        resume_token: vec![9; 32],
        limits: Some(wire::ProtocolLimits {
            maximum_inbound_bytes: 32 * 1024,
            maximum_snapshot_bytes: 1024 * 1024,
            maximum_pending_inputs: 16,
        }),
        actor: Some(core::ActorId { value: 17 }),
    };
    let frame = |sequence, payload| {
        wire::ServerEnvelope {
            protocol: Some(wire::ProtocolVersion { major: 1, minor: 1 }),
            match_id: Some(core::MatchId {
                value: match_id.clone(),
            }),
            connection_id: Some(wire::ConnectionId {
                value: connection.to_vec(),
            }),
            server_message_seq: sequence,
            revision: view.revision,
            payload: Some(payload),
            ..wire::ServerEnvelope::default()
        }
        .encode_to_vec()
    };
    for bytes in [
        frame(1, wire::server_envelope::Payload::Welcome(welcome.clone())),
        frame(
            2,
            wire::server_envelope::Payload::PlayerView(wire::PlayerViewPayload {
                view: raw.clone(),
            }),
        ),
    ] {
        steps.push(json!({ "operation": "server_frame", "input": bytes,
            "expected": kernel.ingest_server_frame(&bytes)? }));
    }
    if let Some(text) = &text {
        let epoch = serde_json::from_slice::<serde_json::Value>(text)?["root_epoch"]
            .as_str()
            .ok_or("text epoch")?
            .to_owned();
        steps.push(
            json!({ "operation": "text", "delivery": "2", "epoch": epoch, "input": text,
            "expected": kernel.apply_player_view_text("2", &epoch, text)? }),
        );
    }
    let decision = view
        .client
        .as_ref()
        .ok_or("client")?
        .decision
        .as_ref()
        .ok_or("decision")?;
    let intent = json!({ "kind": "choose_payment", "decision_id": decision.decision.ok_or("decision ID")?.value,
        "decision_revision": decision.decision_revision, "choice": 6, "payment_offer_ids": [] }).to_string();
    let parsed: UiIntent = serde_json::from_str(&intent)?;
    steps.push(
        json!({ "operation": "intent", "input": intent, "expected": kernel.apply_intent(parsed)? }),
    );
    let parent = view.decision_parent.ok_or("parent")?.value;
    let mut next = view.clone();
    next.decision_parent = Some(core::ClientCommandId { value: parent + 2 });
    let bytes = frame(
        3,
        wire::server_envelope::Payload::PlayerView(wire::PlayerViewPayload {
            view: next.encode_to_vec(),
        }),
    );
    steps.push(json!({ "operation": "server_frame", "input": bytes, "expected": kernel.ingest_server_frame(&bytes)? }));
    if let Some(text) = &text {
        let epoch = serde_json::from_slice::<serde_json::Value>(text)?["root_epoch"]
            .as_str()
            .ok_or("text epoch")?
            .to_owned();
        let error = kernel
            .apply_player_view_text("2", &epoch, text)
            .expect_err("old delivery");
        steps.push(
            json!({ "operation": "text_error", "delivery": "2", "epoch": epoch, "input": text,
            "expected_error": error.code() }),
        );
    }
    append_receipt_recovery(
        &mut kernel,
        &mut steps,
        &frame,
        &welcome,
        &intent,
        (match_id, &connection),
        &next.encode_to_vec(),
    )?;
    fs::write(
        output,
        serde_json::to_vec_pretty(&json!({ "match_id": match_id, "connection_id": connection,
        "command_nonce": nonce, "steps": steps }))?,
    )?;
    println!(
        "PlayerView client fixture: {} root bytes, {} steps",
        raw.len(),
        steps.len()
    );
    Ok(())
}

fn append_receipt_recovery(
    kernel: &mut ClientKernel,
    steps: &mut Vec<serde_json::Value>,
    frame: &impl Fn(u64, wire::server_envelope::Payload) -> Vec<u8>,
    welcome: &wire::ServerWelcome,
    intent: &str,
    identity: (&[u8], &[u8]),
    raw: &[u8],
) -> Result<(), Box<dyn Error>> {
    // Same public bytes, newly issued receipt. A fresh answer must echo 4.
    let bytes = frame(
        4,
        wire::server_envelope::Payload::PlayerView(wire::PlayerViewPayload { view: raw.to_vec() }),
    );
    steps.push(json!({ "operation": "server_frame", "input": bytes,
        "expected": kernel.ingest_server_frame(&bytes)? }));
    steps.push(json!({ "operation": "intent", "input": intent,
        "expected": kernel.apply_intent(serde_json::from_str(intent)?)? }));
    steps.push(json!({ "operation": "transport_closed", "expected": kernel.transport_closed() }));
    let checkpoint = kernel.checkpoint_json()?;
    *kernel = ClientKernel::restore(identity.0, identity.1, &checkpoint)?;
    steps.push(json!({ "operation": "restore", "input": checkpoint,
        "expected_checkpoint": kernel.checkpoint_json()? }));
    let resume = json!({ "kind": "resume", "resume_token": "09".repeat(32) }).to_string();
    steps.push(json!({ "operation": "intent", "input": resume,
        "expected": kernel.apply_intent(serde_json::from_str(&resume)?)? }));
    // Server-side lost acknowledgments must not rewind its durable high-water.
    // Exercise a cursor beyond JS's exact Number range in native and WASM.
    let high = (1_u64 << 62) + 31;
    let mut wrong = welcome.clone();
    wrong.actor = Some(core::ActorId { value: 18 });
    let bytes = frame(high, wire::server_envelope::Payload::Welcome(wrong));
    append_server_error(kernel, steps, &bytes)?;
    for bytes in [
        frame(
            high,
            wire::server_envelope::Payload::Welcome(welcome.clone()),
        ),
        frame(
            high + 1,
            wire::server_envelope::Payload::Resume(wire::ResumeResult {
                mode: wire::ResumeMode::Snapshot as i32,
                rotated_resume_token: welcome.resume_token.clone(),
                rejection_code: None,
            }),
        ),
    ] {
        steps.push(json!({ "operation": "server_frame", "input": bytes,
            "expected": kernel.ingest_server_frame(&bytes)? }));
    }
    let mut fresh = decode_player_view_client(raw)?;
    fresh.projection_epoch += 1;
    let bytes = frame(
        high + 2,
        wire::server_envelope::Payload::PlayerView(wire::PlayerViewPayload {
            view: fresh.encode_to_vec(),
        }),
    );
    steps.push(json!({ "operation": "server_frame", "input": bytes,
        "expected": kernel.ingest_server_frame(&bytes)? }));
    let expected = kernel.apply_intent(serde_json::from_str(intent)?)?;
    assert_eq!(
        expected.model.player_view_delivery,
        Some((high + 2).to_string())
    );
    steps.push(json!({ "operation": "intent", "input": intent, "expected": expected }));
    // A retained frame is an inert duplicate. Reload drops the byte cache, so
    // even previously received old frames must be refused after replacement.
    steps.push(json!({ "operation": "server_frame", "input": bytes,
        "expected": kernel.ingest_server_frame(&bytes)? }));
    let old = frame(
        4,
        wire::server_envelope::Payload::PlayerView(wire::PlayerViewPayload { view: raw.to_vec() }),
    );
    append_server_error(kernel, steps, &old)?;
    let skipped = frame(
        5,
        wire::server_envelope::Payload::PlayerView(wire::PlayerViewPayload { view: raw.to_vec() }),
    );
    append_server_error(kernel, steps, &skipped)?;
    Ok(())
}

fn append_server_error(
    kernel: &mut ClientKernel,
    steps: &mut Vec<serde_json::Value>,
    bytes: &[u8],
) -> Result<(), Box<dyn Error>> {
    let before = kernel.checkpoint_json()?;
    let error = kernel
        .ingest_server_frame(bytes)
        .expect_err("refused resume frame");
    assert_eq!(kernel.checkpoint_json()?, before);
    steps.push(json!({ "operation": "server_frame_error", "input": bytes,
        "expected_error": error.code(), "expected_checkpoint": before }));
    Ok(())
}
