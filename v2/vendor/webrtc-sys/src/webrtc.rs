// Copyright 2025 LiveKit, Inc.
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use crate::impl_thread_safety;

#[cxx::bridge(namespace = "livekit_ffi")]
pub mod ffi {
    #[derive(Debug)]
    #[repr(i32)]
    pub enum MediaType {
        Audio,
        Video,
        Data,
        Unsupported,
    }

    #[derive(Debug)]
    #[repr(i32)]
    pub enum Priority {
        VeryLow,
        Low,
        Medium,
        High,
    }

    #[derive(Debug)]
    #[repr(i32)]
    pub enum RtpTransceiverDirection {
        SendRecv,
        SendOnly,
        RecvOnly,
        Inactive,
        Stopped,
    }

    #[derive(Debug)]
    #[repr(i32)]
    pub enum LoggingSeverity {
        Verbose,
        Info,
        Warning,
        Error,
        None,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[repr(i32)]
    pub enum VideoEncoderBackend {
        Auto,
        Software,
        Hardware,
        Nvenc,
        Vaapi,
        VideoToolbox,
        PreEncoded,
    }

    unsafe extern "C++" {
        include!("livekit/webrtc.h");

        type LogSink;

        fn create_random_uuid() -> String;
        fn set_mic_gate(level: f32);
        fn video_encoder_backend_list() -> Vec<VideoEncoderBackend>;
        fn new_log_sink(fnc: fn(String, LoggingSeverity), verbose: bool) -> UniquePtr<LogSink>;
    }

    extern "Rust" {
        fn filter_mic(samples: &mut [f32], rate: i32);
    }
}

impl_thread_safety!(ffi::LogSink, Send + Sync);

/// Linchat: what the app does to the microphone after WebRTC's own processing:
/// 10 ms at a time, one channel, on the scale of an `i16`, and the rate.
pub type MicFilter = Box<dyn FnMut(&mut [f32], i32) + Send>;

static MIC_FILTER: std::sync::Mutex<Option<MicFilter>> = std::sync::Mutex::new(None);

pub fn set_mic_filter(filter: Option<MicFilter>) {
    *MIC_FILTER.lock().unwrap_or_else(|e| e.into_inner()) = filter;
}

fn filter_mic(samples: &mut [f32], rate: i32) {
    // On the audio thread: while the app is changing it, this buffer goes as is.
    if let Ok(mut f) = MIC_FILTER.try_lock() {
        if let Some(f) = f.as_mut() {
            f(samples, rate);
        }
    }
}
