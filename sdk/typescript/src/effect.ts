import { Context, Effect, Layer, Queue, Schema, Scope, Stream } from "effect"
import { AppaError as PromiseAppaError } from "./errors.js"
import { prepareTranscriber, startHost as createPromiseHost } from "./host.js"
import type {
  Capabilities,
  CreateOptions as PromiseCreateOptions,
  Health,
  AppaHost,
  ModelId,
  ModelInfo,
  ModelProgress,
  StreamCreateOptions as PromiseStreamCreateOptions,
  StreamEvent,
  StreamHandle as PromiseStreamHandle,
  StreamResult,
  StreamSamples,
  TranscriptionRequest,
  TranscriptionResult,
  TranscriberOptions as PromiseTranscriberOptions,
} from "./types.js"

const ErrorFields = {
  code: Schema.String,
  message: Schema.String,
  cause: Schema.optionalKey(Schema.Defect()),
}

export class StartupError extends Schema.TaggedError<StartupError>()(
  "Appa.StartupError",
  ErrorFields,
) {}

export class ProtocolError extends Schema.TaggedError<ProtocolError>()(
  "Appa.ProtocolError",
  ErrorFields,
) {}

export class RequestError extends Schema.TaggedError<RequestError>()(
  "Appa.RequestError",
  {
    ...ErrorFields,
    status: Schema.optionalKey(Schema.Number),
    remoteCode: Schema.optionalKey(Schema.String),
  },
) {}

export class ModelPreparationError extends Schema.TaggedError<ModelPreparationError>()(
  "Appa.ModelPreparationError",
  {
    ...ErrorFields,
    remoteCode: Schema.optionalKey(Schema.String),
  },
) {}

export class CancellationError extends Schema.TaggedError<CancellationError>()(
  "Appa.CancellationError",
  ErrorFields,
) {}

export type AppaError =
  | StartupError
  | ProtocolError
  | RequestError
  | ModelPreparationError
  | CancellationError

export type CreateOptions = Omit<PromiseCreateOptions, "signal">

export type TranscriberOptions = Omit<PromiseTranscriberOptions, "signal">

export interface Transcriber {
  readonly pid: number
  readonly model: ModelId
  readonly language: string
  readonly transcribe: (audio: ArrayBuffer | Uint8Array) => Effect.Effect<TranscriptionResult, AppaError>
}

export interface PrepareModelOptions {
  readonly language?: string
}

export interface ListModelsOptions {
  readonly language?: string
}

export type StreamCreateOptions = Omit<PromiseStreamCreateOptions, "signal">

export interface StreamFinishOptions {
  readonly process?: "global"
}

export interface StreamHandle extends Omit<
  PromiseStreamHandle,
  "events" | "pushSamples" | "heartbeat" | "finish" | "cancel"
> {
  /** A new subscription replacing the previous one; ends after `final`, `error`, or `cancelled`. */
  readonly events: () => Stream.Stream<StreamEvent, AppaError>
  readonly pushSamples: (samples: StreamSamples) => Effect.Effect<void, AppaError>
  readonly heartbeat: () => Effect.Effect<void, AppaError>
  readonly finish: (options?: StreamFinishOptions) => Effect.Effect<StreamResult, AppaError>
  readonly cancel: () => Effect.Effect<void, AppaError>
}

export interface Interface {
  readonly health: () => Effect.Effect<Health, AppaError>
  readonly capabilities: () => Effect.Effect<Capabilities, AppaError>
  readonly models: {
    readonly list: (options?: ListModelsOptions) => Effect.Effect<readonly ModelInfo[], AppaError>
    readonly prepare: (id: ModelId, options?: PrepareModelOptions) => Stream.Stream<ModelProgress, AppaError>
  }
  readonly transcribe: (
    request: Omit<TranscriptionRequest, "signal">,
  ) => Effect.Effect<TranscriptionResult, AppaError>
  readonly streams: {
    readonly create: (options: StreamCreateOptions) => Effect.Effect<StreamHandle, AppaError>
  }
}

export interface Host {
  readonly pid: number
  readonly client: Interface
}

export class Service extends Context.Service<Service, Interface>()("appa-sdk/Appa") {}

const toAppaError = (error: unknown): AppaError => {
  if (!(error instanceof PromiseAppaError)) {
    return new RequestError({ code: "unknown", message: "Appa operation failed", cause: error })
  }
  const fields = {
    code: error.code,
    message: error.message,
    ...(error.remoteCode === undefined ? {} : { remoteCode: error.remoteCode }),
    ...(error.cause === undefined ? {} : { cause: error.cause }),
  }
  switch (error.code) {
    case "startup-failed":
    case "startup-timeout":
    case "service-exited":
    case "shutdown-failed":
      return new StartupError(fields)
    case "cancelled":
      return new CancellationError(fields)
    case "incompatible-api":
    case "invalid-handshake":
    case "invalid-response":
      return new ProtocolError(fields)
    case "model-prepare-failed":
      return new ModelPreparationError(fields)
    case "request-failed":
      return new RequestError({
        ...fields,
        ...(error.status === undefined ? {} : { status: error.status }),
      })
  }
}

const fromPromise = <A>(
  operation: (signal: AbortSignal) => Promise<A>,
): Effect.Effect<A, AppaError> => Effect.tryPromise({ try: operation, catch: toAppaError })

const makeStreamHandle = (stream: PromiseStreamHandle): StreamHandle => ({
  id: stream.id,
  ownerToken: stream.ownerToken,
  model: stream.model,
  language: stream.language,
  sampleRate: stream.sampleRate,
  sampleFormat: stream.sampleFormat,
  partials: stream.partials,
  leaseMs: stream.leaseMs,
  events: () => Stream.fromAsyncIterable(stream.events(), toAppaError),
  pushSamples: Effect.fn("Appa.streams.pushSamples")(function* (samples) {
    return yield* fromPromise((signal) => stream.pushSamples(samples, { signal }))
  }),
  heartbeat: Effect.fn("Appa.streams.heartbeat")(function* () {
    return yield* fromPromise((signal) => stream.heartbeat({ signal }))
  }),
  finish: Effect.fn("Appa.streams.finish")(function* (options) {
    return yield* fromPromise((signal) => stream.finish({ ...options, signal }))
  }),
  cancel: Effect.fn("Appa.streams.cancel")(function* () {
    return yield* fromPromise((signal) => stream.cancel({ signal }))
  }),
})

const makeClient = (client: Awaited<ReturnType<typeof createPromiseHost>>["client"]): Interface => ({
  health: Effect.fn("Appa.health")(function* () {
    return yield* fromPromise((signal) => client.health({ signal }))
  }),
  capabilities: Effect.fn("Appa.capabilities")(function* () {
    return yield* fromPromise((signal) => client.capabilities({ signal }))
  }),
  models: {
    list: Effect.fn("Appa.models.list")(function* (options) {
      return yield* fromPromise((signal) => client.models.list({
        ...(options?.language === undefined ? {} : { language: options.language }),
        signal,
      }))
    }),
    prepare: (id, options) => Stream.callback<ModelProgress, AppaError>(
      (queue) => fromPromise((signal) => client.models.prepare(id, {
        ...options,
        signal,
        onProgress: (progress) => { Queue.offerUnsafe(queue, progress) },
      })).pipe(Effect.matchEffect({
        onFailure: (error) => Queue.fail(queue, error),
        onSuccess: () => Queue.end(queue),
      })),
      { bufferSize: 32, strategy: "sliding" },
    ),
  },
  transcribe: Effect.fn("Appa.transcribe")(function* (request) {
    return yield* fromPromise((signal) => client.transcribe({ ...request, signal }))
  }),
  streams: {
    create: Effect.fn("Appa.streams.create")(function* (options) {
      const stream = yield* fromPromise((signal) => client.streams.create({ ...options, signal }))
      return makeStreamHandle(stream)
    }),
  },
})

export function create(options: TranscriberOptions): Effect.Effect<Transcriber, AppaError, Scope.Scope>
export function create(options?: CreateOptions): Effect.Effect<Host, AppaError, Scope.Scope>
export function create(options: CreateOptions | TranscriberOptions = {}): Effect.Effect<Host | Transcriber, AppaError, Scope.Scope> {
  const snapshot = { ...options }
  return withHost(snapshot, (host) => {
    if (snapshot.model === undefined) {
      return Effect.succeed<Host | Transcriber>({ pid: host.pid, client: makeClient(host.client) })
    }
    return fromPromise((signal) => prepareTranscriber(host, { ...snapshot, signal })).pipe(
      Effect.map((transcriber): Host | Transcriber => ({
        pid: transcriber.pid,
        model: transcriber.model,
        language: transcriber.language,
        transcribe: (audio) => fromPromise((signal) => transcriber.transcribe(audio, { signal })).pipe(
          Effect.onInterrupt(() => closeHost(transcriber)),
        ),
      })),
    )
  })
}

const closeHost = (host: Pick<AppaHost, "close">) =>
  Effect.tryPromise({ try: host.close, catch: toAppaError }).pipe(Effect.orDie)

const withHost = <A>(
  options: Omit<CreateOptions, "model">,
  use: (host: AppaHost) => Effect.Effect<A, AppaError>,
): Effect.Effect<A, AppaError, Scope.Scope> => Effect.uninterruptibleMask((restore) =>
  Effect.gen(function* () {
    const host = yield* Effect.acquireRelease(
      fromPromise((signal) => createPromiseHost({ ...options, signal })),
      closeHost,
    )
    // Install cleanup before restoring interruption, including interruption during startup.
    return yield* restore(use(host)).pipe(Effect.onInterrupt(() => closeHost(host)))
  }),
)

export const layer = (options: CreateOptions = {}): Layer.Layer<Service, AppaError> =>
  Layer.effect(Service, withHost(options, (host) => Effect.succeed(Service.of(makeClient(host.client)))))
