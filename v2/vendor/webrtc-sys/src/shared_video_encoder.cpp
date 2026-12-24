#include "livekit/shared_video_encoder.h"

#include <algorithm>
#include <atomic>
#include <deque>
#include <map>
#include <optional>
#include <tuple>
#include <utility>
#include <vector>

#include "api/video/encoded_image.h"
#include "api/video/video_frame.h"
#include "modules/video_coding/include/video_codec_interface.h"
#include "modules/video_coding/include/video_error_codes.h"
#include "rtc_base/logging.h"
#include "rtc_base/synchronization/mutex.h"
#include "rtc_base/time_utils.h"

namespace livekit_ffi {
namespace {

using webrtc::VideoEncoder;
using webrtc::VideoFrame;
using webrtc::VideoFrameType;

// Two frames closer than this are the same one (each connection repeats a
// still picture on its own clock).
constexpr int64_t kSameFrameUs = 4'000;
// How far behind somebody may be and still be served from what was kept.
constexpr size_t kKept = 12;
// Between keyframes asked by whoever is losing packets.
constexpr int64_t kKeyframeGapUs = 300'000;
// Somebody whose connection takes less than half of what the best one takes
// goes to a second encoder, or everybody would get their quality.
constexpr double kToSlow = 0.5;
constexpr double kToFast = 0.75;
constexpr int64_t kToSlowUs = 3'000'000;
constexpr int64_t kToFastUs = 4'000'000;

struct Encoded {
  int64_t seq;
  int64_t time_us;
  bool key;
  webrtc::EncodedImage image;
  webrtc::CodecSpecificInfo info;
};

bool HasKey(const std::vector<VideoFrameType>* types) {
  return types && std::find(types->begin(), types->end(),
                            VideoFrameType::kVideoFrameKey) != types->end();
}

// The real encoder and the last frames that came out of it.
class Core final : public webrtc::EncodedImageCallback {
 public:
  ~Core() override {
    if (encoder_) {
      encoder_->Release();
    }
  }

  // Frames for somebody who already has everything up to `seen` (-1: nothing).
  // `seen` moves to what they get now. Nothing from before `sent_us` goes out:
  // time cannot go back for whoever changed encoders.
  int32_t Encode(const VideoFrame& frame,
                 bool key,
                 const EncoderMaker& make,
                 const webrtc::VideoCodec& codec,
                 const VideoEncoder::Settings& settings,
                 const VideoEncoder::RateControlParameters& rates,
                 int64_t& seen,
                 int64_t sent_us,
                 std::vector<Encoded>& out) {
    webrtc::MutexLock lock(&mutex_);
    if (!encoder_) {
      auto encoder = make();
      if (!encoder) {
        return WEBRTC_VIDEO_CODEC_ERROR;
      }
      int r = encoder->InitEncode(&codec, settings);
      if (r != WEBRTC_VIDEO_CODEC_OK) {
        return r;
      }
      encoder->RegisterEncodeCompleteCallback(this);
      encoder_ = std::move(encoder);
    }
    wants_key_ |= key;
    const int64_t time = frame.timestamp_us();
    if (last_time_ < 0 || time > last_time_ + kSameFrameUs) {
      const int64_t now = webrtc::TimeMicros();
      const bool now_key =
          last_time_ < 0 ||
          (wants_key_ && now - last_key_at_ >= kKeyframeGapUs);
      if (rates.bitrate != rates_.bitrate ||
          rates.framerate_fps != rates_.framerate_fps) {
        rates_ = rates;
        encoder_->SetRates(rates_);
      }
      last_time_ = time;
      std::vector<VideoFrameType> types{now_key
                                            ? VideoFrameType::kVideoFrameKey
                                            : VideoFrameType::kVideoFrameDelta};
      int32_t r = encoder_->Encode(frame, &types);
      if (r != WEBRTC_VIDEO_CODEC_OK) {
        return r;
      }
    }

    // Everything after `seen`, if none is missing; else from the last keyframe.
    auto from = std::find_if(kept_.begin(), kept_.end(),
                             [&](const Encoded& e) { return e.seq > seen; });
    if (seen < 0 || (from == kept_.begin() && !kept_.empty() &&
                     from->seq > seen + 1)) {
      seen = -1;
      auto last_key = std::find_if(kept_.rbegin(), kept_.rend(),
                                   [&](const Encoded& e) {
                                     return e.key && e.time_us > sent_us;
                                   });
      from = last_key == kept_.rend() ? kept_.end() : last_key.base() - 1;
      wants_key_ |= from == kept_.end();
    }
    for (; from != kept_.end() && from->time_us <= time + kSameFrameUs;
         ++from) {
      out.push_back(*from);
      seen = from->seq;
    }
    return WEBRTC_VIDEO_CODEC_OK;
  }

  Result OnEncodedImage(const webrtc::EncodedImage& image,
                        const webrtc::CodecSpecificInfo* info) override {
    const bool key = image._frameType == VideoFrameType::kVideoFrameKey;
    if (key) {
      wants_key_ = false;
      last_key_at_ = webrtc::TimeMicros();
    }
    kept_.push_back(Encoded{next_seq_++, last_time_, key, image,
                            info ? *info : webrtc::CodecSpecificInfo()});
    if (kept_.size() > kKept) {
      kept_.pop_front();
    }
    return Result(Result::OK, image.RtpTimestamp());
  }

  // Each member finds out that nothing came for its frame (see `Encode` below).
  void OnFrameDropped(uint32_t, int, bool) override {}

 private:
  // Held while encoding: whoever comes for the same frame waits for it here.
  // The callback runs inside `Encode`, already under it.
  webrtc::Mutex mutex_;
  std::unique_ptr<VideoEncoder> encoder_;
  VideoEncoder::RateControlParameters rates_;
  std::deque<Encoded> kept_;
  int64_t next_seq_ = 0;
  int64_t last_time_ = -1;
  int64_t last_key_at_ = 0;
  bool wants_key_ = true;
};

// Source, width, height, and whether it is the encoder of the slow ones.
using Key = std::tuple<uint16_t, int, int, bool>;

class SharedEncoder;

struct Registry {
  webrtc::Mutex mutex;
  std::map<Key, std::weak_ptr<Core>> cores;
  struct Member {
    Key key;
    VideoEncoder::RateControlParameters rates;
  };
  std::map<const SharedEncoder*, Member> members;
};

Registry& TheRegistry() {
  static Registry* r = new Registry();
  return *r;
}

class SharedEncoder final : public VideoEncoder {
 public:
  explicit SharedEncoder(EncoderMaker make)
      : make_(std::move(make)),
        own_(make_()),
        info_(own_ ? own_->GetEncoderInfo() : EncoderInfo()) {}

  ~SharedEncoder() override { Leave(); }

  void SetFecControllerOverride(webrtc::FecControllerOverride*) override {}

  int InitEncode(const webrtc::VideoCodec* codec,
                 const Settings& settings) override {
    Leave();
    if (!codec || !own_) {
      return WEBRTC_VIDEO_CODEC_ERR_PARAMETER;
    }
    // Only for what it says of itself, and to refuse what it would refuse.
    int r = own_->InitEncode(codec, settings);
    info_ = own_->GetEncoderInfo();
    alone_ = codec->numberOfSimulcastStreams > 1;
    if (r != WEBRTC_VIDEO_CODEC_OK || alone_) {
      return r;
    }
    own_->Release();
    codec_ = *codec;
    settings_.emplace(settings);
    return WEBRTC_VIDEO_CODEC_OK;
  }

  int32_t RegisterEncodeCompleteCallback(
      webrtc::EncodedImageCallback* callback) override {
    callback_ = callback;
    return own_->RegisterEncodeCompleteCallback(callback);
  }

  int32_t Release() override {
    Leave();
    settings_.reset();
    return own_->Release();
  }

  int32_t Encode(const VideoFrame& frame,
                 const std::vector<VideoFrameType>* types) override {
    if (alone_) {
      return own_->Encode(frame, types);
    }
    if (!settings_ || !callback_) {
      return WEBRTC_VIDEO_CODEC_UNINITIALIZED;
    }
    if (frame.id() == VideoFrame::kNotSetId) {
      // A source that does not say who it is cannot be shared.
      int r = own_->InitEncode(&codec_, *settings_);
      if (r != WEBRTC_VIDEO_CODEC_OK) {
        return r;
      }
      own_->RegisterEncodeCompleteCallback(callback_);
      own_->SetRates(rates_);
      alone_ = true;
      return own_->Encode(frame, types);
    }

    RateControlParameters rates = Join(frame.id());
    std::vector<Encoded> out;
    int32_t r = core_->Encode(frame, HasKey(types), make_, codec_, *settings_,
                              rates, seen_, sent_us_, out);
    // Outside the lock: the callback sends the packets.
    bool sent = false;
    for (Encoded& e : out) {
      const int64_t ago = frame.timestamp_us() - e.time_us;
      const bool same = ago <= kSameFrameUs;
      sent |= same;
      // Each connection counts RTP time from its own zero.
      e.image.SetRtpTimestamp(
          frame.rtp_timestamp() -
          (same ? 0 : static_cast<uint32_t>(ago * 9 / 100)));
      callback_->OnEncodedImage(e.image, &e.info);
      sent_us_ = e.time_us;
    }
    if (r == WEBRTC_VIDEO_CODEC_OK && !sent) {
      callback_->OnFrameDropped(frame.rtp_timestamp(), 0, true);
    }
    return r;
  }

  void SetRates(const RateControlParameters& rates) override {
    rates_ = rates;
    if (alone_) {
      own_->SetRates(rates);
      return;
    }
    Registry& reg = TheRegistry();
    webrtc::MutexLock lock(&reg.mutex);
    auto me = reg.members.find(this);
    if (me != reg.members.end()) {
      me->second.rates = rates;
    }
  }

  EncoderInfo GetEncoderInfo() const override {
    return alone_ ? own_->GetEncoderInfo() : info_;
  }

 private:
  void Leave() {
    {
      Registry& reg = TheRegistry();
      webrtc::MutexLock lock(&reg.mutex);
      reg.members.erase(this);
    }
    core_ = nullptr;
    seen_ = -1;
    drifting_since_ = 0;
  }

  // Finds (or changes) the encoder this one belongs to and returns the rate it
  // should run at: what the slowest of its members can take.
  RateControlParameters Join(uint16_t source) {
    Registry& reg = TheRegistry();
    webrtc::MutexLock lock(&reg.mutex);
    const double mine = rates_.bitrate.get_sum_bps();
    double best = 0;
    for (const auto& [who, m] : reg.members) {
      if (who != this && SameSource(m.key, source)) {
        best = std::max<double>(best, m.rates.bitrate.get_sum_bps());
      }
    }
    bool slow = false;
    if (!core_ || !SameSource(key_, source)) {
      // Whoever arrives still does not know its own speed.
      slow = mine < best * kToFast;
      drifting_since_ = 0;
    } else {
      slow = std::get<3>(key_);
      const bool drifting =
          mine > 0 && (slow ? mine >= best * kToFast : mine < best * kToSlow);
      const int64_t now = webrtc::TimeMicros();
      if (!drifting) {
        drifting_since_ = 0;
      } else if (drifting_since_ == 0) {
        drifting_since_ = now;
      } else if (now - drifting_since_ > (slow ? kToFastUs : kToSlowUs)) {
        slow = !slow;
        drifting_since_ = 0;
      }
    }
    const Key key{source, codec_.width, codec_.height, slow};
    if (!core_ || key != key_) {
      std::weak_ptr<Core>& place = reg.cores[key];
      core_ = place.lock();
      const bool found = core_ != nullptr;
      if (!found) {
        core_ = std::make_shared<Core>();
        place = core_;
      }
      key_ = key;
      seen_ = -1;
      RTC_LOG(LS_INFO) << "[shared encoder] source " << source << " "
                       << codec_.width << "x" << codec_.height
                       << (slow ? " slow" : "") << (found ? " joined" : " new");
      for (auto it = reg.cores.begin(); it != reg.cores.end();) {
        it = it->second.expired() ? reg.cores.erase(it) : std::next(it);
      }
    }
    reg.members[this] = {key_, rates_};

    RateControlParameters least = rates_;
    double fps = rates_.framerate_fps;
    for (const auto& [_, m] : reg.members) {
      const uint32_t theirs = m.rates.bitrate.get_sum_bps();
      if (m.key != key_ || theirs == 0) {
        continue;
      }
      fps = std::max(fps, m.rates.framerate_fps);
      if (least.bitrate.get_sum_bps() == 0 ||
          theirs < least.bitrate.get_sum_bps()) {
        least = m.rates;
      }
    }
    least.framerate_fps = fps;
    return least;
  }

  bool SameSource(const Key& k, uint16_t source) const {
    return std::get<0>(k) == source && std::get<1>(k) == codec_.width &&
           std::get<2>(k) == codec_.height;
  }

  const EncoderMaker make_;
  const std::unique_ptr<VideoEncoder> own_;
  EncoderInfo info_;
  bool alone_ = false;
  webrtc::VideoCodec codec_;
  std::optional<Settings> settings_;
  webrtc::EncodedImageCallback* callback_ = nullptr;
  RateControlParameters rates_;
  std::shared_ptr<Core> core_;
  Key key_;
  int64_t seen_ = -1;
  int64_t sent_us_ = -1;
  int64_t drifting_since_ = 0;
};

}  // namespace

std::unique_ptr<VideoEncoder> MakeSharedEncoder(EncoderMaker make) {
  return std::make_unique<SharedEncoder>(std::move(make));
}

uint16_t NextVideoSourceId() {
  static std::atomic<uint16_t> last{0};
  uint16_t id;
  do {
    id = ++last;
  } while (id == VideoFrame::kNotSetId);
  return id;
}

}  // namespace livekit_ffi
