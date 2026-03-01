// Samples CPU, RSS, PSS and threads once per second for every process whose
// environment contains <marker> (for example BENCH_APP=wine), so Wine's helper
// processes count towards MultiFunPlayer.
// Usage: node sample.mjs <marker> <seconds> <out.jsonl>
import fs from 'node:fs';

const [marker, seconds, out] = [process.argv[2], Number(process.argv[3]), process.argv[4]];
const ticksPerSecond = 100;
const read = (path) => {
  try {
    return fs.readFileSync(path, 'utf8');
  } catch {
    return null;
  }
};
const previous = new Map();
let last = performance.now();
let samples = 0;
const output = fs.openSync(out, 'w');

function tick() {
  const now = performance.now();
  let ticks = 0;
  let rss = 0;
  let pss = 0;
  let threads = 0;
  const names = [];
  for (const entry of fs.readdirSync('/proc')) {
    if (!/^\d+$/.test(entry) || Number(entry) === process.pid) continue;
    const environment = read(`/proc/${entry}/environ`);
    if (!environment || !environment.split('\0').includes(marker)) continue;
    const stat = read(`/proc/${entry}/stat`);
    if (!stat) continue;
    const fields = stat.slice(stat.lastIndexOf(')') + 2).split(' ');
    const total = Number(fields[11]) + Number(fields[12]);
    ticks += Math.max(0, total - (previous.get(entry) ?? total));
    previous.set(entry, total);
    const status = read(`/proc/${entry}/status`) ?? '';
    rss += Number(status.match(/VmRSS:\s+(\d+)/)?.[1] ?? 0);
    threads += Number(status.match(/Threads:\s+(\d+)/)?.[1] ?? 0);
    pss += Number((read(`/proc/${entry}/smaps_rollup`) ?? '').match(/^Pss:\s+(\d+)/m)?.[1] ?? 0);
    names.push(stat.slice(stat.indexOf('(') + 1, stat.lastIndexOf(')')));
  }
  // The first sample has no CPU baseline yet.
  if (samples > 0) {
    fs.writeSync(
      output,
      `${JSON.stringify({
        cpu: (ticks / ticksPerSecond / ((now - last) / 1000)) * 100,
        rss_mib: rss / 1024,
        pss_mib: pss / 1024,
        threads,
        processes: names.length,
        names,
      })}\n`,
    );
  }
  last = now;
  if (samples++ >= seconds) {
    fs.closeSync(output);
    process.exit(0);
  }
}
tick();
setInterval(tick, 1000);
