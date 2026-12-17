/**
 * Verifies the compiled `flutter_app/web/pkg/` WASM bundle's `tonband` audio
 * time-stretch surface (`timeStretchInterleavedF32` and stateful streaming
 * `AudioStretchSession`):
 * - WASM v1 magic header + all required JS exports
 * - Streaming-vs-one-shot parity (`maxDiff < 1e-5`) across `0.25x..=4.0x` on
 *   mono, alternating-dominance stereo with `3200 Hz` crossover, and 5.1 (6ch)
 * - Lazy promotion out of unity `1.0x` bypass via `setSpeed()`
 * - Empty/double flush safety and loud rejection of invalid arguments
 *
 * Usage:
 *   tsc --target es2022 --module commonjs --skipLibCheck --outDir /tmp/filmic_wasm_ts scripts/verify_wasm_time_stretch.ts
 *   node /tmp/filmic_wasm_ts/verify_wasm_time_stretch.js
 */
export {};

declare function require(name: 'node:fs'): {
  readFileSync(path: string, enc: 'utf8'): string;
  readFileSync(path: string): Uint8Array<ArrayBuffer>;
};
declare function require(name: 'node:path'): {
  resolve(...segments: string[]): string;
};
declare const __dirname: string;
declare const process: { readonly argv: readonly string[]; cwd(): string };

interface WasmAudioStretchSession {
  setSpeed(speed: number): void;
  pushF32(input: Float32Array): Float32Array;
  flushF32(): Float32Array;
  free(): void;
}

interface WasmBindings {
  initSync(arg: { module: WebAssembly.Module }): void;
  timeStretchInterleavedF32(
    input: Float32Array,
    sampleRateHz: number,
    channels: number,
    speed: number,
  ): Float32Array;
  AudioStretchSession: new (
    sampleRateHz: number,
    channels: number,
    speed: number,
  ) => WasmAudioStretchSession;
  [key: string]: unknown;
}

const REQUIRED_EXPORTS: readonly string[] = [
  'computeScaledDimensions',
  'timeStretchInterleavedF32',
  'AudioStretchSession',
  'parseVideoTrimRangeJson',
  'gradeVideoRgbaFrame',
  'encodeRgba8ToBmp',
  'detectMp4LogTransfer',
];
const WASM_MAGIC: readonly number[] = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
const SAMPLE_RATE_HZ = 48_000;
const MAX_STREAM_PARITY_DIFF = 1.0e-5;
const STREAM_CHUNK_FRAMES = 3_333;
const TEST_SPEEDS: readonly number[] = [0.25, 0.5, 0.75, 1.5, 2.0, 4.0];

function assert(condition: boolean, message: string): void {
  if (!condition) {
    throw new Error(message);
  }
}

function assertThrows(fn: () => void, label: string): void {
  let threw = false;
  try {
    fn();
  } catch (err: unknown) {
    assert(err !== undefined, `${label} threw undefined`);
    threw = true;
  }
  assert(threw, `Expected error for ${label}`);
}

function synthesizeSignal(frames: number, channels: number): Float32Array {
  const out = new Float32Array(frames * channels);
  for (let f = 0; f < frames; f++) {
    const t = f / SAMPLE_RATE_HZ;
    const wobble = 0.08 * Math.sin(2.0 * Math.PI * 13.0 * t);
    const basePh = 2.0 * Math.PI * 440.0 * t;
    const xoverPh = 2.0 * Math.PI * 3_200.0 * t;
    for (let c = 0; c < channels; c++) {
      const amp = c % 2 === 0 ? 0.45 + wobble : 0.45 - wobble;
      out[f * channels + c] = amp * Math.sin(basePh + 0.7 * c) + 0.15 * Math.sin(xoverPh + 0.4 * c);
    }
  }
  return out;
}

function verifyStreamingParity(
  wb: WasmBindings,
  src: Float32Array,
  frames: number,
  channels: number,
  speed: number,
): void {
  const t0 = performance.now();
  const oneshot = wb.timeStretchInterleavedF32(src, SAMPLE_RATE_HZ, channels, speed);
  const elapsedMs = performance.now() - t0;

  const session = new wb.AudioStretchSession(SAMPLE_RATE_HZ, channels, speed);
  const parts: Float32Array[] = [];
  let total = 0;
  try {
    for (let pos = 0; pos < frames; pos += STREAM_CHUNK_FRAMES) {
      const end = Math.min(frames, pos + STREAM_CHUNK_FRAMES);
      const chunk = session.pushF32(src.subarray(pos * channels, end * channels));
      parts.push(chunk);
      total += chunk.length;
    }
    const tail = session.flushF32();
    parts.push(tail);
    total += tail.length;
    assert(session.flushF32().length === 0, `double flush non-empty at ${channels}ch ${speed}x`);
  } finally {
    session.free();
  }

  assert(
    total === oneshot.length,
    `length mismatch at ${channels}ch ${speed}x: ${total} vs ${oneshot.length}`,
  );
  let maxDiff = 0;
  let offset = 0;
  for (const part of parts) {
    for (let i = 0; i < part.length; i++) {
      const v = part[i];
      assert(Number.isFinite(v), `non-finite output at ${channels}ch ${speed}x index ${offset + i}`);
      const d = Math.abs(v - oneshot[offset + i]);
      if (d > maxDiff) maxDiff = d;
    }
    offset += part.length;
  }
  assert(
    maxDiff < MAX_STREAM_PARITY_DIFF,
    `stream parity diverged at ${channels}ch ${speed}x: maxDiff=${maxDiff}`,
  );
  const durationMs = (frames / SAMPLE_RATE_HZ) * 1_000.0;
  console.log(
    `WASM_OK ch=${channels} speed=${speed}x frames=${frames}->${total / channels} maxDiff=${maxDiff.toExponential(2)} elapsed=${elapsedMs.toFixed(1)}ms (${(durationMs / elapsedMs).toFixed(1)}x RT)`,
  );
}

const fs = require('node:fs');
const path = require('node:path');
const pkgDir = process.argv[2]
  ? path.resolve(process.argv[2])
  : path.resolve(process.cwd(), 'flutter_app/web/pkg');
const js = fs.readFileSync(path.resolve(pkgDir, 'filmic_engine.js'), 'utf8');
const wasmBytes = fs.readFileSync(path.resolve(pkgDir, 'filmic_engine_bg.wasm'));
for (let i = 0; i < WASM_MAGIC.length; i++) {
  assert(wasmBytes[i] === WASM_MAGIC[i], `invalid WASM v1 header byte ${i} (dir=${__dirname})`);
}

const loadBindings = new Function(`${js}\nreturn wasm_bindgen;`) as () => WasmBindings;
const wb = loadBindings();
wb.initSync({ module: new WebAssembly.Module(wasmBytes) });
for (const name of REQUIRED_EXPORTS) {
  assert(name in wb && wb[name] !== undefined, `missing required WASM export: ${name}`);
}

const stereoFrames = 24_000;
const stereo = synthesizeSignal(stereoFrames, 2);
for (const speed of TEST_SPEEDS) {
  verifyStreamingParity(wb, stereo, stereoFrames, 2, speed);
}
verifyStreamingParity(wb, synthesizeSignal(12_000, 1), 12_000, 1, 0.5);
verifyStreamingParity(wb, synthesizeSignal(8_000, 6), 8_000, 6, 1.5);

// Lazy promotion from unity 1.0x bypass via dynamic setSpeed().
const rampSession = new wb.AudioStretchSession(SAMPLE_RATE_HZ, 2, 1.0);
try {
  const halfSamples = (stereoFrames / 2) * 2;
  const p1 = rampSession.pushF32(stereo.subarray(0, halfSamples));
  rampSession.setSpeed(0.5);
  const p2 = rampSession.pushF32(stereo.subarray(halfSamples));
  const p3 = rampSession.flushF32();
  assert(p1.length === halfSamples, `lazy unity len=${p1.length}`);
  assert(p2.length + p3.length === halfSamples * 2, `lazy slowed len=${p2.length + p3.length}`);
  assertThrows(() => rampSession.setSpeed(9.0), 'setSpeed(9.0)');
  assertThrows(() => rampSession.pushF32(new Float32Array([0.1, 0.2, 0.3])), 'unaligned pushF32');
} finally {
  rampSession.free();
}

// Empty flush and constructor validation.
const emptySession = new wb.AudioStretchSession(SAMPLE_RATE_HZ, 2, 0.75);
try {
  assert(emptySession.flushF32().length === 0, 'empty flush must be empty');
} finally {
  emptySession.free();
}
assertThrows(() => new wb.AudioStretchSession(SAMPLE_RATE_HZ, 0, 0.5), 'channels=0');
assertThrows(() => new wb.AudioStretchSession(4_000, 2, 0.5), 'sampleRate=4000');
assertThrows(() => new wb.AudioStretchSession(SAMPLE_RATE_HZ, 2, 0.1), 'speed=0.1');
console.log('WASM_TIME_STRETCH_ALL_OK');
