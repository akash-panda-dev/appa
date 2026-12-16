export type AppaErrorCode =
  | "startup-failed"
  | "startup-timeout"
  | "invalid-handshake"
  | "incompatible-api"
  | "service-exited"
  | "cancelled"
  | "request-failed"
  | "invalid-response"
  | "model-prepare-failed"
  | "shutdown-failed"

export class AppaError extends Error {
  readonly code: AppaErrorCode
  readonly status: number | undefined
  readonly remoteCode: string | undefined
  override readonly cause: unknown

  constructor(
    code: AppaErrorCode,
    message: string,
    options?: {
      readonly cause?: unknown
      readonly status?: number
      readonly remoteCode?: string
    },
  ) {
    super(message)
    this.name = "AppaError"
    this.code = code
    this.status = options?.status
    this.remoteCode = options?.remoteCode
    this.cause = options?.cause
  }
}

export const isAppaError = (value: unknown): value is AppaError => value instanceof AppaError
