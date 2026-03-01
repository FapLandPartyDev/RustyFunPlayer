// Writes the three benchmark profiles from the MultiFunPlayer 1.32.1 default
// profile. Both apps read the same files: MultiFunPlayer directly and
// RustyFunPlayer through its profile import.
// Usage: node profiles.mjs <base-profile.json> <out-dir> <ofs-port>
import fs from 'node:fs';

const [base, out, port] = process.argv.slice(2);
const profile = (change) => {
  const value = JSON.parse(fs.readFileSync(base, 'utf8'));
  change(value);
  return `${JSON.stringify(value, null, 2)}\n`;
};
const ofs = (value) => {
  value.MediaSource.Items = ['OFS'];
  value.MediaSource.ActiveItem = 'OFS';
  value.MediaSource.OFS.AutoConnectEnabled = true;
  value.MediaSource.OFS.Uri = `ws://127.0.0.1:${port}/ofs`;
};
fs.writeFileSync(`${out}/idle.json`, profile(() => {}));
fs.writeFileSync(`${out}/play.json`, profile(ofs));
fs.writeFileSync(
  `${out}/vals.json`,
  profile((value) => {
    ofs(value);
    value.Script.ValuesContentVisible = true;
  }),
);
