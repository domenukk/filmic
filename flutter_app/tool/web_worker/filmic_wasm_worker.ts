/// <reference path="./filmic_wasm_worker_types.d.ts" />

const WORKER_SCRIPT_URL = 'pkg/filmic_engine.js';
const WORKER_WASM_URL = 'pkg/filmic_engine_bg.wasm';
const EMPTY_BYTES = new Uint8Array(0);
const MP4_VIDEO_TIMESCALE = 90_000;
const MICROSECONDS_PER_SECOND = 1_000_000;
const AUDIO_STRETCH_CHUNK_SECONDS = 8;
const AAC_PACKET_FRAMES = 1_024;
const AAC_TARGET_BITRATE_BPS = 128_000;
const AAC_CODEC_STRING = 'mp4a.40.2';
const OPUS_CODEC_STRING = 'opus';
const OPUS_TIMESCALE_HZ = 48_000;
const OPUS_PACKET_FRAMES_20MS = 960;
const OPUS_TARGET_BITRATE_BPS = 128_000;
const MAX_VIDEO_ENCODER_QUEUE = 8;
const MAX_AUDIO_ENCODER_QUEUE = 32;
const KEYFRAME_INTERVAL_SECONDS = 2;
const H264_HD_PIXEL_BUDGET = 1920 * 1088;
const H264_CODEC_CANDIDATES_4K: readonly string[] = ['avc1.640033', 'avc1.4d0033', 'avc1.420033'];
const H264_CODEC_CANDIDATES_HD: readonly string[] = [
  'avc1.640028',
  'avc1.4d0028',
  'avc1.420028',
  'avc1.42001f',
  'avc1.42E01E',
];
const H264_BITSTREAM_FORMATS: readonly ('avc' | 'annexb')[] = ['avc', 'annexb'];

const workerScope = self as unknown as DedicatedWorkerGlobalScope & {
  wasm_bindgen?: FilmicWasmBindings;
  VideoEncoder?: WebCodecsVideoEncoderConstructor;
  VideoFrame?: WebCodecsVideoFrameConstructor;
  AudioEncoder?: WebCodecsAudioEncoderConstructor;
  AudioData?: WebCodecsAudioDataConstructor;
};

let scriptLoaded = false;
let initPromise: Promise<FilmicWasmBindings> | null = null;
let activeVideoSession: ActiveVideoRenderSession | null = null;
let messageChain: Promise<void> = Promise.resolve();

function resolveWasmBindgen(): FilmicWasmBindings | undefined {
  if (typeof workerScope.wasm_bindgen === 'function') {
    return workerScope.wasm_bindgen;
  }
  if (typeof wasm_bindgen === 'function') {
    return wasm_bindgen;
  }
  return undefined;
}

function ensureWasmInitialized(): Promise<FilmicWasmBindings> {
  if (initPromise !== null) {
    return initPromise;
  }
  initPromise = (async (): Promise<FilmicWasmBindings> => {
    if (!scriptLoaded) {
      workerScope.importScripts(WORKER_SCRIPT_URL);
      scriptLoaded = true;
    }
    const bindings = resolveWasmBindgen();
    if (typeof bindings !== 'function') {
      throw new Error('filmic_engine.js did not expose wasm_bindgen in Web Worker');
    }
    await bindings({ module_or_path: WORKER_WASM_URL });
    if (typeof bindings.filmicWorkerDevelopEncoded !== 'function') {
      throw new Error('filmic_engine_bg.wasm does not export filmicWorker* entrypoints yet');
    }
    return bindings;
  })().catch((err: unknown) => {
    initPromise = null;
    throw err;
  });
  return initPromise;
}

function bufferOrEmpty(buffer: ArrayBuffer | undefined): Uint8Array {
  return buffer === undefined ? EMPTY_BYTES : new Uint8Array(buffer);
}

function toDetachedArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  if (
    bytes.buffer instanceof ArrayBuffer &&
    bytes.byteOffset === 0 &&
    bytes.byteLength === bytes.buffer.byteLength
  ) {
    return bytes.buffer;
  }
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy.buffer;
}

function viewToUint8Array(src: ArrayBuffer | ArrayBufferView): Uint8Array {
  if (src instanceof ArrayBuffer) {
    return new Uint8Array(src);
  }
  return new Uint8Array(src.buffer, src.byteOffset, src.byteLength);
}

function postPhotoOutput(id: number, output: WasmWorkerPhotoOutput): void {
  try {
    const metaJson = output.metaJson;
    const jpegBytes = toDetachedArrayBuffer(output.jpegBytes);
    const previewBmpBytes = toDetachedArrayBuffer(output.previewBmpBytes);
    const ungradedBmpBytes = toDetachedArrayBuffer(output.ungradedBmpBytes);
    const dngBytes = toDetachedArrayBuffer(output.dngBytes);
    workerScope.postMessage(
      { id, ok: true, kind: 'photo', metaJson, jpegBytes, previewBmpBytes, ungradedBmpBytes, dngBytes },
      [jpegBytes, previewBmpBytes, ungradedBmpBytes, dngBytes],
    );
  } finally {
    output.free();
  }
}

function postLoupeOutput(id: number, output: WasmWorkerLoupeOutput): void {
  try {
    const metaJson = output.metaJson;
    const bytes = toDetachedArrayBuffer(output.bmpBytes);
    workerScope.postMessage({ id, ok: true, kind: 'loupe', metaJson, bytes }, [bytes]);
  } finally {
    output.free();
  }
}

function postBytesOutput(id: number, bytes: Uint8Array): void {
  const buffer = toDetachedArrayBuffer(bytes);
  workerScope.postMessage({ id, ok: true, kind: 'bytes', bytes: buffer }, [buffer]);
}

function postJsonOutput(id: number, json: string): void {
  workerScope.postMessage({ id, ok: true, kind: 'json', json });
}

class WorkerDomainError extends Error {
  constructor(err: unknown) {
    super(err instanceof Error ? err.message : String(err));
    this.name = 'WorkerDomainError';
  }
}

function runDomainOp<T>(fn: () => T): T {
  try {
    return fn();
  } catch (err: unknown) {
    if (typeof WebAssembly !== 'undefined' && err instanceof WebAssembly.RuntimeError) {
      throw err;
    }
    throw new WorkerDomainError(err);
  }
}

function requireExport<T>(fn: T | undefined, op: WorkerOp): T {
  if (fn === undefined) {
    throw new Error(`filmic_engine_bg.wasm does not export filmicWorker handler for ${op}`);
  }
  return fn;
}

function requireField<T>(val: T | undefined, op: WorkerOp, field: string): T {
  if (val === undefined) {
    throw new Error(`Missing ${op} field: ${field}`);
  }
  return val;
}

function postError(id: number, err: unknown, errorKind: WorkerErrorKind = 'transport'): void {
  const message = err instanceof Error ? err.message : String(err);
  workerScope.postMessage({ id, ok: false, error: message, errorKind });
}

function freeGpuGraderQuietly(grader: WasmWebVideoGpuGraderInstance | null): void {
  if (grader === null) {
    return;
  }
  try {
    grader.free();
  } catch (err: unknown) {
    console.warn('filmic_wasm_worker: WebVideoGpuGrader free note:', err);
  }
}

function disposeActiveVideoSession(): void {
  const session = activeVideoSession;
  activeVideoSession = null;
  if (session === null) {
    return;
  }
  if (session.videoEncoder !== null) {
    try {
      if (session.videoEncoder.state !== 'closed') {
        session.videoEncoder.close();
      }
    } catch (err: unknown) {
      console.warn('filmic_wasm_worker: VideoEncoder close note:', err);
    }
  }
  if (session.muxer !== null) {
    try {
      session.muxer.free();
    } catch (err: unknown) {
      console.warn('filmic_wasm_worker: Mp4Muxer free note:', err);
    }
  }
  freeGpuGraderQuietly(session.gpuGrader);
  session.gpuGrader = null;
}

async function tryCreateHardwareGpuGrader(
  bindings: FilmicWasmBindings,
): Promise<WasmWebVideoGpuGraderInstance | null> {
  const GraderCtor = bindings.WebVideoGpuGrader;
  if (GraderCtor === undefined) {
    return null;
  }
  try {
    return await GraderCtor.create();
  } catch (err: unknown) {
    console.debug('filmic_wasm_worker: hardware WebGPU worker grader unavailable:', err);
    return null;
  }
}

function stretchAudioOffThread(
  bindings: FilmicWasmBindings,
  input: Float32Array,
  sampleRateHz: number,
  channels: number,
  speed: number,
  hasCustomSpeed: boolean,
): Float32Array {
  if (!hasCustomSpeed || input.length === 0 || channels <= 0) {
    return input;
  }
  const totalFrames = Math.floor(input.length / channels);
  const chunkFrames = sampleRateHz * AUDIO_STRETCH_CHUNK_SECONDS;
  if (totalFrames <= chunkFrames && bindings.timeStretchInterleavedF32 !== undefined) {
    return bindings.timeStretchInterleavedF32(input, sampleRateHz, channels, speed);
  }
  const SessionCtor = bindings.AudioStretchSession;
  if (SessionCtor === undefined) {
    throw new Error('filmic_engine_bg.wasm does not export AudioStretchSession');
  }
  const session = new SessionCtor(sampleRateHz, channels, speed);
  try {
    const parts: Float32Array[] = [];
    let totalSamples = 0;
    let inPos = 0;
    while (inPos < totalFrames) {
      const endIn = Math.min(totalFrames, inPos + chunkFrames);
      const outChunk = session.pushF32(input.subarray(inPos * channels, endIn * channels));
      if (outChunk.length > 0) {
        parts.push(outChunk);
        totalSamples += outChunk.length;
      }
      inPos = endIn;
    }
    const tail = session.flushF32();
    if (tail.length > 0) {
      parts.push(tail);
      totalSamples += tail.length;
    }
    const merged = new Float32Array(totalSamples);
    let offset = 0;
    for (const part of parts) {
      merged.set(part, offset);
      offset += part.length;
    }
    return merged;
  } finally {
    session.free();
  }
}

function resampleAudioViaTonband(
  bindings: FilmicWasmBindings,
  input: Float32Array,
  srcRateHz: number,
  dstRateHz: number,
  channels: number,
): Float32Array {
  if (srcRateHz === dstRateHz || input.length === 0 || channels <= 0) {
    return input;
  }
  const fn = requireExport(bindings.resampleInterleavedF32, 'videoRenderInit');
  return runDomainOp(() => fn(input, srcRateHz, dstRateHz, channels));
}

async function waitForAudioEncoderQueueRoom(encoder: WebCodecsAudioEncoderInstance): Promise<void> {
  while (
    encoder.state === 'configured' &&
    typeof encoder.encodeQueueSize === 'number' &&
    encoder.encodeQueueSize > MAX_AUDIO_ENCODER_QUEUE
  ) {
    await new Promise<void>((resolve) => {
      let settled = false;
      const finish = (): void => {
        if (!settled) {
          settled = true;
          encoder.ondequeue = null;
          resolve();
        }
      };
      encoder.ondequeue = finish;
      setTimeout(finish, 8);
    });
  }
}

async function selectSupportedH264Config(
  VideoEncoderCtor: WebCodecsVideoEncoderConstructor,
  width: number,
  height: number,
  fps: number,
  bitrateBps: number,
): Promise<WebCodecsVideoEncoderConfig | null> {
  const codecs =
    width * height > H264_HD_PIXEL_BUDGET
      ? [...H264_CODEC_CANDIDATES_4K, ...H264_CODEC_CANDIDATES_HD]
      : H264_CODEC_CANDIDATES_HD;
  for (const format of H264_BITSTREAM_FORMATS) {
    for (const codec of codecs) {
      const candidate: WebCodecsVideoEncoderConfig = {
        codec,
        width,
        height,
        bitrate: bitrateBps,
        framerate: fps,
        avc: { format },
      };
      try {
        const support = await VideoEncoderCtor.isConfigSupported(candidate);
        if (support.supported === true) {
          return candidate;
        }
      } catch (err: unknown) {
        console.debug('filmic_wasm_worker: H.264 probe rejected codec', codec, format, err);
      }
    }
  }
  return null;
}

async function selectSupportedAudioEncoder(
  AudioEncoderCtor: WebCodecsAudioEncoderConstructor | undefined,
  sampleRateHz: number,
  channels: number,
): Promise<SelectedAudioEncoderPlan | null> {
  if (AudioEncoderCtor === undefined || workerScope.AudioData === undefined) {
    return null;
  }
  const candidates: readonly SelectedAudioEncoderPlan[] = [
    {
      kind: 'aac',
      codec: AAC_CODEC_STRING,
      sampleRate: sampleRateHz,
      bitrate: AAC_TARGET_BITRATE_BPS,
      packetFrames: AAC_PACKET_FRAMES,
    },
    {
      kind: 'opus',
      codec: OPUS_CODEC_STRING,
      sampleRate: OPUS_TIMESCALE_HZ,
      bitrate: OPUS_TARGET_BITRATE_BPS,
      packetFrames: OPUS_PACKET_FRAMES_20MS,
    },
  ];
  for (const plan of candidates) {
    try {
      const support = await AudioEncoderCtor.isConfigSupported({
        codec: plan.codec,
        sampleRate: plan.sampleRate,
        numberOfChannels: channels,
        bitrate: plan.bitrate,
      });
      if (support.supported === true) {
        return plan;
      }
    } catch (err: unknown) {
      console.debug('filmic_wasm_worker: AudioEncoder probe rejected', plan.codec, err);
    }
  }
  return null;
}

async function encodeAudioIntoMuxer(
  bindings: FilmicWasmBindings,
  muxer: WasmMp4MuxerInstance,
  interleaved: Float32Array,
  inputSampleRateHz: number,
  channels: number,
  plan: SelectedAudioEncoderPlan,
): Promise<void> {
  const AudioEncoderCtor = workerScope.AudioEncoder;
  const AudioDataCtor = workerScope.AudioData;
  if (AudioEncoderCtor === undefined || AudioDataCtor === undefined) {
    throw new Error('WebCodecs AudioEncoder unavailable');
  }
  const pcm =
    plan.sampleRate !== inputSampleRateHz
      ? resampleAudioViaTonband(bindings, interleaved, inputSampleRateHz, plan.sampleRate, channels)
      : interleaved;
  const totalFrames = Math.floor(pcm.length / channels);
  if (totalFrames <= 0) {
    return;
  }
  let audioTrackConfigured = false;
  let audioError: Error | null = null;
  const encoder = new AudioEncoderCtor({
    output: (chunk, meta) => {
      try {
        if (!audioTrackConfigured) {
          const desc = meta?.decoderConfig?.description;
          const descBytes = desc !== undefined ? viewToUint8Array(desc) : EMPTY_BYTES;
          if (plan.kind === 'opus') {
            muxer.setOpusAudioTrack(inputSampleRateHz, channels, 0, descBytes);
          } else {
            muxer.setAudioTrack(plan.sampleRate, channels, descBytes);
          }
          audioTrackConfigured = true;
        }
        const packet = new Uint8Array(chunk.byteLength);
        chunk.copyTo(packet);
        const rawDur = chunk.duration;
        const durationSamples =
          typeof rawDur === 'number' && Number.isFinite(rawDur) && rawDur > 0
            ? Math.max(1, Math.round((rawDur * plan.sampleRate) / MICROSECONDS_PER_SECOND))
            : plan.packetFrames;
        muxer.pushAudioSample(packet, durationSamples);
      } catch (err: unknown) {
        audioError = err instanceof Error ? err : new Error(String(err));
      }
    },
    error: (err) => {
      audioError = err instanceof Error ? err : new Error(String(err));
    },
  });
  try {
    encoder.configure({
      codec: plan.codec,
      sampleRate: plan.sampleRate,
      numberOfChannels: channels,
      bitrate: plan.bitrate,
    });
    let frameOffset = 0;
    while (frameOffset < totalFrames) {
      await waitForAudioEncoderQueueRoom(encoder);
      if (audioError !== null) {
        throw audioError;
      }
      const chunkFrames = Math.min(plan.packetFrames, totalFrames - frameOffset);
      const planar = new Float32Array(chunkFrames * channels);
      for (let ch = 0; ch < channels; ch++) {
        const chBase = ch * chunkFrames;
        for (let f = 0; f < chunkFrames; f++) {
          planar[chBase + f] = pcm[(frameOffset + f) * channels + ch];
        }
      }
      const audioData = new AudioDataCtor({
        format: 'f32-planar',
        sampleRate: plan.sampleRate,
        numberOfFrames: chunkFrames,
        numberOfChannels: channels,
        timestamp: Math.round((frameOffset * MICROSECONDS_PER_SECOND) / plan.sampleRate),
        data: planar,
      });
      try {
        encoder.encode(audioData);
      } finally {
        audioData.close();
      }
      frameOffset += chunkFrames;
    }
    await encoder.flush();
    if (audioError !== null) {
      throw audioError;
    }
  } finally {
    try {
      if (encoder.state !== 'closed') {
        encoder.close();
      }
    } catch (err: unknown) {
      console.warn('filmic_wasm_worker: AudioEncoder close note:', err);
    }
  }
}

async function waitForEncoderQueueRoom(encoder: WebCodecsVideoEncoderInstance): Promise<void> {
  while (encoder.state === 'configured' && encoder.encodeQueueSize > MAX_VIDEO_ENCODER_QUEUE) {
    await new Promise<void>((resolve) => {
      let settled = false;
      const finish = (): void => {
        if (!settled) {
          settled = true;
          encoder.ondequeue = null;
          resolve();
        }
      };
      encoder.ondequeue = finish;
      setTimeout(finish, 8);
    });
  }
}

async function encodeGradedRgbaIntoVideoEncoder(
  session: ActiveVideoRenderSession,
  frameIndex: number,
  gradedBuffer: ArrayBuffer,
): Promise<void> {
  const encoder = session.videoEncoder;
  const VideoFrameCtor = workerScope.VideoFrame;
  if (encoder === null || VideoFrameCtor === undefined) {
    throw new Error('WebCodecs VideoEncoder is not active for this render session');
  }
  await waitForEncoderQueueRoom(encoder);
  if (session.encoderError !== null) {
    throw new WorkerDomainError(session.encoderError);
  }
  const startTick = Math.round((frameIndex * MP4_VIDEO_TIMESCALE) / session.fps);
  const nextTick = Math.round(((frameIndex + 1) * MP4_VIDEO_TIMESCALE) / session.fps);
  session.submittedDurations.push(Math.max(1, nextTick - startTick));
  const timestampUs = Math.round((frameIndex * MICROSECONDS_PER_SECOND) / session.fps);
  const nextUs = Math.round(((frameIndex + 1) * MICROSECONDS_PER_SECOND) / session.fps);
  const videoFrame = new VideoFrameCtor(gradedBuffer, {
    format: 'RGBA',
    codedWidth: session.width,
    codedHeight: session.height,
    timestamp: timestampUs,
    duration: Math.max(1, nextUs - timestampUs),
  });
  try {
    encoder.encode(videoFrame, { keyFrame: frameIndex % session.gopFrames === 0 });
  } finally {
    videoFrame.close();
  }
}

async function handleVideoRenderInit(
  id: number,
  req: WorkerRequestMessage,
  bindings: FilmicWasmBindings,
): Promise<void> {
  disposeActiveVideoSession();
  const cfg = JSON.parse(requireField(req.requestJson, req.op, 'requestJson')) as VideoRenderInitRequest;
  if (bindings.filmicWorkerParseCustomLut !== undefined) {
    runDomainOp(() => bindings.filmicWorkerParseCustomLut!(cfg.customLutCubeText ?? ''));
  }
  const rawAudio =
    req.buffer !== undefined && req.buffer.byteLength > 0 ? new Float32Array(req.buffer) : new Float32Array(0);
  const stretchedAudio = runDomainOp(() =>
    stretchAudioOffThread(
      bindings,
      rawAudio,
      cfg.audioSampleRateHz,
      cfg.audioChannels,
      cfg.playbackSpeed,
      cfg.hasCustomSpeed,
    ),
  );
  const hasAudio = stretchedAudio.length > 0 && cfg.audioChannels > 0 && cfg.audioSampleRateHz > 0;
  const VideoEncoderCtor = workerScope.VideoEncoder;
  const MuxerCtor = bindings.Mp4Muxer;
  const [h264Cfg, audioPlan, gpuGrader] = await Promise.all([
    VideoEncoderCtor !== undefined && workerScope.VideoFrame !== undefined && MuxerCtor !== undefined
      ? selectSupportedH264Config(VideoEncoderCtor, cfg.width, cfg.height, cfg.fps, cfg.bitrateBps)
      : Promise.resolve(null),
    hasAudio
      ? selectSupportedAudioEncoder(workerScope.AudioEncoder, cfg.audioSampleRateHz, cfg.audioChannels)
      : Promise.resolve(null),
    tryCreateHardwareGpuGrader(bindings),
  ]);
  const gradeBackend: VideoGradeBackendKind = gpuGrader !== null ? 'webgpu' : 'cpu_wasm';
  const gpuBackendName = gpuGrader !== null ? gpuGrader.backendName : '';
  const audioOk = !hasAudio || audioPlan !== null;

  if (h264Cfg !== null && audioOk && VideoEncoderCtor !== undefined && MuxerCtor !== undefined) {
    const muxer = runDomainOp(
      () => new MuxerCtor(cfg.width, cfg.height, MP4_VIDEO_TIMESCALE, cfg.orientationDegrees, EMPTY_BYTES),
    );
    const submittedDurations: number[] = [];
    const session: ActiveVideoRenderSession = {
      mode: 'webcodecs_mp4',
      width: cfg.width,
      height: cfg.height,
      fps: Math.max(1, cfg.fps),
      gopFrames: Math.max(1, Math.round(cfg.fps * KEYFRAME_INTERVAL_SECONDS)),
      recipeJson: cfg.recipeJson,
      stockName: cfg.stockName,
      logSourceWire: cfg.logSourceWire,
      muxer,
      videoEncoder: null,
      gpuGrader,
      submittedDurations,
      nextDtsTick: 0,
      encoderError: null,
    };
    const videoEncoder = new VideoEncoderCtor({
      output: (chunk, meta) => {
        try {
          const desc = meta?.decoderConfig?.description;
          if (desc !== undefined) {
            muxer.setVideoAvcc(viewToUint8Array(desc));
          }
          const durationTicks =
            submittedDurations.shift() ?? Math.max(1, Math.round(MP4_VIDEO_TIMESCALE / session.fps));
          const dtsTick = session.nextDtsTick;
          session.nextDtsTick += durationTicks;
          const ptsTick = Math.round((chunk.timestamp * MP4_VIDEO_TIMESCALE) / MICROSECONDS_PER_SECOND);
          const packet = new Uint8Array(chunk.byteLength);
          chunk.copyTo(packet);
          muxer.pushVideoSample(packet, durationTicks, ptsTick - dtsTick, chunk.type === 'key');
        } catch (err: unknown) {
          session.encoderError = err instanceof Error ? err : new Error(String(err));
        }
      },
      error: (err) => {
        session.encoderError = err instanceof Error ? err : new Error(String(err));
      },
    });
    try {
      videoEncoder.configure(h264Cfg);
      if (hasAudio && audioPlan !== null) {
        await encodeAudioIntoMuxer(
          bindings,
          muxer,
          stretchedAudio,
          cfg.audioSampleRateHz,
          cfg.audioChannels,
          audioPlan,
        );
      }
      session.videoEncoder = videoEncoder;
      activeVideoSession = session;
      const audioCodec: VideoAudioCodecKind = audioPlan !== null ? audioPlan.kind : 'none';
      workerScope.postMessage({
        id,
        ok: true,
        kind: 'videoInit',
        mode: 'webcodecs_mp4',
        gradeBackend,
        gpuBackendName,
        audioCodec,
        audioBuffer: new ArrayBuffer(0),
        audioSampleRateHz: cfg.audioSampleRateHz,
        audioChannels: cfg.audioChannels,
      });
      return;
    } catch (err: unknown) {
      console.warn('filmic_wasm_worker: WebCodecs MP4 init fell back to worker_grade_only:', err);
      try {
        if (videoEncoder.state !== 'closed') {
          videoEncoder.close();
        }
      } catch (closeErr: unknown) {
        console.debug('filmic_wasm_worker: encoder cleanup note:', closeErr);
      }
      try {
        muxer.free();
      } catch (freeErr: unknown) {
        console.debug('filmic_wasm_worker: muxer cleanup note:', freeErr);
      }
    }
  }

  activeVideoSession = {
    mode: 'worker_grade_only',
    width: cfg.width,
    height: cfg.height,
    fps: Math.max(1, cfg.fps),
    gopFrames: Math.max(1, Math.round(cfg.fps * KEYFRAME_INTERVAL_SECONDS)),
    recipeJson: cfg.recipeJson,
    stockName: cfg.stockName,
    logSourceWire: cfg.logSourceWire,
    muxer: null,
    videoEncoder: null,
    gpuGrader,
    submittedDurations: [],
    nextDtsTick: 0,
    encoderError: null,
  };
  const audioView = new Uint8Array(stretchedAudio.buffer, stretchedAudio.byteOffset, stretchedAudio.byteLength);
  const audioBuf = audioView.byteLength > 0 ? toDetachedArrayBuffer(audioView) : new ArrayBuffer(0);
  const reply = {
    id,
    ok: true,
    kind: 'videoInit',
    mode: 'worker_grade_only',
    gradeBackend,
    gpuBackendName,
    audioCodec: 'none' as VideoAudioCodecKind,
    audioBuffer: audioBuf,
    audioSampleRateHz: cfg.audioSampleRateHz,
    audioChannels: cfg.audioChannels,
  };
  if (audioBuf.byteLength > 0) {
    workerScope.postMessage(reply, [audioBuf]);
  } else {
    workerScope.postMessage(reply);
  }
}

async function gradeFrameWithSessionBackend(
  session: ActiveVideoRenderSession,
  rawRgba: Uint8Array,
  frameIndex: number,
  bindings: FilmicWasmBindings,
  op: WorkerOp,
): Promise<Uint8Array> {
  if (session.gpuGrader !== null) {
    try {
      const metaJson = JSON.stringify({
        width: session.width,
        height: session.height,
        stockName: session.stockName,
        frameIndex,
        fps: session.fps,
        logSourceWire: session.logSourceWire,
      });
      return await session.gpuGrader.gradeFrame(rawRgba, metaJson, session.recipeJson);
    } catch (err: unknown) {
      console.warn('filmic_wasm_worker: WebGPU gradeFrame failed mid-export; switching to CPU WASM:', err);
      freeGpuGraderQuietly(session.gpuGrader);
      session.gpuGrader = null;
    }
  }
  const gradeFn = requireExport(bindings.gradeVideoRgbaFrame, op);
  return runDomainOp(() =>
    gradeFn(
      rawRgba,
      session.width,
      session.height,
      session.recipeJson,
      session.stockName,
      frameIndex,
      session.logSourceWire,
    ),
  );
}

async function handleVideoRenderPushFrame(
  id: number,
  req: WorkerRequestMessage,
  bindings: FilmicWasmBindings,
): Promise<void> {
  const session = activeVideoSession;
  if (session === null) {
    throw new Error('videoRenderPushFrame called without active video render session');
  }
  if (session.encoderError !== null) {
    throw new WorkerDomainError(session.encoderError);
  }
  const bmpFn = requireExport(bindings.encodeRgba8ToBmp, req.op);
  const frameReq = JSON.parse(requireField(req.requestJson, req.op, 'requestJson')) as {
    readonly frameIndex: number;
  };
  const rawRgba = new Uint8Array(requireField(req.buffer, req.op, 'buffer'));
  const graded = await gradeFrameWithSessionBackend(session, rawRgba, frameReq.frameIndex, bindings, req.op);
  const posterBmp =
    frameReq.frameIndex === 0
      ? toDetachedArrayBuffer(runDomainOp(() => bmpFn(graded, session.width, session.height)))
      : new ArrayBuffer(0);

  if (session.mode === 'webcodecs_mp4') {
    await encodeGradedRgbaIntoVideoEncoder(session, frameReq.frameIndex, toDetachedArrayBuffer(graded));
    const reply = { id, ok: true, kind: 'videoFrame', gradedRgba: new ArrayBuffer(0), posterBmp };
    if (posterBmp.byteLength > 0) {
      workerScope.postMessage(reply, [posterBmp]);
    } else {
      workerScope.postMessage(reply);
    }
    return;
  }

  const gradedBuf = toDetachedArrayBuffer(graded);
  const transfers: Transferable[] = posterBmp.byteLength > 0 ? [gradedBuf, posterBmp] : [gradedBuf];
  workerScope.postMessage({ id, ok: true, kind: 'videoFrame', gradedRgba: gradedBuf, posterBmp }, transfers);
}

function handleStandaloneGradeVideoFrame(
  id: number,
  req: WorkerRequestMessage,
  bindings: FilmicWasmBindings,
): void {
  const gradeFn = requireExport(bindings.gradeVideoRgbaFrame, req.op);
  const bmpFn = requireExport(bindings.encodeRgba8ToBmp, req.op);
  const frameReq = JSON.parse(requireField(req.requestJson, req.op, 'requestJson')) as VideoGradeStandaloneRequest;
  const rawRgba = new Uint8Array(requireField(req.buffer, req.op, 'buffer'));
  const graded = runDomainOp(() =>
    gradeFn(
      rawRgba,
      frameReq.width,
      frameReq.height,
      frameReq.recipeJson,
      frameReq.stockName,
      frameReq.frameIndex,
      frameReq.logSourceWire,
    ),
  );
  const posterBmp = frameReq.includePosterBmp
    ? toDetachedArrayBuffer(runDomainOp(() => bmpFn(graded, frameReq.width, frameReq.height)))
    : new ArrayBuffer(0);
  const gradedBuf = toDetachedArrayBuffer(graded);
  const transfers: Transferable[] = posterBmp.byteLength > 0 ? [gradedBuf, posterBmp] : [gradedBuf];
  workerScope.postMessage({ id, ok: true, kind: 'videoFrame', gradedRgba: gradedBuf, posterBmp }, transfers);
}

async function handleVideoRenderEncodeGradedFrame(id: number, req: WorkerRequestMessage): Promise<void> {
  const session = activeVideoSession;
  if (session === null || session.mode !== 'webcodecs_mp4') {
    throw new Error('videoRenderEncodeGradedFrame called without active webcodecs_mp4 session');
  }
  if (session.encoderError !== null) {
    throw new WorkerDomainError(session.encoderError);
  }
  const frameReq = JSON.parse(requireField(req.requestJson, req.op, 'requestJson')) as {
    readonly frameIndex: number;
  };
  const gradedBuffer = requireField(req.buffer, req.op, 'buffer');
  await encodeGradedRgbaIntoVideoEncoder(session, frameReq.frameIndex, gradedBuffer);
  workerScope.postMessage({ id, ok: true, kind: 'videoFrameEncoded' });
}

async function handleVideoRenderFinalize(id: number): Promise<void> {
  const session = activeVideoSession;
  activeVideoSession = null;
  if (
    session === null ||
    session.mode !== 'webcodecs_mp4' ||
    session.videoEncoder === null ||
    session.muxer === null
  ) {
    throw new Error('videoRenderFinalize called without active webcodecs_mp4 session');
  }
  try {
    await session.videoEncoder.flush();
    if (session.encoderError !== null) {
      throw new WorkerDomainError(session.encoderError);
    }
    postBytesOutput(id, runDomainOp(() => session.muxer!.finalize()));
  } finally {
    try {
      if (session.videoEncoder.state !== 'closed') {
        session.videoEncoder.close();
      }
    } catch (err: unknown) {
      console.warn('filmic_wasm_worker: VideoEncoder finalize close note:', err);
    }
    try {
      session.muxer.free();
    } catch (err: unknown) {
      console.warn('filmic_wasm_worker: Mp4Muxer finalize free note:', err);
    }
    freeGpuGraderQuietly(session.gpuGrader);
    session.gpuGrader = null;
  }
}

async function dispatchWorkerRequest(
  id: number,
  req: WorkerRequestMessage,
  bindings: FilmicWasmBindings,
): Promise<void> {
  switch (req.op) {
    case 'warmUp': {
      postJsonOutput(id, '{"ready":true}');
      return;
    }
    case 'developEncoded': {
      const fn = requireExport(bindings.filmicWorkerDevelopEncoded, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            bufferOrEmpty(req.buffer),
          ),
        ),
      );
      return;
    }
    case 'developDng': {
      const fn = requireExport(bindings.filmicWorkerDevelopDng, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            new Uint8Array(requireField(req.buffer, req.op, 'buffer')),
          ),
        ),
      );
      return;
    }
    case 'developBayerRaw': {
      const fn = requireExport(bindings.filmicWorkerDevelopBayerRaw, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            new Uint8Array(requireField(req.buffer, req.op, 'buffer')),
          ),
        ),
      );
      return;
    }
    case 'mergeBurst': {
      const fn = requireExport(bindings.filmicWorkerMergeBurst, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            new Uint8Array(requireField(req.buffer, req.op, 'buffer')),
            new Uint32Array(requireField(req.frameLengths, req.op, 'frameLengths')),
          ),
        ),
      );
      return;
    }
    case 'compositeFrames': {
      const fn = requireExport(bindings.filmicWorkerCompositeFrames, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            new Uint8Array(requireField(req.buffer, req.op, 'buffer')),
            new Uint32Array(requireField(req.frameLengths, req.op, 'frameLengths')),
          ),
        ),
      );
      return;
    }
    case 'renderFramedPhoto': {
      const fn = requireExport(bindings.filmicWorkerRenderFramedPhoto, req.op);
      postBytesOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            new Uint8Array(requireField(req.buffer, req.op, 'buffer')),
          ),
        ),
      );
      return;
    }
    case 'parseCustomLut': {
      const fn = requireExport(bindings.filmicWorkerParseCustomLut, req.op);
      postJsonOutput(id, runDomainOp(() => fn(requireField(req.cubeText, req.op, 'cubeText'))));
      return;
    }
    case 'evaluateAfSubjectTracking': {
      const fn = requireExport(bindings.filmicWorkerEvaluateAfSubjectTracking, req.op);
      postJsonOutput(
        id,
        runDomainOp(() => fn(requireField(req.requestJson, req.op, 'requestJson'), bufferOrEmpty(req.buffer))),
      );
      return;
    }
    case 'openDngPreviewSession': {
      const fn = requireExport(bindings.filmicWorkerOpenDngPreviewSession, req.op);
      postJsonOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            bufferOrEmpty(req.buffer),
          ),
        ),
      );
      return;
    }
    case 'gradeDngPreviewSession': {
      const fn = requireExport(bindings.filmicWorkerGradeDngPreviewSession, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
          ),
        ),
      );
      return;
    }
    case 'closeDngPreviewSession': {
      const fn = requireExport(bindings.filmicWorkerCloseDngPreviewSession, req.op);
      postJsonOutput(id, runDomainOp(() => fn(requireField(req.requestJson, req.op, 'requestJson'))));
      return;
    }
    case 'renderEncodedPhotoRoiCropBmp': {
      const fn = requireExport(bindings.filmicWorkerRenderEncodedPhotoRoiCropBmp, req.op);
      postLoupeOutput(
        id,
        runDomainOp(() => fn(requireField(req.requestJson, req.op, 'requestJson'), bufferOrEmpty(req.buffer))),
      );
      return;
    }
    case 'renderDngFullResRoiCropBmp': {
      const fn = requireExport(bindings.filmicWorkerRenderDngFullResRoiCropBmp, req.op);
      postLoupeOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            bufferOrEmpty(req.buffer),
          ),
        ),
      );
      return;
    }
    case 'developLogVideoPreview': {
      const fn = requireExport(bindings.filmicWorkerDevelopLogVideoPreview, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            bufferOrEmpty(req.buffer),
          ),
        ),
      );
      return;
    }
    case 'computePreviewScopes': {
      const fn = requireExport(bindings.filmicWorkerComputePreviewScopes, req.op);
      postJsonOutput(
        id,
        runDomainOp(() => fn(requireField(req.requestJson, req.op, 'requestJson'), bufferOrEmpty(req.buffer))),
      );
      return;
    }
    case 'renderSimulatedViewfinder': {
      const fn = requireExport(bindings.filmicWorkerRenderSimulatedViewfinder, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
          ),
        ),
      );
      return;
    }
    case 'developLiveViewfinder': {
      const fn = requireExport(bindings.filmicWorkerDevelopLiveViewfinder, req.op);
      postPhotoOutput(
        id,
        runDomainOp(() =>
          fn(
            requireField(req.requestJson, req.op, 'requestJson'),
            requireField(req.recipeJson, req.op, 'recipeJson'),
            bufferOrEmpty(req.buffer),
          ),
        ),
      );
      return;
    }
    case 'exportSyntheticDng': {
      const fn = requireExport(bindings.filmicWorkerExportSyntheticDng, req.op);
      postBytesOutput(id, runDomainOp(() => fn(requireField(req.requestJson, req.op, 'requestJson'))));
      return;
    }
    case 'gradeVideoFrame': {
      handleStandaloneGradeVideoFrame(id, req, bindings);
      return;
    }
    case 'videoRenderInit': {
      await handleVideoRenderInit(id, req, bindings);
      return;
    }
    case 'videoRenderPushFrame': {
      await handleVideoRenderPushFrame(id, req, bindings);
      return;
    }
    case 'videoRenderEncodeGradedFrame': {
      await handleVideoRenderEncodeGradedFrame(id, req);
      return;
    }
    case 'videoRenderFinalize': {
      await handleVideoRenderFinalize(id);
      return;
    }
    case 'videoRenderAbort': {
      disposeActiveVideoSession();
      postJsonOutput(id, '{"aborted":true}');
      return;
    }
    default: {
      const unknownOp: never = req.op;
      postError(id, new Error(`Unknown worker op: ${String(unknownOp)}`), 'transport');
      return;
    }
  }
}

async function processSerializedMessage(event: MessageEvent<unknown>): Promise<void> {
  const raw = event.data;
  if (raw === null || typeof raw !== 'object') {
    console.warn('filmic_wasm_worker: ignoring malformed message payload');
    return;
  }
  const record = raw as Record<string, unknown>;
  const id = record.id;
  if (typeof id !== 'number' || !Number.isFinite(id)) {
    console.warn('filmic_wasm_worker: ignoring message without finite numeric id');
    return;
  }
  try {
    if (typeof record.op !== 'string') {
      throw new Error('Invalid or missing worker op');
    }
    const bindings = await ensureWasmInitialized();
    await dispatchWorkerRequest(id, record as unknown as WorkerRequestMessage, bindings);
  } catch (err: unknown) {
    if (err instanceof WorkerDomainError) {
      postError(id, err, 'domain');
    } else {
      postError(id, err, 'transport');
    }
  }
}

workerScope.onmessage = (event: MessageEvent<unknown>) => {
  messageChain = messageChain
    .then(() => processSerializedMessage(event))
    .catch((err: unknown) => {
      console.error('filmic_wasm_worker: unhandled queue error:', err);
    });
};
