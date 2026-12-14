# Downloads and Network Access

## Outbound Requests

Hex has no updater, telemetry, crash reporting, or usage pings, and talks to
no server of its own. The only HTTPS requests the desktop app makes, all
through `src/net`:

| Host | What | When |
| --- | --- | --- |
| `huggingface.co` (or `HF_ENDPOINT`) and its CDN | dictation and meeting speech models, pinned by revision and SHA-256 | when you install or switch to a model (onboarding, the model picker, `hex model install`) |
| `huggingface.co` (or `HF_ENDPOINT`) | the speech detector, pinned by SHA-256 | in the background right after the first model is prepared, until it is installed |
| `github.com` releases (`anomalyco/hex`, tag `model-cleanup-tagger-3`) | the cleanup tagger model, pinned by SHA-256 | once, when Clean up what I say runs without it installed |
| `github.com` releases (`k2-fsa/sherpa-onnx`) | the CAM++ speaker-embedding model, pinned by SHA-256 | once, when Speaker names first needs it for a recorded meeting |
| any host your `hex.config.ts` names | transforms' `fetch` | only from a script you approved by content hash (`personal_commands/trust`) |

On Windows, finding the proxy may make WinHTTP fetch the network's PAC file
or WPAD answer. Links Hex shows (OpenCode, model sources, Labs feedback,
these docs) open in your browser only when you click them.

## Network Recovery

Managed networks may need to allow:

- GitHub release downloads and their asset delivery host for the cleanup
  model (while Clean up what I say is on and can run: Language is English, or
  Auto with a model that reports the language it heard: Whisper, Qwen3-ASR, or
  Cohere Transcribe 2) and the Speaker names model.
- `huggingface.co` and its model download CDN for dictation-model setup.
  Where huggingface.co is blocked or slow, set `HF_ENDPOINT` to an HTTPS
  Hugging Face mirror (for example `HF_ENDPOINT=https://hf-mirror.com`) in
  the environment Hex starts from; model and speech-detector downloads then
  go there, and failures name that host. Every file is still checked against
  its pinned SHA-256, so a mirror can't change what Hex runs. Hex reads it
  once per run, at the first model download (restart Hex after changing it); an `http://` URL, a user name or password, a query, or an
  unparseable value is ignored (logged) and Hex uses huggingface.co. Source
  and license links always point at huggingface.co. Unset it to go back.
  `scripts/setup-parakeet.sh` honours it too, with the same rules (surrounding
  whitespace and trailing slashes are trimmed), but refuses an invalid value
  instead of falling back. Choosing a model file stays the
  fallback when no host is reachable.

On Windows, Hex's HTTPS (downloads, transforms' `fetch`) asks
Schannel for TLS 1.2 at most: through some managed proxies, TLS 1.3
connections failed mid-download with `SEC_E_INVALID_TOKEN` (os error
-2146893048) or a reset, while TLS 1.2 succeeded (#3593).

On September 11, 2026, a HEAD request for the pinned default Parakeet Unified
English artifact followed `huggingface.co` to `us.aws.cdn.hf.co` and returned
HTTP 200. This is an observed delivery host, not a permanent exhaustive CDN list.
No model body was downloaded for that check.

Model downloads and transformation scripts' `fetch` go through
Hex's own HTTPS client (`src/net.rs`, #894), which behaves like a browser on a
managed network:

- Proxy: `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, and `NO_PROXY` on every OS
  (upper or lower case), else the system's settings. Windows: the signed-in
  user's proxy (Settings › Network › Proxy, Internet Options), its PAC file or
  WPAD, then the machine's WinHTTP proxy (`netsh winhttp set proxy`). macOS:
  the network's HTTP and HTTPS proxies and their exceptions; a PAC file isn't
  evaluated, so Hex passes over it to the next HTTP or HTTPS proxy in the list
  (#1235), and a PAC-only network needs `HTTPS_PROXY`. Linux: the environment only. A proxy that
  needs a sign-in (NTLM, Kerberos) fails with "the proxy needs a sign-in".
- TLS: the platform's own (SChannel, Security.framework, OpenSSL) with the
  system's trusted roots, so a TLS-inspecting firewall whose root certificate
  IT installed is trusted. A missing root shows as "the certificate isn't
  trusted".
- Failures: one line naming the host, the proxy, and the cause ("Couldn't
  reach huggingface.co through the proxy proxy.corp:8080: …"), then what to
  try. Hex's log names each host's proxy (without its user name or password)
  and the setting it came from: the environment (or `NO_PROXY`), the Windows
  user's PAC file or WPAD, the Windows user's settings, the machine's WinHTTP
  proxy, or macOS' network settings. When `NO_PROXY`, a Windows PAC answer, or
  a Windows bypass list sends a host direct, the log says so and names the
  setting. Otherwise a host Hex reaches without a proxy isn't logged (on macOS
  that includes the network's exceptions list and PAC-only networks).
  Hex tries a host's addresses alternating IPv6 and IPv4, as browsers do,
  so a network whose IPv6 route to one host is down (Windows lists IPv6
  first) still connects over IPv4 instead of timing out (#3861).
  Downloads go in ranged pieces over one kept-alive connection per host,
  with a 5 minute bound each, so a stalled connection fails instead of
  hanging, and resume where they stopped. Pieces start at 8 MB and double,
  up to 64 MB, while each arrives within a minute; a failure starts over at
  8 MB on a new connection.

Observed on Linux: the speech detector and a `fetch` worked directly, through mitmproxy with its root in
the trust bundle, and with `NO_PROXY` past a dead proxy; with the root
missing each failed naming the certificate, and with a dead proxy each named
the refused proxy. Not observed: Windows' and macOS' system proxy settings on
a real managed network (the Windows code is cross-compiled only).

After restoring model-host access, retry preparation in Settings. Transfer failures preserve partial downloads.

