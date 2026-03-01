// Summarizes a benchmark directory into results.json and results.md.
// Usage: node report.mjs <dir>
import fs from 'node:fs';

const dir = process.argv[2];
const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
};
const mean = (values) => values.reduce((a, b) => a + b, 0) / values.length;
const round = (value, digits = 1) => Number(value.toFixed(digits));
const lines = (file) =>
  fs.existsSync(file) ? fs.readFileSync(file, 'utf8').trim().split('\n').filter(Boolean) : [];

function samples(app, scenario) {
  const rows = lines(`${dir}/${app}-${scenario}.samples.jsonl`).map((line) => JSON.parse(line));
  if (rows.length === 0) return null;
  return {
    seconds: rows.length,
    cpu_percent: round(mean(rows.map((row) => row.cpu))),
    rss_mib: round(mean(rows.map((row) => row.rss_mib))),
    pss_mib: round(mean(rows.map((row) => row.pss_mib))),
    threads: round(mean(rows.map((row) => row.threads))),
    processes: Math.max(...rows.map((row) => row.processes)),
  };
}

// Frames the compositor received per whole second, from the recording's
// frame timestamps. The first and last second are partial and skipped.
function framesPerSecond(app) {
  const times = lines(`${dir}/${app}-vals.frames.txt`).map((line) => Number.parseFloat(line));
  if (times.length < 2) return null;
  const counts = new Map();
  for (const time of times) counts.set(Math.floor(time), (counts.get(Math.floor(time)) ?? 0) + 1);
  const last = Math.floor(times.at(-1));
  const whole = [];
  for (let second = 1; second < last; second++) whole.push(counts.get(second) ?? 0);
  return whole.length ? { median: median(whole), min: Math.min(...whole), max: Math.max(...whole) } : null;
}

const results = { environment: JSON.parse(fs.readFileSync(`${dir}/environment.json`, 'utf8')) };
for (const app of ['wine', 'rfp']) {
  const startups = lines(`${dir}/${app}-startup.txt`).map(Number);
  results[app] = {
    startup_ms: { runs: startups, median: startups.length ? median(startups) : null },
    idle: samples(app, 'idle'),
    play: samples(app, 'play'),
    vals: samples(app, 'vals'),
    vals_fps: framesPerSecond(app),
  };
}
fs.writeFileSync(`${dir}/results.json`, `${JSON.stringify(results, null, 2)}\n`);

const { wine, rfp } = results;
const cell = (value, unit) => (value == null ? 'n/a' : `${value}${unit}`);
const row = (label, pick, unit) => `| ${label} | ${cell(pick(wine), unit)} | ${cell(pick(rfp), unit)} |`;
const md = [
  '| | MultiFunPlayer (Wine) | RustyFunPlayer |',
  '|---|---:|---:|',
  row('Startup to window (median)', (r) => r.startup_ms.median && round(r.startup_ms.median / 1000, 2), ' s'),
  row('CPU, idle', (r) => r.idle?.cpu_percent, ' %'),
  row('CPU, 6-axis playback', (r) => r.play?.cpu_percent, ' %'),
  row('CPU, playback with Axis Values open', (r) => r.vals?.cpu_percent, ' %'),
  row('Memory, idle (PSS)', (r) => r.idle?.pss_mib, ' MiB'),
  row('Memory, playback (PSS)', (r) => r.play?.pss_mib, ' MiB'),
  row('Threads, idle', (r) => r.idle?.threads, ''),
  row('Processes', (r) => r.idle?.processes, ''),
  row('Axis Values frame rate (median)', (r) => r.vals_fps?.median, ' fps'),
].join('\n');
fs.writeFileSync(`${dir}/results.md`, `${md}\n`);
console.log(md);
console.log(`\n${JSON.stringify(results.environment)}`);
