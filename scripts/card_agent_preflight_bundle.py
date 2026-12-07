"""Lossless, authenticated transport of an executor's completed preflight.

Only the worker-owned executor calls create after running the checks itself.
The signing key stays in that executor, never in a request, report or archive.
Authenticating an archive is distinct from accepting its current batch authority.
"""

from collections import Counter
from contextlib import contextmanager
import hashlib
import io
import json
import os
from pathlib import Path
import re
import stat
import tarfile

import card_agent_integrator_attestation as attestation
import card_agent_reports as reports
import card_agent_preflight_signing as signing


CONTRACT = 'card-integrator-preflight-bundle-v1'
SHA256 = re.compile('[0-9a-f]{64}')
TOKEN = re.compile('integrator-[0-9a-f]{32}')


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':')).encode()


def descriptors(value):
    found = {}
    def visit(item):
        if isinstance(item, dict):
            path, digest = item.get('path'), item.get('sha256')
            if isinstance(path, str) and isinstance(digest, str):
                if not Path(path).is_absolute() or not SHA256.fullmatch(digest):
                    raise ValueError('preflight evidence needs absolute paths and exact digests')
                if path in found and found[path] != digest:
                    raise ValueError('preflight gives two digests for one retained file')
                found[path] = digest
            for child in item.values():
                visit(child)
        elif isinstance(item, list):
            for child in item:
                visit(child)
    visit(value)
    return found


def require_groups(receipt, groups):
    """Each recorded command must have completed in an owned stopped group."""
    # Vocabulary preparation belongs to the authority host; its final refresh
    # is an in-process exact artifact write checked by verify_refresh.
    normalization = [] if receipt.get('vocabulary') else receipt['normalization']
    expected = Counter(tuple(step['command']) for step in normalization + receipt['validation']['checks'])
    if (not groups or any(not isinstance(group, dict) or group.get('stopped') is not True
                         or type(group.get('pgid')) is not int or group['pgid'] <= 0
                         or not isinstance(group.get('command'), list) for group in groups)):
        raise ValueError('preflight producer lacks complete stopped process evidence')
    actual = Counter(tuple(group['command']) for group in groups)
    if expected - actual:
        raise ValueError('preflight commands lack executor-owned process evidence')


@contextmanager
def regular_file(path):
    path = Path(path)
    if path.resolve() != path or not path.is_file():
        raise ValueError('preflight evidence must not traverse symlinks')
    descriptor = os.open(path, os.O_RDONLY | getattr(os, 'O_NOFOLLOW', 0))
    with os.fdopen(descriptor, 'rb') as stream:
        if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
            raise ValueError('preflight evidence must be a regular file')
        yield stream


def regular_bytes(path):
    with regular_file(path) as stream:
        return stream.read()


class HashedReader:
    """Check the bytes actually written to the archive without retaining them in RAM."""
    def __init__(self, stream):
        self.stream = stream
        self.hashed = hashlib.sha256()

    def read(self, size=-1):
        data = self.stream.read(size)
        self.hashed.update(data)
        return data


def create(result_path, request, root, report, producer, key, groups, destination):
    """Called with the actual runner result, not an arbitrary model receipt."""
    if not isinstance(producer, str) or not TOKEN.fullmatch(producer):
        raise ValueError('preflight bundle requires an exact producer token')
    if Path(result_path).is_symlink():
        raise ValueError('preflight result must not be a symlink')
    result_path = Path(result_path).resolve(strict=True)
    raw_result = regular_bytes(result_path)
    result = json.loads(raw_result)
    proof = attestation.inspect(result_path, request, root, report,
                                vocabulary_refresh=result.get('binding', {}).get('vocabulary_refresh'))
    require_groups(result['receipt'], groups)
    remote_files = descriptors(result['receipt'].get('vocabulary', {}).get('authority', {}))
    files, objects = {}, {}
    for name, digest in {**descriptors(result), str(result_path): proof['preflight_sha256']}.items():
        if name in remote_files:
            if remote_files[name] != digest:
                raise ValueError('delegated vocabulary evidence changed')
            continue
        with regular_file(name) as stream:
            size = os.fstat(stream.fileno()).st_size
            if hashlib.file_digest(stream, 'sha256').hexdigest() != digest:
                raise ValueError('preflight evidence changed before export: ' + name)
        if digest in objects and objects[digest][1] != size:
            raise ValueError('preflight object has conflicting sizes')
        objects[digest] = (name, size)
        files[name] = {'sha256': digest, 'bytes': size}
    manifest = {'contract': CONTRACT, 'producer': producer, 'attestation': proof,
                'result_path': str(result_path), 'files': files, 'remote_files': remote_files, 'groups': groups}
    envelope = {'manifest': manifest, 'signature': signing.sign(encoded(manifest), key)}
    destination = Path(destination)
    if destination.resolve() != destination or destination.is_symlink():
        raise ValueError('preflight archive needs a private regular destination')
    # Exclusive creation preserves completed evidence across transport retries.
    with destination.open('xb') as stream, tarfile.open(fileobj=stream, mode='w|') as archive:
        data = encoded(envelope)
        member = tarfile.TarInfo('manifest.json')
        member.size, member.mode = len(data), 0o600
        archive.addfile(member, io.BytesIO(data))
        for digest, (name, size) in sorted(objects.items()):
            member = tarfile.TarInfo('objects/' + digest)
            member.size, member.mode = size, 0o600
            with regular_file(name) as source:
                reader = HashedReader(source)
                archive.addfile(member, reader)
                if source.read(1) or reader.hashed.hexdigest() != digest:
                    raise ValueError('preflight evidence changed during export: ' + name)
    return {'archive': reports.describe(destination), 'producer': producer,
            'attestation': proof, 'bytes': destination.stat().st_size}


def header(archive):
    member = archive.next()
    if member is None or member.name != 'manifest.json' or not member.isfile():
        raise ValueError('preflight archive must start with its signed manifest')
    with archive.extractfile(member) as stream:
        value = json.load(stream)
    manifest = value.get('manifest')
    if (set(value) != {'manifest', 'signature'} or not isinstance(manifest, dict)
            or set(manifest) != {'contract', 'producer', 'attestation', 'result_path', 'files', 'remote_files', 'groups'}
            or manifest['contract'] != CONTRACT or not TOKEN.fullmatch(manifest['producer'])
            or not isinstance(manifest['files'], dict)
            or not isinstance(value['signature'], str)):
        raise ValueError('unknown preflight producer envelope')
    return value


def producer(path):
    """Routing hint only. No authority until read verifies the signature."""
    return envelope(path)['manifest']['producer']


def envelope(path):
    """Read the transport header without granting it authority."""
    with tarfile.open(path, 'r|') as archive:
        return header(archive)


def remap(value, paths):
    if isinstance(value, dict):
        return {key: remap(child, paths) for key, child in value.items()}
    if isinstance(value, list):
        return [remap(child, paths) for child in value]
    return paths.get(value, value) if isinstance(value, str) else value


def read(path, key, destination, *, remote_files=None):
    """Verify every byte and import only content-addressed regular files.

    Never extract a caller's archive path. No truncation or tail-only evidence;
    the signed inventory declares the complete size of each required object.
    """
    destination = Path(destination).absolute()
    if destination.resolve() != destination:
        raise ValueError('preflight import must not traverse symlinks')
    with tarfile.open(path, 'r|') as archive:
        envelope = header(archive)
        manifest = envelope['manifest']
        signing.verify(encoded(manifest), envelope['signature'], key)
        if manifest['remote_files'] != (remote_files or {}):
            raise ValueError('delegated preflight evidence differs from current vocabulary authority')
        for name, digest in manifest['remote_files'].items():
            if hashlib.sha256(regular_bytes(name)).hexdigest() != digest:
                raise ValueError('authority-host preflight evidence changed')
        expected = {}
        for name, descriptor in manifest['files'].items():
            if (not isinstance(name, str) or not Path(name).is_absolute()
                    or not isinstance(descriptor, dict) or set(descriptor) != {'sha256', 'bytes'}
                    or not isinstance(descriptor['sha256'], str) or not SHA256.fullmatch(descriptor['sha256'])
                    or type(descriptor['bytes']) is not int or descriptor['bytes'] < 0):
                raise ValueError('invalid signed preflight file inventory')
            digest, size = descriptor['sha256'], descriptor['bytes']
            if digest in expected and expected[digest] != size:
                raise ValueError('preflight object has conflicting sizes')
            expected[digest] = size
        if manifest['result_path'] not in manifest['files']:
            raise ValueError('preflight result missing from its inventory')
        destination.mkdir(parents=True, exist_ok=False, mode=0o700)
        seen = set()
        while member := archive.next():
            digest = member.name.removeprefix('objects/')
            if (member.name != 'objects/' + digest or digest not in expected or digest in seen
                    or not member.isfile() or member.size != expected[digest]):
                raise ValueError('unexpected, duplicate or non-regular preflight archive member')
            with archive.extractfile(member) as stream, (destination / digest).open('xb') as output:
                hashed = hashlib.sha256()
                while data := stream.read(1024 * 1024):
                    hashed.update(data)
                    output.write(data)
            if hashed.hexdigest() != digest:
                raise ValueError('preflight object differs from its signed digest')
            seen.add(digest)
        if seen != set(expected):
            raise ValueError('preflight archive omitted signed evidence')
    paths = {}
    for name, item in manifest['files'].items():
        source = destination / item['sha256']
        local = destination / (item['sha256'] + Path(name).suffix)
        if local != source and not local.exists():
            os.link(source, local)
        paths[name] = str(local)
    raw_result = regular_bytes(paths[manifest['result_path']])
    if hashlib.sha256(raw_result).hexdigest() != manifest['attestation']['preflight_sha256']:
        raise ValueError('preflight result differs from its signed attestation')
    result = remap(json.loads(raw_result), paths)
    require_groups(result['receipt'], remap(manifest['groups'], paths))
    return {'envelope': envelope, 'paths': paths, 'result': result,
            'archive': reports.describe(Path(path)), 'directory': str(destination)}
