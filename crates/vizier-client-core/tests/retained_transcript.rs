use serde_json::Value;
use vizier_client_core::{ClientKernel, KernelOutput, UiIntent};

const TRANSCRIPT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/client-kernel/transcript-v1.json"
));

#[test]
fn retained_protocol_transcript_matches_native_kernel() {
    let transcript = serde_json::from_str::<Value>(TRANSCRIPT).expect("transcript");
    assert_eq!(transcript["version"], 1);
    let match_id = decode_hex(transcript["match_id"].as_str().expect("match ID"));
    let connection_id = decode_hex(transcript["connection_id"].as_str().expect("connection ID"));
    let command_nonce = decode_hex(transcript["command_nonce"].as_str().expect("command nonce"));
    let mut kernel = ClientKernel::new_browser(&match_id, &connection_id, &command_nonce)
        .expect("browser kernel");
    for step in transcript["steps"].as_array().expect("steps") {
        let operation = step["operation"].as_str().expect("operation");
        if operation == "server_frame_error" {
            let error = kernel
                .ingest_server_frame(&decode_hex(step["input"].as_str().expect("frame")))
                .expect_err("invalid retained frame");
            assert_eq!(
                error.code(),
                step["expected_error"].as_str().expect("expected error")
            );
            continue;
        }
        let output = match operation {
            "start" => kernel.start().expect("start"),
            "server_frame" => kernel
                .ingest_server_frame(&decode_hex(step["input"].as_str().expect("frame")))
                .expect("server frame"),
            "intent" => kernel
                .apply_intent(
                    serde_json::from_str::<UiIntent>(step["input"].as_str().expect("intent"))
                        .expect("intent JSON"),
                )
                .expect("intent"),
            "transport_closed" => kernel.transport_closed(),
            _ => panic!("unknown transcript operation: {operation}"),
        };
        assert!(!step["expected"].is_null(), "expected output");
        assert_output(operation, output, &step["expected"]);
    }
}

fn assert_output(operation: &str, output: KernelOutput, expected: &Value) {
    assert_eq!(
        serde_json::to_value(output).expect("output JSON"),
        *expected,
        "transcript operation {operation}"
    );
}

fn decode_hex(value: &str) -> Vec<u8> {
    assert!(value.len().is_multiple_of(2), "hex length");
    value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (digit(pair[0]) << 4) | digit(pair[1]))
        .collect()
}

const fn digit(value: u8) -> u8 {
    match value {
        b'0'..=b'9' => value - b'0',
        b'a'..=b'f' => value - b'a' + 10,
        _ => panic!("invalid hex"),
    }
}
