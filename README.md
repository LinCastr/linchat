<p align="center">
  <img src="logo/linchat-icone.png" alt="Linchat Logo" width="128">
</p>

# Linchat

Voice, video and text chat for groups of friends, with a self-hostable server and a native Linux client.
Direct messages and groups, calls that ring, profiles with game lists, and **screen sharing with per-application (or whole-PC) audio on Wayland**.

<p align="center">
  <img src="docs/call.png" alt="A call with a shared screen" width="800">
</p>

## Features

- **Conversations:** direct messages and groups with replies, reactions, pins, edits, forwarding, favorites, message formatting, link previews, polls with a deadline, search with filters, and files up to 200 MB. Whatever is sent while the network is down goes out when it comes back.
- **Calls:** ringing, mute, deafen, push-to-talk, input sensitivity, echo cancelling together with noise suppression, volume of each person, camera and soundboard. The call goes on while you read another conversation, and comes back by itself after a network drop.
- **Screen sharing:** the screen or a window, at up to 1080p60, with the sound of the applications you pick (or of the whole PC, never of the call itself). A stream can be opened in a window of its own.
- **Profiles:** avatar and banner (images or GIFs), decorations and effects, custom status, the game being played or the music being heard, game lists, a wall.
- **Chess:** games between friends with clocks, premoves and spectators, games against the computer, and a review that rates each move.
- **Extras:** daily Wordle, whiteboard, wheel.
- **Desktop:** tray, notifications that open the conversation or answer the call, themes (including Wallust), global shortcuts, and it updates itself.

## Repository layout

| Path | What |
|---|---|
| `server.js`, `chess.js`, `wordle-words.txt` | Server (Node.js, only dependency: `ws`). |
| `v2/cliente` | Native client (Rust, [iced](https://iced.rs), `libwebrtc`). |
| `v2/linchat-audio` | Helper process: PipeWire per-app audio and screen video from the portal. It must stay a separate binary (it cannot link `libwebrtc`). |
| `public/` | Minimal landing page served by the server. |
| `v2/vendor` | Patched copies of `libwebrtc`, `webrtc-sys` and `smithay-clipboard`; its README says what changed and why. |
| `scripts/` | Smoke tests and install scripts. |
| `packaging/` | Arch (PKGBUILD) and AppImage recipes. |

## Install the client (Linux)

```bash
curl -fsSL https://raw.githubusercontent.com/LinCastr/linchat/main/install.sh | bash
```

Or download `linchat-<version>-linux-x86_64.tar.gz` from the [releases](https://github.com/LinCastr/linchat-releases/releases), extract it and run `./install.sh`.

Requirements: x86_64, glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36), PipeWire, `xdg-desktop-portal` with a ScreenCast backend (e.g. `xdg-desktop-portal-hyprland`), `wpctl` for system volume.
The app checks for a new release every time it opens and **updates itself** (it downloads the tarball, verifies the SHA-256 published with the release, swaps the binaries and restarts). *Settings → Sistema → Verificar atualização* does the same on demand. Installs in a read-only location (e.g. `/usr/bin` via a package) cannot self-update; use your package manager.

## Build from source

Prerequisites: Rust, clang 21 or newer (the prebuilt `libwebrtc` asks for it) and the headers of PipeWire, OpenSSL, glib, X11, GBM, xkbcommon and V4L2. `.github/workflows/v2.yml` has the exact packages for Ubuntu.

```bash
make            # release build
make check      # desktop file validation + clippy
make test       # unit tests
./scripts/install-desktop.sh --user
```

## Run a server

```bash
npm install ws
TURN_HOST=turn.example.com PORT=8090 node server.js
```

State lives in `chatdata/` and a few dot files next to `server.js`; **never delete them**. Optional files, all git-ignored: `.turn.json` (`{"secret": "..."}`, the `static-auth-secret` of a [coturn](https://github.com/coturn/coturn) with `use-auth-secret`; without it, people behind strict networks may not connect), `.giphy.json` (GIF search) and `.steamgriddb.json` (game covers). The client asks for the server's address with `LINCHAT_SERVIDOR=https://chat.example.com`. Put it behind a TLS reverse proxy (nginx) and set `client_max_body_size 200m`.

Server checks (run against a disposable copy):

```bash
TURN_SECRET=test WORDLE_PALAVRA=crane TOQUE_MS=1500 AVISOS_GRACA_MS=300 XADREZ_MINUTO_MS=700 PORT=8099 node server.js &
node scripts/conversas-smoke-test.js http://localhost:8099
node scripts/arquivos-smoke-test.js http://localhost:8099
node scripts/xadrez-smoke-test.js http://localhost:8099
node scripts/previa-smoke-test.js
```

## Credits

- Fonts: Figtree, Lilita One and the ones for display names, all under the SIL Open Font License (texts next to the files).
- Icons: [Lucide](https://lucide.dev) (ISC) and Material Symbols (Apache-2.0).
- Chess: [chess.js](https://github.com/jhlywa/chess.js) (BSD-2-Clause), [cozy-chess](https://github.com/analog-hors/cozy-chess) (MIT), opening names from [chess-openings](https://github.com/lichess-org/chess-openings) (CC0). [Stockfish](https://stockfishchess.org) (GPL-3.0) is not part of the package: the app downloads it from the official page when a review is asked for.
- Emoji names: [gemoji](https://github.com/github/gemoji) (MIT) and Unicode CLDR.
- Noise suppression: [nnnoiseless](https://github.com/jneem/nnnoiseless) (BSD-3-Clause), a port of RNNoise.
- Wordle word list: Stanford GraphBase.
