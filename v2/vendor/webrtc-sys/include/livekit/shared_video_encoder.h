// Linchat: one encoder for everybody watching the same source.
#pragma once

#include <functional>
#include <memory>

#include "api/video_codecs/video_encoder.h"

namespace livekit_ffi {

using EncoderMaker = std::function<std::unique_ptr<webrtc::VideoEncoder>()>;

// A peer connection has its own video encoder, so a screen shared with six
// people was encoded six times. The encoders made here find each other by the
// source of the frame (`VideoFrame::id`) and its size: the first to get a
// frame encodes it, the others send the same bytes.
std::unique_ptr<webrtc::VideoEncoder> MakeSharedEncoder(EncoderMaker make);

// Number for `VideoFrame::id`, one per source, never 0 ("not set").
uint16_t NextVideoSourceId();

}  // namespace livekit_ffi
