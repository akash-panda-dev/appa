import type { Effect, Scope } from "effect"
import * as Appa from "../src/index.js"
import * as EffectAppa from "../src/effect.js"

// Compile-only consumer checks: never start a helper from a type assertion.
export function createTypes(
  low: Appa.CreateOptions,
  ready: Appa.TranscriberOptions,
  ambiguous: Omit<Appa.CreateOptions, "model"> & { model?: Appa.ModelId },
) {
  const host: Promise<Appa.AppaHost> = Appa.create(low)
  const transcriber: Promise<Appa.Transcriber> = Appa.create(ready)
  const effectHost: Effect.Effect<EffectAppa.Host, EffectAppa.AppaError, Scope.Scope> = EffectAppa.create(low)
  const effectTranscriber: Effect.Effect<EffectAppa.Transcriber, EffectAppa.AppaError, Scope.Scope> = EffectAppa.create(ready)
  const invalid = { model: "fictional-model" }

  // @ts-expect-error A model-bound transcriber cannot masquerade as a low-level host.
  const widened: Appa.CreateOptions = ready
  // @ts-expect-error Optional models cannot determine which resource is returned.
  Appa.create(ambiguous)
  // @ts-expect-error Optional models cannot determine which resource is returned.
  EffectAppa.create(ambiguous)
  // @ts-expect-error Invalid model variables must not fall back to the low-level overload.
  Appa.create(invalid)
  // @ts-expect-error Invalid model variables must not fall back to the low-level overload.
  EffectAppa.create(invalid)
  // @ts-expect-error The existing service layer deliberately provides only the low-level client.
  EffectAppa.layer(ready)

  return { host, transcriber, effectHost, effectTranscriber, widened }
}
