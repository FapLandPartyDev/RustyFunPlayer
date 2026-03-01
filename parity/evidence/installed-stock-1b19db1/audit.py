from hashlib import sha1, sha256
from pathlib import Path
import json
import math
import re
import sqlite3
import subprocess
import sys

lab, previous, db_path, root = map(Path, sys.argv[1:])
store = Path('/home/node/.nix-portable/nix/store')
commit = previous.joinpath('base.txt').read_text().strip()
source = store/'0i9qa9apmkwkrf8dynvkg606734kdf8n-source'
fixture = store/'83mdfmpc06jd7d212967idkyvdbim9cf-source'
package = store/'z7f6l8fqcwpr1a9zlb1fmwviy5f0qyjp-multifunplayer-0.1.0'
result = store/'r59pcr427nvysz4l0djqyxbrb9h7mmk8-vm-test-run-multifunplayer-native'
guest = store/'xg1grvaw8sglc3vpixzsnnn7gvc3minh-nixos-system-machine-test'
exe = package/'bin/.multifunplayer-wrapped'
wrapper = package/'bin/multifunplayer'
git_tree = subprocess.check_output(['git', 'ls-tree', '-r', '-z', commit], cwd=root)
tree = {}
for entry in git_tree.rstrip(b'\0').split(b'\0'):
    meta, relative = entry.split(b'\t', 1)
    mode, kind, digest = meta.decode().split()
    tree[relative.decode()] = (mode, kind, digest)


def product_source(name):
    file = Path(name)
    return (
        len(file.parts) == 1 and file.name in {'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'LICENSE.md'}
        or file.parts[0] in {'licenses', 'assets', 'vendor'}
        or file.parts[:2] == ('parity', 'fixtures')
        or file.parts[0] == 'crates' and (file.suffix == '.rs' or file.name == 'Cargo.toml')
        or name == 'crates/mfp-adapters/src/web/player.js'
    )


spec = (previous/'source/nix/integration-test.nix').read_text()
expected_fixtures = {
    k.removeprefix('tools/gui/')
    for k in re.findall(r'\.\./(tools/gui/[^\s\]]+)', spec[spec.index('smokeSource ='):spec.index('python =')])
}


def verify_files(source_dir, prefix, expected):
    files = {
        file.relative_to(source_dir).as_posix(): file
        for file in source_dir.rglob('*') if file.is_file()
    }
    assert files.keys() == expected, {
        'extra': list(files.keys() - expected),
        'missing': list(expected - files.keys())
    }
    for name, path in files.items():
        content = path.read_bytes()
        mode, kind, digest = tree[prefix + name]
        own = sha1(f'blob {len(content)}\0'.encode() + content).hexdigest()
        assert kind == 'blob' and digest == own and content == (previous/'source'/(prefix + name)).read_bytes(), name
        assert not path.is_symlink() and bool(path.stat().st_mode & 0o111) == (mode == '100755'), name
    return {
        'storePath': f'/nix/store/{source_dir.name}',
        'verifiedFiles': len(files),
        'manifestSha256': sha256(json.dumps(
            {name: tree[prefix + name] for name in sorted(files)},
            separators=(',', ':')
        ).encode()).hexdigest(),
    }


source_info = verify_files(source, '', {name for name in tree if product_source(name)})
fixture_info = verify_files(fixture, 'tools/gui/', expected_fixtures)
guest_path = Path(guest.joinpath('sw').readlink()).name
path = store/guest_path/'bin/multifunplayer'
assert str(path.readlink()) == f'/nix/store/{package.name}/bin/multifunplayer'
assert f'exec -a "$0" "/nix/store/{package.name}/bin/.multifunplayer-wrapped"' in wrapper.read_text()
assert exe.read_bytes()[:5] == b'\x7fELF\x02'
assert 'doCheck","1")' in (store/'fd89nz15lvvxxw4v8gpddhyc33m5ra1x-multifunplayer-0.1.0.drv').read_text()


def registered(receipt):
    path = f'/nix/store/{receipt.name}'
    with sqlite3.connect(f'file:{db_path}/db.sqlite?mode=ro', uri=True) as db:
        row = db.execute('SELECT hash, narSize, deriver FROM ValidPaths WHERE path = ?', (path,)).fetchone()
    assert row
    nar_size, nar_sha = lab.joinpath(receipt.name + '.nar.txt').read_text().split()
    assert row[:2] == (f'sha256:{nar_sha}', int(nar_size)), row
    return dict(path=path, hash=row[0], bytes=row[1], derivation=row[2])


mpc = result/'native-mpc/mfp-mpc-smoke'
marker = result/'native-marker-shortcuts/mfp-marker-shortcuts'
wayland = result/'native-keyboard-wayland/mfp-keyboard-wayland'
axes = ['L0', 'L1', 'L2', 'R0', 'R1', 'R2']
grammar = re.compile(r'([LR][0-2])(\d{4})I(\d+)')


def audit_serial(path, active_rotation=False):
    frames = [json.loads(line) for line in path.joinpath('serial-wire.jsonl').read_text().splitlines()]
    raw = path.joinpath('serial-wire.bin').read_bytes()
    assert ''.join(frame['data'] for frame in frames).encode() == raw
    readings = {axis: set() for axis in axes}
    durations = set()
    times = []
    for frame in frames:
        words = frame['data']
        assert words.endswith('\n') and words.count('\n') == 1 and '\r' not in words
        parsed = [grammar.fullmatch(word) for word in words.removesuffix('\n').split(' ')]
        assert all(parsed) and [m[1] for m in parsed] == axes
        for m in parsed:
            readings[m[1]].add(int(m[2]))
            durations.add(int(m[3]))
        times.append(frame['time'])
    assert min(readings['L0']) == 3200 and max(readings['L0']) == 6799
    assert all(readings[axis] == {5000} for axis in axes[1:3])
    if active_rotation:
        assert all(min(readings[axis]) >= 2000 and max(readings[axis]) <= 7999 for axis in axes[3:])
        assert all(len(readings[axis]) > 1 for axis in axes[3:])
    else:
        assert all(readings[axis] == {5000} for axis in axes[3:])
    assert all(map(math.isfinite, times)) and times == sorted(times)
    return {
        'frames': len(frames),
        'axisCommands': len(frames) * len(axes),
        'bytes': len(raw),
        'rawSha256': sha256(raw).hexdigest(),
        'jsonlSha256': sha256(path.joinpath('serial-wire.jsonl').read_bytes()).hexdigest(),
        'spanSeconds': times[-1] - times[0],
        'valueBounds': {axis: [min(readings[axis]), max(readings[axis])] for axis in axes},
        'durationMillisBounds': [min(durations), max(durations)],
        'witness3200': 3200 in readings['L0'],
        'witness4100': 4100 in readings['L0'],
        'witness6799': 6799 in readings['L0'],
    }


markers_expected = [16, 24, 5, 24, 25, 25, 14, 3]
marker_commands = [json.loads(line)['command'] for line in marker.joinpath('mpv-wire.jsonl').read_text().splitlines()]
seeks = [args[2] for args in marker_commands if args[:2] == ['set_property', 'time-pos']]
assert seeks == [f'{seek:.4f}' for seek in markers_expected], seeks
mpc_commands = json.loads(mpc.joinpath('mpc-commands.json').read_text())
assert mpc_commands == ['/command.html?wm_command=887', '/command.html?wm_command=888', '/command.html?wm_command=-1&position=00:00:21']
mpc_trace = audit_serial(mpc, active_rotation=True)
assert mpc_trace['witness4100']
marker_trace = audit_serial(marker)

receipt = json.loads(wayland.joinpath('dispatch/receipt.json').read_text())
actions = receipt['actions']
assert actions[:5] == ['ready', 'left', 'release', 'right', 'bare']
assert set(actions[5:-3]) == {'repeat'} and len(actions[5:-3]) >= 3
assert actions[-3:] == ['barrier', 'hold', 'bare']
assert 0 < receipt['leave_seconds_after_press'] < 6.5
saved = json.loads(wayland.joinpath('editor/saved-shortcuts.json').read_text())
assert saved[-1] == {
    'button': '65477,65508',
    'input_kind': 'keyboard',
    'trigger': {'kind': 'button_press'},
    'name': None,
    'enabled': True,
    'handle_repeating': False,
    'actions': [],
}

log = previous.joinpath('native-runtime-derivation.log').read_text()
assert log.count('> PASS ') == 3
assert 'checkPhase completed' in log and 'finished: cleanup' in log and not Path('/proc/40463').exists()
report = {
    'commit': commit,
    'package': registered(package),
    'result': registered(result),
    'guestSystem': '/nix/store/' + guest.name,
    'guestUid': 1000,
    'guestCleanupPid': 40463,
    'packageSource': source_info,
    'runtimeFixtures': fixture_info,
    'elfSha256': sha256(exe.read_bytes()).hexdigest(),
    'wrapperSha256': sha256(wrapper.read_bytes()).hexdigest(),
    'mpc': {**mpc_trace, 'httpCommands': mpc_commands},
    'marker': {**marker_trace, 'exactWireSeeks': seeks},
    'wayland': {**receipt, 'savedChord': saved[-1]['button'], 'holdTimeoutSeconds': 6.5},
}
lab.joinpath('provenance.json').write_text(json.dumps(report, indent=2) + '\n')
print(json.dumps(report, indent=2))
