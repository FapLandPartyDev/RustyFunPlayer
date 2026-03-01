import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import * as upstream from '@eroscripts/osr-emu';

interface Firmware {
  readonly axes: Record<string, number>;
  write(data: string): unknown;
  destroy(): void;
}

type FirmwareConstructor = new (target: undefined, options: { model: 'SR6' }) => Firmware;

// The pinned package has a CommonJS/ESM wrapper; resolve it without modifying its implementation.
function firmwareConstructor(exports: unknown): FirmwareConstructor {
  for (let depth = 0; depth < 4; depth++) {
    if (typeof exports === 'function') return exports as FirmwareConstructor;
    assert(exports && typeof exports === 'object', 'Upstream emulator export is missing');
    const object = exports as Record<string, unknown>;
    if (typeof object.OSREmulator === 'function') return object.OSREmulator as FirmwareConstructor;
    exports = object.default;
  }
  throw new Error('Cannot resolve the pinned upstream emulator constructor');
}

const filename = process.argv[2];
assert(filename, 'Usage: npm run verify -- CAPTURE.jsonl');
const live = process.argv[3] === '--live';
const scenario = /^serial-p([34])-(device|offload)\.jsonl$/.exec(path.basename(filename));
assert(live || scenario, 'Capture filename must identify its precision and interval mode');
const precision = scenario?.[1];
const mode = scenario?.[2];
const fixtures = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../../parity/fixtures',
);
const frames = live
  ? undefined
  : (JSON.parse(fs.readFileSync(path.join(fixtures, `upstream-wire-${precision}.json`), 'utf8'))
      .NativeSerial as { Device: string; Offload: string }[] | undefined);
if (!live)
  assert(Array.isArray(frames) && frames.length === 30, 'Missing untouched-upstream serial oracle');
const packets = fs.readFileSync(filename, 'utf8').split('\n').filter(Boolean);
if (frames)
  assert.equal(packets.length, frames.length, 'Expected the complete changing script sequence');
else assert(packets.length > 10, 'Expected actual changing desktop playback frames');
const Emulator = firmwareConstructor(upstream);
const emulator = new Emulator(undefined, { model: 'SR6' });
const expected = new Map<string, number>();
const completion = new Map<string, number>();
const axes = ['L0', 'L1', 'L2', 'R0', 'R1', 'R2'];
const started = performance.now();
let commands = 0;
let changedTarget = false;
let firstTime: number | undefined;
let previousTime = -Infinity;

try {
  for (const [index, line] of packets.entries()) {
    const packet = JSON.parse(line) as Record<string, unknown>;
    assert(typeof packet.time === 'number' && Number.isFinite(packet.time));
    assert(typeof packet.data === 'string');
    if (frames)
      assert.equal(
        packet.data,
        frames[index][mode === 'device' ? 'Device' : 'Offload'],
        `Serial frame ${index} differs from original interpolation and TCode formatting`,
      );
    assert(packet.time >= previousTime, 'Serial capture timestamps must be monotonic');
    previousTime = packet.time;
    firstTime ??= packet.time;
    const wait = (packet.time - firstTime) * 1000 - (performance.now() - started);
    if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait));
    assert(packet.data.endsWith('\n'), 'TCode packet must be newline terminated');
    for (const command of packet.data.trim().split(/\s+/)) {
      const match = /^([LR][012])(\d{3,4})(?:I(\d+))?$/.exec(command);
      assert(match, `Malformed serial command: ${command}`);
      const [, axis, raw, interval] = match;
      const value = Number(raw) / (10 ** raw.length - 1);
      assert(value >= 0.199 && value <= 0.801, `Output exceeded the configured range: ${value}`);
      // Firmware scales three-digit TCode by padding to four digits, then divides by 10000.
      const target = Number(raw.padEnd(4, '0')) / 10000;
      const previousTarget = expected.get(axis);
      if (previousTarget !== undefined && target !== previousTarget) changedTarget = true;
      expected.set(axis, target);
      const duration = Number(interval ?? 0);
      assert(duration <= 2_147_483_647, 'Interval exceeds the native signed 32-bit wire range');
      completion.set(axis, performance.now() + duration);
      commands++;
    }
    emulator.write(packet.data);
  }
  if (!live) assert.equal(commands, 180, 'Expected thirty frames on six axes');
  else {
    assert(commands > 30, 'Expected multiple desktop motion frames');
    assert(changedTarget, 'No axis target changed during live playback');
  }
  assert.deepEqual([...expected.keys()].sort(), axes, 'Every configured axis must be exercised');
  const settledAt = Math.max(performance.now() + 500, ...completion.values()) + 100;
  while (performance.now() < settledAt) {
    await new Promise((resolve) =>
      setTimeout(resolve, Math.min(60_000, settledAt - performance.now())),
    );
  }
  for (const [axis, target] of expected) {
    assert.equal(emulator.axes[axis], target, `${axis} did not reach its last wire target`);
  }
  console.log(
    `PASS independent SR6 emulator: ${commands} serial commands; six axes reached exact targets`,
  );
} finally {
  emulator.destroy();
}
