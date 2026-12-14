#!/bin/sh
set -eu

support="$HOME/Library/Application Support/appa"
model_dir="$support/models"
# The default English model, Cohere Transcribe 2 (Apache-2.0).
model="$model_dir/cohere-transcribe-2.0-Q8_0.gguf"
partial="$model.partial"
revision="c5ee570b152bafdede71a08da15a10526d889209"
# HF_ENDPOINT names an HTTPS Hugging Face mirror, checked like the app checks
# it; the checksum below still applies.
endpoint=$(printf '%s' "${HF_ENDPOINT:-}" | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')
endpoint=${endpoint:-https://huggingface.co}
while [ "${endpoint%/}" != "$endpoint" ]; do endpoint=${endpoint%/}; done
authority=${endpoint#https://}
authority=${authority%%/*}
case "$endpoint" in
  https://*) ;;
  *) echo "HF_ENDPOINT must be an https URL" >&2; exit 1 ;;
esac
case "$endpoint" in
  *'?'* | *'#'* | *[[:space:]]*) echo "HF_ENDPOINT must not contain a query, fragment, or spaces" >&2; exit 1 ;;
esac
case "$authority" in
  '' | :*) echo "HF_ENDPOINT has no host" >&2; exit 1 ;;
  *@*) echo "HF_ENDPOINT must not contain a user name or password" >&2; exit 1 ;;
esac
sha256="5541edf296d1c2eac72aa299d653ad750dc1161c8986e1a3df560c3f1507d9ca"

mkdir -p "$model_dir"
if [ -f "$model" ] && echo "$sha256  $model" | shasum -a 256 -c - >/dev/null 2>&1; then
  exit 0
fi
curl -fL --retry 3 --continue-at - \
  "$endpoint/handy-computer/cohere-transcribe-2.0-gguf/resolve/$revision/cohere-transcribe-2.0-Q8_0.gguf" \
  -o "$partial"
echo "$sha256  $partial" | shasum -a 256 -c -
mv "$partial" "$model"
