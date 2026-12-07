"""Optional shared model slot for the trusted local repair dispatcher.

The SSH transport is the trusted operator boundary. A model's response never
supplies process-stop evidence. Retain unresolved reservation/release intents.
"""

import json
from pathlib import Path
import platform
import re
import shlex
import subprocess
import uuid

import card_agent_repair_watch_store as store
from card_agent_paths import ROOT

PENDING = 'fleet_pending_reservation'
RELEASE = 'fleet_pending_release'
REMOTE = '''
import json,sys,subprocess
from pathlib import Path
from contextlib import closing
repo,pin,database,operation,raw=sys.argv[1:]
if subprocess.check_output(['git','-C',repo,'rev-parse','HEAD'],text=True).strip()!=pin:
    raise ValueError('fleet executor differs from configured pin')
if not Path(database).is_file():
    raise ValueError('fleet coordinator unavailable')
sys.path.insert(0,str(Path(repo)/'scripts'))
import card_agent_store as store
import card_agent_fleet_resources as fleet
value=json.loads(raw)
with closing(store.connect(Path(database))) as db,db:
    db.execute('BEGIN IMMEDIATE')
    if operation=='reserve':
        authority=db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()[0]
        old=fleet.records(db).get(value['token'])
        if not old and not fleet.available(db,fleet.SUPERVISOR,authority=authority):
            result={'status':'held','reason':'another supervisor turn holds the supervisor slot'}
        else:
            result={'status':'reserved','reservation':fleet.reserve(db,value['token'],value['owner'],
                old['reservation']['resources'] if old else fleet.SUPERVISOR,authority=authority)}
    elif operation=='release':
        result={'status':'released','receipt':fleet.release(db,value['token'],value['owner'],value['quiescence'])}
    else:
        raise ValueError('unknown fleet operation')
print(json.dumps(result))
'''


def configuration(config):
    value = config.get('fleet')
    if value is None:
        return None
    if (not isinstance(value, dict) or set(value) != {'worktree', 'executor_commit'}
            or not isinstance(value['worktree'], str) or not Path(value['worktree']).is_absolute()
            or not isinstance(value['executor_commit'], str)
            or not re.fullmatch('[0-9a-f]{40}', value['executor_commit'])):
        raise ValueError('fleet requires an absolute workflow and exact executor pin')
    return value


def invoke(config, operation, value):
    cfg = configuration(config)
    command = ['python3', '-', cfg['worktree'], cfg['executor_commit'],
               config['database'], operation, json.dumps(value, sort_keys=True)]
    result = subprocess.run(['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5',
                             config['ssh'], shlex.join(command)], input=REMOTE,
                            capture_output=True, text=True, timeout=30, check=True)
    return json.loads(result.stdout)


def acquire(db, config, state):
    if configuration(config) is None:
        return None
    # Never acquire another slot while a previous process lacks release evidence.
    if store.setting(db, RELEASE):
        return {'status': 'held', 'reason': 'previous supervisor fleet release is unresolved'}
    saved = store.setting(db, PENDING)
    if saved is None:
        token = 'repair-' + uuid.uuid4().hex
        saved = {'token': token, 'directory': str(state/'turns'/token),
                 'owner': {'stage': 'repair-supervisor:'+str(state.resolve()),
                           'attempt': token, 'host': platform.node(),
                           'executor': subprocess.check_output(
                               ['git', '-C', str(ROOT), 'rev-parse', 'HEAD'], text=True).strip()}}
        with db:
            store.set_setting(db, PENDING, saved)
    # A timeout may follow a committed reservation. Retry this exact token.
    result = invoke(config, 'reserve', saved)
    if result.get('status') == 'held':
        return result
    expected = {'token': saved['token'], 'owner': saved['owner'], 'background': False}
    receipt = result.get('reservation', {})
    # A reservation committed before the supervisor had its own slot is retried under its old shape.
    if (result.get('status') != 'reserved' or any(receipt.get(k) != v for k, v in expected.items())
            or receipt.get('resources') not in ({'supervisor': 1}, {'model': 1, 'astra': 1})):
        raise ValueError('supervisor fleet reservation differs from its intent')
    return saved


def started(db, binding):
    if binding:
        # A crash after acquisition remains fenced until independent cleanup.
        store.set_setting(db, RELEASE, {**binding, 'quiescence': None})
        store.set_setting(db, PENDING, None)


def finish(db, config, binding, observation):
    if not binding:
        return
    proof = {'stopped': observation.get('stopped') is True,
             'evidence': json.dumps(observation, sort_keys=True)}
    saved = {**binding, 'quiescence': proof}
    with db:
        store.set_setting(db, RELEASE, saved)
    if not proof['stopped']:
        return
    retry_release(db, config)


def retry_release(db, config):
    saved = store.setting(db, RELEASE)
    if not saved or not (saved.get('quiescence') or {}).get('stopped'):
        return
    result = invoke(config, 'release', saved)
    expected = {k: saved[k] for k in ('token', 'owner', 'quiescence')}
    if result != {'status': 'released', 'receipt': expected}:
        raise ValueError('supervisor fleet release differs from retained process evidence')
    with db:
        store.set_setting(db, RELEASE, None)
        store.set_setting(db, 'fleet_wait', None)
