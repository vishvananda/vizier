"""Real OpenSSL signing keeps private keys off disk and out of evidence."""

import base64
import unittest

import card_agent_preflight_signing as signing


class SigningTests(unittest.TestCase):
    def test_signature_binds_exact_message_and_registered_public_key(self):
        private, public = signing.generate()
        signature = signing.sign(b'actual completed checks', private)
        signing.verify(b'actual completed checks', signature, public)
        self.assertEqual(len(base64.b64decode(signature)), 64)
        self.assertNotIn(private.decode(), signature + public)
        for message, key in ((b'forged success', public), (b'actual completed checks', signing.generate()[1])):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, 'registered producer signature'):
                signing.verify(message, signature, key)

    def test_invalid_key_and_signature_are_rejected_before_execution(self):
        for value in ('', 'private key', '-----BEGIN PUBLIC KEY-----\nbogus\n-----END PUBLIC KEY-----'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                signing.require_public(value)
        public = signing.generate()[1]
        for signature in ('', 'not base64', base64.b64encode(b'x' * 63).decode()):
            with self.subTest(signature=signature), self.assertRaisesRegex(ValueError, 'signature'):
                signing.verify(b'message', signature, public)


if __name__ == '__main__':
    unittest.main()
