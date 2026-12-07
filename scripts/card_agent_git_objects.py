"""Read exact committed proof files with batched Git object access."""

import hashlib
import os
import re
import subprocess
import tempfile

from card_agent_process import bounded_run


def regular_entries(root, commit, paths, *, executable=False):
    paths = tuple(dict.fromkeys(paths))
    if not paths:
        return {}
    output = bounded_run(('git', '--literal-pathspecs', 'ls-tree', '-z', '--full-tree', commit, '--', *paths),
                         cwd=root, stdout=subprocess.PIPE, check=True).stdout
    entries = {}
    modes = {b'100644', b'100755'} if executable else {b'100644'}
    for row in output.split(b'\0'):
        if not row:
            continue
        header, separator, name = row.partition(b'\t')
        fields = header.split()
        path = os.fsdecode(name)
        if (not separator or path not in paths or path in entries or len(fields) != 3
                or fields[0] not in modes or fields[1] != b'blob'
                or not re.fullmatch(b'[0-9a-f]{40}', fields[2])):
            raise ValueError('integration proof requires an existing regular file: ' + path)
        entries[path] = fields[2].decode()
    for path in paths:
        if path not in entries:
            raise ValueError('integration proof requires an existing regular file: ' + path)
    return entries


def decode_blobs(data, identities):
    result, position = {}, 0
    for identity in identities:
        end = data.find(b'\n', position)
        fields = data[position:end].split() if end >= 0 else []
        if (len(fields) != 3 or fields[0] != identity.encode()
                or fields[1] != b'blob' or not fields[2].isdigit()):
            raise ValueError('integration proof Git blob is missing or malformed: ' + identity)
        size = int(fields[2])
        position = end + 1
        if size > len(data) - position - 1 or data[position + size:position + size + 1] != b'\n':
            raise ValueError('integration proof Git blob is truncated: ' + identity)
        content = data[position:position + size]
        actual = hashlib.sha1(b'blob ' + str(size).encode() + b'\0' + content).hexdigest()
        if actual != identity:
            raise ValueError('integration proof Git blob content differs from its identity: ' + identity)
        result[identity] = content
        position += size + 1
    if position != len(data):
        raise ValueError('integration proof Git blob response has unexpected trailing data')
    return result


def regular_many(root, commit, paths, *, executable=False):
    entries = regular_entries(root, commit, paths, executable=executable)
    identities = tuple(dict.fromkeys(entries.values()))
    if not identities:
        return {}
    with tempfile.TemporaryFile() as stream:
        stream.write(''.join(identity + '\n' for identity in identities).encode())
        stream.seek(0)
        output = bounded_run(('git', 'cat-file', '--batch'), cwd=root, stdin=stream,
                             stdout=subprocess.PIPE, check=True).stdout
    objects = decode_blobs(output, identities)
    return {path: objects[identity] for path, identity in entries.items()}
