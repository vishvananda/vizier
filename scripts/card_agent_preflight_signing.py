"""Executor-held Ed25519 keys using the provisioned OpenSSL implementation.

Private keys are generated into memory and sent over a private inherited pipe
for signing. Only public keys, message digests and signatures reach files or the
coordinator. There is no model-facing arbitrary-signing operation.
"""

import base64
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile


DOMAIN = b'vizier-card-preflight-bundle-v1\0'
ED25519_SPKI = bytes.fromhex('302a300506032b6570032100')


def run(arguments, **options):
    return subprocess.run(('openssl', *arguments), capture_output=True, timeout=30, **options)


def require_public(value):
    if not isinstance(value, str):
        raise ValueError('preflight producer needs an Ed25519 public key')
    lines = value.strip().splitlines()
    if not lines or lines[0] != '-----BEGIN PUBLIC KEY-----' or lines[-1] != '-----END PUBLIC KEY-----':
        raise ValueError('preflight producer needs an Ed25519 public key')
    try:
        der = base64.b64decode(''.join(lines[1:-1]), validate=True)
    except ValueError as error:
        raise ValueError('malformed preflight public key') from error
    if len(der) != len(ED25519_SPKI) + 32 or not der.startswith(ED25519_SPKI):
        raise ValueError('preflight producer needs an Ed25519 public key')
    return value


def generate():
    private = run(('genpkey', '-algorithm', 'ed25519'), check=True).stdout
    public = run(('pkey', '-pubout'), input=private, check=True).stdout.decode()
    require_public(public)
    # Verify the complete host capability before starting a model or a build.
    probe = sign(b'producer initialization', private)
    verify(b'producer initialization', probe, public)
    return private, public


def message(value):
    return DOMAIN + hashlib.sha256(value).digest()


def sign(value, private):
    with tempfile.TemporaryDirectory(prefix='vizier-preflight-sign-') as directory:
        path = Path(directory) / 'message'
        path.write_bytes(message(value))
        read, write = os.pipe()
        try:
            # Ed25519 PKCS8 keys are small; never put the secret in argv, a
            # request, an environment variable, or an on-disk key file.
            os.write(write, private)
            os.close(write)
            write = None
            result = run(('pkeyutl', '-sign', '-rawin', '-inkey', f'/dev/fd/{read}', '-in', str(path)),
                         pass_fds=(read,), check=True)
        finally:
            os.close(read)
            if write is not None:
                os.close(write)
    if len(result.stdout) != 64:
        raise ValueError('preflight producer returned an invalid Ed25519 signature')
    return base64.b64encode(result.stdout).decode()


def verify(value, signature, public):
    require_public(public)
    try:
        signature = base64.b64decode(signature, validate=True)
    except (ValueError, TypeError) as error:
        raise ValueError('invalid preflight producer signature') from error
    if len(signature) != 64:
        raise ValueError('invalid preflight producer signature')
    with tempfile.TemporaryDirectory(prefix='vizier-preflight-verify-') as directory:
        root = Path(directory)
        (root / 'message').write_bytes(message(value))
        (root / 'public.pem').write_text(public)
        (root / 'signature').write_bytes(signature)
        checked = run(('pkeyutl', '-verify', '-rawin', '-pubin', '-inkey', str(root / 'public.pem'),
                       '-sigfile', str(root / 'signature'), '-in', str(root / 'message')))
    if checked.returncode:
        raise ValueError('preflight evidence lacks the registered producer signature')
