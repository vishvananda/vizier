from io import BytesIO
import json
import unittest

from mtg_compliance.protocol import (
    ProtocolError,
    read_case,
    read_ready,
    read_result,
    write_case,
    write_ready,
    write_result,
)


class ChunkedReader:
    def __init__(self, data: bytes, chunk: int) -> None:
        self.stream = BytesIO(data)
        self.chunk = chunk

    def read(self, length: int = -1) -> bytes:
        if length < 0:
            length = self.chunk
        return self.stream.read(min(length, self.chunk))


class ProtocolTests(unittest.TestCase):
    def test_ready_survives_each_chunk_size(self) -> None:
        metadata = {"protocol": 2, "batch": True}
        encoded = BytesIO()
        write_ready(encoded, metadata)
        for chunk in range(1, len(encoded.getvalue()) + 1):
            with self.subTest(chunk=chunk):
                ready = read_ready(ChunkedReader(encoded.getvalue(), chunk), 4096, 65536)
                self.assertEqual(ready.metadata, metadata)

    def test_case_and_result_round_trip(self) -> None:
        case_bytes = BytesIO()
        write_case(case_bytes, 12, b"case bytes")
        self.assertEqual(read_case(BytesIO(case_bytes.getvalue()), 4096, 100), (12, b"case bytes"))

        result_bytes = BytesIO()
        write_result(result_bytes, 12, 1, b"illegal")
        result = read_result(BytesIO(result_bytes.getvalue()), 4096, 100)
        self.assertEqual((result.request_id, result.result_code, result.payload), (12, 1, b"illegal"))

    def test_truncated_payload_fails(self) -> None:
        with self.assertRaisesRegex(ProtocolError, "unexpected EOF"):
            read_result(BytesIO(b"RESULT 1 0 10\nshort\n"), 4096, 100)

    def test_invalid_result_code_fails(self) -> None:
        with self.assertRaisesRegex(ProtocolError, "outside"):
            read_result(BytesIO(b"RESULT 1 9 0\n\n"), 4096, 100)

    def test_metadata_must_be_object(self) -> None:
        payload = json.dumps([]).encode()
        frame = b"READY 2 " + str(len(payload)).encode() + b"\n" + payload + b"\n"
        with self.assertRaisesRegex(ProtocolError, "JSON object"):
            read_ready(BytesIO(frame), 4096, 65536)


if __name__ == "__main__":
    unittest.main()
