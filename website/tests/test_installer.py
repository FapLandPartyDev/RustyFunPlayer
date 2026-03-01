"""Offline installer checks; never download or install an actual application."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

INSTALLER = Path(__file__).resolve().parents[1] / 'src/install/install.sh'


class InstallerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.bin = self.root / 'bin'
        self.bin.mkdir()
        self.home = self.root / 'missing home % dollars$ quote" slash\\ tick` newline\n tab\t return\r'
        self.env = dict(os.environ, HOME=str(self.home),
                        XDG_DATA_HOME=str(self.home / 'custom data'),
                        PATH=f'{self.bin}:{os.environ["PATH"]}')
        self.mock('python3', 'echo "Installer must not call Python" >&2; exit 99')
        self.mock('uname', 'if [ "$1" = -s ]; then echo Linux; else echo "${TEST_ARCH:-x86_64}"; fi')
        self.mock('curl', '''
case "$*" in
  *releases/latest*) printf 'https://github.com/FapLandPartyDev/RustyFunPlayer/releases/tag/v1.2.3'; exit 0 ;;
esac
[ "${FAIL_DOWNLOAD:-0}" = 0 ] || exit 22
while [ "$#" -gt 0 ]; do
  if [ "$1" = --output ]; then shift; printf payload > "$1"; fi
  shift
done
''')
        self.mock('nix', 'printf "%s\\n" "$@" > "$HOME/nix-args"')
        self.mock('update-desktop-database', 'exit 1')

    def mock(self, name, body):
        path = self.bin / name
        path.write_text('#!/usr/bin/env bash\nset -eu\n' + body + '\n')
        path.chmod(0o755)

    def run_installer(self, mode='linux', **env):
        return subprocess.run(['bash', str(INSTALLER), mode],
                              env=dict(self.env, **env), capture_output=True, text=True)

    def test_linux_missing_directories_and_repeat(self):
        for _ in range(2):
            result = self.run_installer()
            self.assertEqual(result.returncode, 0, result.stderr)
        app = self.home / 'Applications/RustyFunPlayer.AppImage'
        self.assertEqual(app.read_text(), 'payload')
        self.assertTrue(os.access(app, os.X_OK))
        data = Path(self.env['XDG_DATA_HOME'])
        entry = (data / 'applications/io.github.faplandpartydev.RustyFunPlayer.desktop').read_text()
        self.assertIn('%%', entry)
        app_path = str(app)
        escaped = ''.join('\\' + c if c in '\\"`$' else c for c in app_path).replace('%', '%%')
        escaped = escaped.replace('\\', '\\\\').replace('\n', '\\n').replace('\r', '\\r').replace('\t', '\\t')
        self.assertIn(f'Exec="{escaped}"\n', entry)
        self.assertTrue((data / 'icons/hicolor/scalable/apps/io.github.faplandpartydev.RustyFunPlayer.svg').is_file())
        self.assertEqual(list(self.home.rglob('.rustyfunplayer.*')), [])

    def test_failed_download_preserves_existing_app(self):
        self.assertEqual(self.run_installer().returncode, 0)
        app = self.home / 'Applications/RustyFunPlayer.AppImage'
        app.write_text('old app')
        self.assertNotEqual(self.run_installer(FAIL_DOWNLOAD='1').returncode, 0)
        self.assertEqual(app.read_text(), 'old app')
        self.assertEqual(list(self.home.rglob('.rustyfunplayer.*')), [])

    def test_unsupported_arch_and_relative_data_path(self):
        self.assertNotEqual(self.run_installer(TEST_ARCH='riscv64').returncode, 0)
        self.assertNotEqual(self.run_installer(XDG_DATA_HOME='relative').returncode, 0)

    def test_oneliners_do_not_execute_failed_downloads(self):
        self.mock('curl', "exit 22")
        for mode in ('linux', 'nixos'):
            command = (INSTALLER.parent / f'{mode}.txt').read_text()
            result = subprocess.run(['bash', '-c', command], env=self.env,
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 22, result.stderr)

    def test_nixos_pins_release(self):
        self.home.mkdir()
        result = self.run_installer('nixos')
        self.assertEqual(result.returncode, 0, result.stderr)
        args = (self.home / 'nix-args').read_text().splitlines()
        self.assertEqual(args, ['--extra-experimental-features', 'nix-command flakes',
                                'profile', 'install', 'github:FapLandPartyDev/RustyFunPlayer/v1.2.3'])
        self.assertFalse((self.home / 'Applications').exists())


if __name__ == '__main__':
    unittest.main()
