# Vendored crates

Local copies of LiveKit's `libwebrtc` 0.3.51 and `webrtc-sys` 0.3.48
(Apache-2.0, see each crate's `Cargo.toml` and `webrtc-sys/NOTICE.md`), used
through `[patch.crates-io]` in the workspace `Cargo.toml`.

Changes from the published crates (2026-10-21):

- `webrtc-sys`: `AudioTrack::set_volume(double)` in `include/livekit/audio_track.h`,
  `src/audio_track.cpp` and the `src/audio_track.rs` bridge. It calls
  `AudioSourceInterface::SetVolume`, the playout gain of a remote track (0 to 10).
- `libwebrtc`: `RtcAudioTrack::set_volume` in `src/audio_track.rs` and
  `src/native/audio_track.rs`, exposing it.

Without it the app could only mute a person (`set_enabled`); per-person volume
up to 400% and the call output volume need the gain.

- `webrtc-sys` (2026-12-23): `src/video_encoder_factory.cpp` wraps the software
  encoders so they see at most 4 cores. libvpx used 8 busy-waiting threads per
  peer at 1920x1080 (machines with more than 8 cores) and the whole app froze.
  Check with `sala::tests::tela_para_varios_pares`.
- `webrtc-sys` and `libwebrtc` (2026-12-23): `PeerConnection::set_bitrate`, the
  floor and starting point of the bandwidth estimate. Without a floor one hiccup
  took the estimate to 30-100 kbps and the screen share stayed at 1 fps for
  about a minute.
- `webrtc-sys` (2026-12-23): `src/adm_proxy.cpp` remembers that WebRTC asked to
  record while platform recording is disabled (noise suppression on). Before,
  turning the suppression off mid-call left the microphone silent. Check with
  `sala_testes::troca_rnnoise_na_chamada`.
- `webrtc-sys` (2026-12-23): `src/rtp_sender.cpp` accepts and returns an empty
  track instead of crashing (`set_track(None)`, `track()` of a transceiver
  created by the other side's offer).
- `webrtc-sys` (2026-12-24): `AdmProxy::Terminate` in `src/adm_proxy.cpp` only
  stops playout and recording. WebRTC calls it when the last peer connection
  closes, and `Init` was a no-op, so after the other person left and came back
  (or anyone reconnected) in a call of two, nobody heard anybody. Check with
  `sala_testes::um_lado`, side B started twice while side A stays.
- `webrtc-sys` (2026-12-24): `src/shared_video_encoder.cpp` (new, VP8 only). The
  same screen was encoded once per viewer. Now the connections find each other by
  the source of the frame (`VideoFrame::id`, set in `src/video_track.cpp`) and
  its size: the first one to get a frame encodes it and the others send the same
  bytes, in order, starting at a keyframe. Whoever has less than half of the best
  bandwidth goes to a second encoder, so there are at most two per picture size.
  Check with `sala::tests::codificador_compartilhado`, also with lost packets
  (`tc qdisc add dev lo root netem loss 15%` inside `unshare -rn`), and
  `tela_para_varios_pares`. `LINCHAT_OWN_ENCODERS=1` goes back to one each.
- `webrtc-sys` (2026-12-24): direct TCP candidates are off
  (`to_native_rtc_configuration`). Each new connection makes the others gather
  again and TCP candidates pile up: with six peers the first connection checked
  7232 pairs (now 32) and the network thread took a whole core.
- `webrtc-sys` (2026-12-24): `src/peer_connection.cpp` accepts any certificate
  from a `turns:` server. WebRTC's own list of authorities does not have Let's
  Encrypt, so the relay over TLS never connected. Test: `only_by_relay`.
- `webrtc-sys` and `libwebrtc` (2026-12-24): `MicGate` in `src/adm_proxy.cpp`,
  between the platform microphone and WebRTC, and `native::set_mic_gate` (0 to
  100, 0 is off): the input sensitivity. Twin of `escuta::Porta`, used when the
  microphone comes from `linchat-audio` (settings, alone in a call, muted).
- `webrtc-sys` and `libwebrtc` (2026-12-24): `native::set_mic_filter`, what the
  app does to the microphone after WebRTC cancelled the echo (`MicFilter` in
  `src/peer_connection_factory.cpp`, `cliente/src/ruido.rs`). The noise
  suppression used to replace the microphone, and without echo cancelling
  whoever used speakers sent everybody's voice back at full volume.
- `webrtc-sys` and `libwebrtc` (2026-12-24): `revive_platform_adm` opens the
  sound of the system again when it stopped by itself. PulseAudio's side of
  WebRTC never notices that the sound server restarted.
- `webrtc-sys` and `libwebrtc` (2026-12-24): WebRTC's own log lines are only
  built when somebody reads them (`RUST_LOG=libwebrtc=debug`). They were all
  built, down to several per packet, and thrown away.

`smithay-clipboard` 0.7.3 (MIT), also local (2026-12-24): `src/dnd.rs` and the
`DataDeviceHandler` in `src/state.rs` accept files dragged from other programs and
tell the app (`dnd::listen`). winit 0.30 has no drag and drop on Wayland, and
some compositors only send it to the first `wl_data_device` of a program, which
is this crate's. Test: `scripts/ui-teste/fonte-de-arquivos.py` with `arrasta/`
(keep a virtual keyboard alive, `wtype -s 600000 -k Shift_L`: without a keyboard
on the seat this crate has no data device).

`smithay_clipboard::activate(token)` (`src/lib.rs`, `state.rs`, `worker.rs`) asks the
compositor to focus the window that last had the keyboard, with the xdg-activation
token of a clicked notification. winit cannot do that with a token from outside.
