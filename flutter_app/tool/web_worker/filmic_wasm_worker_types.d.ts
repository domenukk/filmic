/// <reference lib="webworker" />

interface WasmWorkerPhotoOutput {
  readonly metaJson: string;
  readonly jpegBytes: Uint8Array;
  readonly previewBmpBytes: Uint8Array;
  readonly ungradedBmpBytes: Uint8Array;
  readonly dngBytes: Uint8Array;
  free(): void;
}

interface WasmWorkerLoupeOutput {
  readonly metaJson: string;
  readonly bmpBytes: Uint8Array;
  free(): void;
}

interface WasmAudioStretchSessionInstance {
  setSpeed(speed: number): void;
  pushF32(input: Float32Array): Float32Array;
  flushF32(): Float32Array;
  free(): void;
}

interface WasmMp4MuxerInstance {
  setAudioTrack(sampleRateHz: number, channels: number, asc: Uint8Array): void;
  setOpusAudioTrack(
    inputSampleRateHz: number,
    channels: number,
    preSkipSamples: number,
    codecDescription: Uint8Array,
  ): void;
  setVideoAvcc(avcc: Uint8Array): void;
  pushVideoSample(
    data: Uint8Array,
    durationTicks: number,
    ctsOffsetTicks: number,
    isSync: boolean,
  ): void;
  pushAudioSample(data: Uint8Array, durationSamples: number): void;
  finalize(): Uint8Array;
  free(): void;
}

interface WasmWebVideoGpuGraderInstance {
  readonly backendName: string;
  gradeFrame(rgba: Uint8Array, metaJson: string, recipeJson: string): Promise<Uint8Array>;
  free(): void;
}

interface WasmWebVideoGpuGraderConstructor {
  create(): Promise<WasmWebVideoGpuGraderInstance>;
}

interface FilmicWasmBindings {
  (
    moduleOrPath?:
      | string
      | URL
      | RequestInfo
      | { readonly module_or_path?: string | URL | RequestInfo },
  ): Promise<unknown>;
  AudioStretchSession?: new (
    sampleRateHz: number,
    channels: number,
    speed: number,
  ) => WasmAudioStretchSessionInstance;
  Mp4Muxer?: new (
    width: number,
    height: number,
    timescale: number,
    orientationDegrees: number,
    avcc: Uint8Array,
  ) => WasmMp4MuxerInstance;
  WebVideoGpuGrader?: WasmWebVideoGpuGraderConstructor;
  timeStretchInterleavedF32?: (
    input: Float32Array,
    sampleRateHz: number,
    channels: number,
    speed: number,
  ) => Float32Array;
  resampleInterleavedF32?: (
    input: Float32Array,
    sourceRateHz: number,
    targetRateHz: number,
    channels: number,
  ) => Float32Array;
  gradeVideoRgbaFrame?: (
    rgba: Uint8Array,
    width: number,
    height: number,
    recipeJson: string,
    stockName: string,
    frameIndex: number,
    logSourceWire: string,
  ) => Uint8Array;
  encodeRgba8ToBmp?: (rgba: Uint8Array, width: number, height: number) => Uint8Array;
  filmicWorkerDevelopEncoded?: (
    requestJson: string,
    recipeJson: string,
    encodedBytes: Uint8Array,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerDevelopDng?: (
    requestJson: string,
    recipeJson: string,
    dngBytes: Uint8Array,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerDevelopBayerRaw?: (
    requestJson: string,
    recipeJson: string,
    rawBytes: Uint8Array,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerMergeBurst?: (
    requestJson: string,
    recipeJson: string,
    packedFrames: Uint8Array,
    frameLengths: Uint32Array,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerCompositeFrames?: (
    requestJson: string,
    recipeJson: string,
    packedFrames: Uint8Array,
    frameLengths: Uint32Array,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerRenderFramedPhoto?: (
    requestJson: string,
    recipeJson: string,
    photoBytes: Uint8Array,
  ) => Uint8Array;
  filmicWorkerParseCustomLut?: (cubeText: string) => string;
  filmicWorkerEvaluateAfSubjectTracking?: (requestJson: string, rgbBytes: Uint8Array) => string;
  filmicWorkerOpenDngPreviewSession?: (
    requestJson: string,
    recipeJson: string,
    dngBytes: Uint8Array,
  ) => string;
  filmicWorkerGradeDngPreviewSession?: (
    requestJson: string,
    recipeJson: string,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerCloseDngPreviewSession?: (requestJson: string) => string;
  filmicWorkerRenderEncodedPhotoRoiCropBmp?: (
    requestJson: string,
    encodedBytes: Uint8Array,
  ) => WasmWorkerLoupeOutput;
  filmicWorkerRenderDngFullResRoiCropBmp?: (
    requestJson: string,
    recipeJson: string,
    dngBytes: Uint8Array,
  ) => WasmWorkerLoupeOutput;
  filmicWorkerDevelopLogVideoPreview?: (
    requestJson: string,
    recipeJson: string,
    sourcePosterBmp: Uint8Array,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerComputePreviewScopes?: (requestJson: string, encodedBytes: Uint8Array) => string;
  filmicWorkerRenderSimulatedViewfinder?: (
    requestJson: string,
    recipeJson: string,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerDevelopLiveViewfinder?: (
    requestJson: string,
    recipeJson: string,
    rgbBytes: Uint8Array,
  ) => WasmWorkerPhotoOutput;
  filmicWorkerExportSyntheticDng?: (requestJson: string) => Uint8Array;
}

interface WebCodecsVideoEncoderConfig {
  readonly codec: string;
  readonly width: number;
  readonly height: number;
  readonly bitrate?: number;
  readonly framerate?: number;
  readonly avc?: { readonly format: 'avc' | 'annexb' };
}

interface WebCodecsEncodedChunk {
  readonly type: 'key' | 'delta';
  readonly timestamp: number;
  readonly duration?: number | null;
  readonly byteLength: number;
  copyTo(destination: Uint8Array): void;
}

interface WebCodecsDecoderConfigMeta {
  readonly decoderConfig?: { readonly description?: ArrayBuffer | ArrayBufferView };
}

interface WebCodecsVideoFrameInstance {
  close(): void;
}

interface WebCodecsVideoFrameConstructor {
  new (
    data: Uint8Array | ArrayBuffer,
    init: {
      readonly format: 'RGBA';
      readonly codedWidth: number;
      readonly codedHeight: number;
      readonly timestamp: number;
      readonly duration: number;
    },
  ): WebCodecsVideoFrameInstance;
}

interface WebCodecsVideoEncoderInstance {
  readonly state: string;
  readonly encodeQueueSize: number;
  ondequeue: (() => void) | null;
  configure(config: WebCodecsVideoEncoderConfig): void;
  encode(frame: WebCodecsVideoFrameInstance, options?: { readonly keyFrame?: boolean }): void;
  flush(): Promise<void>;
  close(): void;
}

interface WebCodecsVideoEncoderConstructor {
  new (init: {
    output: (chunk: WebCodecsEncodedChunk, metadata?: WebCodecsDecoderConfigMeta) => void;
    error: (err: unknown) => void;
  }): WebCodecsVideoEncoderInstance;
  isConfigSupported(
    config: WebCodecsVideoEncoderConfig,
  ): Promise<{ readonly supported?: boolean }>;
}

interface WebCodecsAudioEncoderConfig {
  readonly codec: string;
  readonly sampleRate: number;
  readonly numberOfChannels: number;
  readonly bitrate?: number;
}

interface WebCodecsAudioDataInstance {
  close(): void;
}

interface WebCodecsAudioDataConstructor {
  new (init: {
    readonly format: 'f32-planar';
    readonly sampleRate: number;
    readonly numberOfFrames: number;
    readonly numberOfChannels: number;
    readonly timestamp: number;
    readonly data: Float32Array;
  }): WebCodecsAudioDataInstance;
}

interface WebCodecsAudioEncoderInstance {
  readonly state: string;
  readonly encodeQueueSize?: number;
  ondequeue?: (() => void) | null;
  configure(config: WebCodecsAudioEncoderConfig): void;
  encode(data: WebCodecsAudioDataInstance): void;
  flush(): Promise<void>;
  close(): void;
}

interface WebCodecsAudioEncoderConstructor {
  new (init: {
    output: (chunk: WebCodecsEncodedChunk, metadata?: WebCodecsDecoderConfigMeta) => void;
    error: (err: unknown) => void;
  }): WebCodecsAudioEncoderInstance;
  isConfigSupported(
    config: WebCodecsAudioEncoderConfig,
  ): Promise<{ readonly supported?: boolean }>;
}

type WorkerOp =
  | 'warmUp'
  | 'developEncoded'
  | 'developDng'
  | 'developBayerRaw'
  | 'mergeBurst'
  | 'compositeFrames'
  | 'renderFramedPhoto'
  | 'parseCustomLut'
  | 'evaluateAfSubjectTracking'
  | 'openDngPreviewSession'
  | 'gradeDngPreviewSession'
  | 'closeDngPreviewSession'
  | 'renderEncodedPhotoRoiCropBmp'
  | 'renderDngFullResRoiCropBmp'
  | 'developLogVideoPreview'
  | 'computePreviewScopes'
  | 'renderSimulatedViewfinder'
  | 'developLiveViewfinder'
  | 'exportSyntheticDng'
  | 'gradeVideoFrame'
  | 'videoRenderInit'
  | 'videoRenderPushFrame'
  | 'videoRenderEncodeGradedFrame'
  | 'videoRenderFinalize'
  | 'videoRenderAbort';

interface WorkerRequestMessage {
  readonly id: number;
  readonly op: WorkerOp;
  readonly requestJson?: string;
  readonly recipeJson?: string;
  readonly buffer?: ArrayBuffer;
  readonly frameLengths?: ArrayBuffer;
  readonly cubeText?: string;
}

type WorkerErrorKind = 'domain' | 'transport';
type VideoGradeBackendKind = 'webgpu' | 'cpu_wasm';
type VideoAudioCodecKind = 'aac' | 'opus' | 'none';

interface SelectedAudioEncoderPlan {
  readonly kind: 'aac' | 'opus';
  readonly codec: string;
  readonly sampleRate: number;
  readonly bitrate: number;
  readonly packetFrames: number;
}

interface VideoRenderInitRequest {
  readonly width: number;
  readonly height: number;
  readonly fps: number;
  readonly bitrateBps: number;
  readonly orientationDegrees: number;
  readonly recipeJson: string;
  readonly stockName: string;
  readonly logSourceWire: string;
  readonly customLutCubeText: string;
  readonly audioSampleRateHz: number;
  readonly audioChannels: number;
  readonly playbackSpeed: number;
  readonly hasCustomSpeed: boolean;
}

interface VideoGradeStandaloneRequest {
  readonly frameIndex: number;
  readonly width: number;
  readonly height: number;
  readonly recipeJson: string;
  readonly stockName: string;
  readonly logSourceWire: string;
  readonly includePosterBmp: boolean;
}

interface ActiveVideoRenderSession {
  readonly mode: 'webcodecs_mp4' | 'worker_grade_only';
  readonly width: number;
  readonly height: number;
  readonly fps: number;
  readonly gopFrames: number;
  readonly recipeJson: string;
  readonly stockName: string;
  readonly logSourceWire: string;
  readonly muxer: WasmMp4MuxerInstance | null;
  videoEncoder: WebCodecsVideoEncoderInstance | null;
  gpuGrader: WasmWebVideoGpuGraderInstance | null;
  readonly submittedDurations: number[];
  nextDtsTick: number;
  encoderError: Error | null;
}

declare const wasm_bindgen: FilmicWasmBindings | undefined;
