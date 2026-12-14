# Hex

<a href="https://opencode.ai"><picture><source media="(prefers-color-scheme: dark)" srcset="https://opencode.ai/brand/badges/opencode-built-with-g-dark-20.svg"><img alt="Built with OpenCode" src="https://opencode.ai/brand/badges/opencode-built-with-g-light-20.svg" height="20" /></picture></a>

Hex is local voice dictation for Mac, Windows and Linux. Hold a key, speak, and
it pastes.

## How it works

- hold the shortcut, speak, then let go
- Hex transcribes on your device and pastes into whatever app you're in
- the first run downloads a speech model; after that nothing leaves your machine
- experimental features live in Labs, at the bottom of the sidebar

## What it does

- hold the shortcut to dictate, or set Shortcut mode to Tap to start and stop
  with a press
- the text lands at the cursor in whatever app you're in
- Option-Shift-V pastes the last dictation again (Ctrl-Alt-V on Windows and Linux)
- History keeps your dictations, searchable, for 7 days by default
- Output runs every dictation through steps you choose (word replacements,
  built-in cleanups, your own scripts, an optional OpenCode rewrite), with
  different steps per app or website
- Vocabulary is one list of names Hex should know; Whisper and Qwen3-ASR read
  it while transcribing, Parakeet models read it with Labs › Vocabulary help
  on, and the OpenCode rewrite uses it
- Annotate records the screen while you draw and talk, on macOS, Linux and
  Windows (GNOME Wayland needs Labs › Annotate on GNOME)
- an authenticated local API and the [TypeScript SDK](sdk/typescript/README.md)
  transcribe with the same model, for your own tools
- Meetings records a call and writes the transcript on macOS, Windows and Linux (off by default)

Output and History:

<img src="docs/images/output.png" width="600" alt="Hex output: the steps every dictation runs, a Try box, and different steps per app">

<img src="docs/images/history.png" width="600" alt="Hex history: past dictations, a search field, and one entry's raw transcript, app, processing and model">

## Speech models

Hex downloads one model the first time it runs and transcribes with it on your
machine from then on. On an English system that's Parakeet Unified English: it
writes while you talk, so the text is ready when you let go. Other languages
start with the model recommended for them. That model also serves meetings and
`hex transcribe`.

Settings' picker offers more, among others:

- Parakeet v3: 25 European languages, and it hears which one you speak
- Cohere Transcribe 2: the fewest wrong words, in 14 languages, with auto-detect and word timing
- Whisper large-v3-turbo: almost any language, and it reads your vocabulary
- Qwen3-ASR 0.6B: Chinese and 29 more, and it reads your vocabulary
- Nemotron 3.5 ASR: writes while you talk, in 27 languages
- Granite Speech 5.0: IBM's model, seven languages, with punctuation
- one-language models: ivrit.ai Whisper for Hebrew, GigaAM v3 for Russian,
  NB-Whisper for Norwegian, KB-Whisper for Swedish, QwenCleo-ASR for Egyptian
  Arabic
- more English models: Parakeet v2 and Underdog Bark 3.0

Add a GGUF model of your own with "Add model file…" in the picker.

## Build from source

There are no published builds: build Hex from this repository. Hex never
checks for updates; pull and rebuild to update.

You need Rust 1.100 or newer (`rustup update stable`). On Debian or Ubuntu,
install the native build dependencies first:

```sh
sudo apt-get install -y clang cmake pkg-config python3 libasound2-dev \
  libssl-dev libgtk-3-dev libxkbcommon-x11-dev libx11-xcb-dev \
  libfontconfig1-dev libfreetype-dev libxcursor-dev libxi-dev \
  libxrandr-dev libopenblas-dev libvulkan-dev glslc libshaderc-dev
```

Then:

```sh
git clone https://github.com/akash-panda-dev/appa.git
cd appa
./scripts/setup.sh
```

- macOS (Apple silicon): `HEX_TEAM_ID=<your Apple team> HEX_LOCAL_BUILD=1 ./scripts/install-app.sh`
  builds `Hex.app` signed with your Developer ID and installs it in
  `/Applications`.
- Linux (x86_64, ARM64): `./scripts/install-linux.sh` builds Hex and installs
  it for your user ([`docs/linux.md`](docs/linux.md)).
- Windows (x64, ARM64): build with `scripts/build-windows.sh` from Git Bash,
  then wrap it with `scripts/build-windows-installer.ps1`
  ([`docs/windows.md`](docs/windows.md)).
- Nix (Linux): `nix profile add github:akash-panda-dev/appa`
  ([`docs/nix.md`](docs/nix.md)).

## Command line

`hex transcribe meeting.m4a` prints a recording's transcript, whether or not
the app is running. It reads WAV, AIFF, CAF, FLAC, MP3, AAC, Ogg, WebM, MKV, and
MP4/M4A/MOV, including a video's soundtrack. The same `hex` controls the
running app (`hex status`, `hex dictation`, `hex settings`); see
[`docs/cli.md`](docs/cli.md).

On macOS the CLI is inside the app. Link it somewhere on your `PATH` that you
own:

```sh
ln -s /Applications/Hex.app/Contents/MacOS/hex ~/.local/bin/hex
```

Linux and Windows installs put `hex` on your `PATH`.

## MCP server

Hex includes a built-in local Model Context Protocol (MCP) server. `hex mcp`
speaks MCP over stdio and serves the meetings Hex recorded on this machine,
read-only. It runs against Hex's local data without launching the app, needs no
API key, and sends no audio or text anywhere. Its tools are:

- `list_meetings`: recorded meetings, newest first
- `search_transcripts`: stemmed, fuzzy, BM25-ranked search over transcripts and notes
- `get_transcript`: a meeting as You/Them turns, optionally one time range or speaker
- `get_meeting_notes`: the stored title and summary, when there is one
- `get_chapters`: the topics a meeting moved through, when it has chapters

Each meeting is also a `hex-meeting://<meeting_id>` resource holding its
metadata, notes, and transcript as Markdown. Point an MCP client at it:

```json
{
  "mcpServers": {
    "hex": { "command": "hex", "args": ["mcp"] }
  }
}
```

The tools share their queries with `hex meetings`; see
[`docs/transcript-cli.md`](docs/transcript-cli.md).

More docs are in [`docs/`](docs/README.md).

## Contributing

[Open an issue](https://github.com/akash-panda-dev/appa/issues/new) describing
the bug or idea.

MIT licensed.
