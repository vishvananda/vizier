"""Stable systemd worker identity; raw ExecStart runtime fields are audit only."""

import json
import re
import subprocess

SERVICE = 'org.freedesktop.systemd1'


def bus(*command):
    result = subprocess.run(['busctl', '--user', '--json=short', '--no-pager', *command],
                            capture_output=True, text=True, check=True, timeout=10)
    if len(result.stdout.encode()) > 65536:
        raise ValueError('systemd property exceeds bounded identity size')
    return json.loads(result.stdout)


def stable_exec_start(unit):
    if not re.fullmatch(r'vizier-optimistic-(?:editor|implement|review)-[a-f0-9]{32}\.service', unit):
        raise ValueError('exact generated worker unit required')
    address = bus('call', SERVICE, '/org/freedesktop/systemd1', SERVICE+'.Manager', 'GetUnit', 's', unit)
    if (not isinstance(address, dict) or address.get('type') != 'o'
            or not isinstance(address.get('data'), list) or len(address['data']) != 1
            or not isinstance(address['data'][0], str)
            or not address['data'][0].startswith('/org/freedesktop/systemd1/unit/')):
        raise ValueError('systemd unit object identity unavailable')
    value = bus('get-property', SERVICE, address['data'][0], SERVICE+'.Service', 'ExecStart')
    if (not isinstance(value, dict) or value.get('type') != 'a(sasbttttuii)'
            or not isinstance(value.get('data'), list) or len(value['data']) != 1):
        raise ValueError('exact single structured ExecStart required')
    entry = value['data'][0]
    if (not isinstance(entry, list) or len(entry) != 10
            or not isinstance(entry[0], str) or not entry[0].startswith('/')
            or not isinstance(entry[1], list) or not entry[1]
            or any(not isinstance(v, str) or '\0' in v for v in entry[1])
            or entry[2] is not False or any(type(v) is not int for v in entry[3:])):
        raise ValueError('malformed structured ExecStart identity')
    return {'path':entry[0], 'argv':entry[1]}


def properties(unit):
    names = ('Id', 'LoadState', 'MainPID', 'ControlPID', 'InvocationID', 'ControlGroup',
             'ExecStart', 'KillMode', 'Delegate', 'Type', 'Restart', 'ActiveState', 'SubState')
    result = subprocess.run(['systemctl', '--user', 'show', unit,
                             '--property='+','.join(names)], capture_output=True, text=True, check=True, timeout=10)
    if len(result.stdout.encode()) > 65536:
        raise ValueError('unit properties exceed bounded identity size')
    parsed = {}
    for line in result.stdout.splitlines():
        key, separator, value = line.partition('=')
        if not separator or key not in names or key in parsed:
            raise ValueError('malformed or duplicate systemd property')
        parsed[key] = value
    if set(parsed) != set(names):
        raise ValueError('retained unit properties are missing')
    return parsed


def recovery_identity(intent, owned):
    unit = intent.get('unit')
    role = intent.get('role', 'implement')
    expected = {'vizier-optimistic-'+role+'-'+intent['token']+'.service'}
    if role == 'implement':
        expected.add('vizier-optimistic-editor-'+intent['token']+'.service')
    if unit != owned.get('unit') or unit not in expected:
        raise ValueError('registered unit identity changed')
    value = properties(unit)
    if (value['Id'] != unit or value['LoadState'] != 'loaded'
            or not re.fullmatch('[a-f0-9]{32}', owned.get('invocation_id',''))
            or value['InvocationID'] != owned['invocation_id']
            or value['ControlGroup'] not in ('', owned['control_group'])
            or value['ActiveState'] not in {'inactive','failed'} or value['SubState'] not in {'dead','failed'}
            or value['MainPID'] != '0' or value['ControlPID'] != '0'
            or value['KillMode'] != 'control-group' or value['Delegate'] != 'no'
            or value['Type'] != 'exec' or value['Restart'] != 'no'):
        raise ValueError('exact retained terminal nondelegated unit required')
    executable = stable_exec_start(unit)
    if executable != owned.get('executable') or executable != {'path':intent['argv'][0], 'argv':intent['argv']}:
        raise ValueError('retained unit executable or argv changed')
    # Exit timestamps/PID/status in raw ExecStart legitimately change when a
    # worker dies. Keep it in the registration audit; compare stable fields.
    return {k:v for k,v in value.items() if k != 'ExecStart'} | {'executable': executable}
