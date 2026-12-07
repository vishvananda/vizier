use std::io::Cursor;

use super::*;

#[test]
fn results_preserve_request_ids_bytes_and_continue_after_refusal() {
    let mut reader = Cursor::new(b"MTCB 2\nCASE 7 3\nbad\nCASE 9 4\ngood\n");
    let mut output = Vec::new();
    let mut cases = Vec::new();
    run_batch(&mut reader, &mut output, b"{}", |payload| {
        cases.push(payload.to_vec());
        AdapterResult {
            code: u8::from(payload == b"bad"),
            output: payload.to_vec(),
        }
    })
    .unwrap();
    assert_eq!(cases, [b"bad".to_vec(), b"good".to_vec()]);
    assert_eq!(
        output,
        b"READY 2 2\n{}\nRESULT 7 1 3\nbad\nRESULT 9 0 4\ngood\n"
    );
}

#[test]
fn invalid_frames_never_execute_a_payload() {
    for input in [
        b"".as_slice(),
        b"MTCB 1\n",
        b"MTCB 2",
        b"MTCB 2\nBAD 1 0\n",
        b"MTCB 2\nCASE -1 0\n",
        b"MTCB 2\nCASE 1 -1\n",
        b"MTCB 2\nCASE 1 1048577\n",
        b"MTCB 2\nCASE 1 2\nx",
        b"MTCB 2\nCASE 1 1\nx!",
        b"MTCB 2\nCASE \xff 0\n",
    ] {
        let mut called = false;
        assert!(
            run_batch(&mut Cursor::new(input), &mut Vec::new(), b"{}", |_| {
                called = true;
                AdapterResult {
                    code: 0,
                    output: Vec::new(),
                }
            })
            .is_err(),
            "{input:?}"
        );
        assert!(!called);
    }
}

#[test]
fn oversized_headers_stop_reading_at_the_bound() {
    let mut reader = Cursor::new(vec![b'x'; MAXIMUM_HEADER_BYTES * 10]);
    assert!(matches!(
        run_batch(&mut reader, &mut Vec::new(), b"{}", |_| unreachable!()),
        Err(BatchError::Invalid(_))
    ));
    assert_eq!(reader.position(), (MAXIMUM_HEADER_BYTES + 1) as u64);
}

#[test]
fn output_failures_retain_the_transport_error() {
    let mut output: &mut [u8] = &mut [];
    let error = run_batch(
        &mut Cursor::new(b"MTCB 2\n"),
        &mut output,
        b"{}",
        |_| unreachable!(),
    )
    .unwrap_err();
    let BatchError::Io { operation, source } = error else {
        panic!("transport error");
    };
    assert_eq!(operation, "write batch frame header");
    assert_eq!(source.kind(), io::ErrorKind::WriteZero);
}
