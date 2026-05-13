//! macOS system audio capture via ScreenCaptureKit, on raw `objc2` bindings.
//!
//! We avoid the higher-level `screencapturekit` crate because its Swift
//! bridge transitively requires Xcode's Swift SDK overlays (libswiftCore,
//! libswiftFoundation, libswiftAVFoundation, …). On modern macOS with
//! Command Line Tools only, those don't exist, so a 12 GB Xcode install
//! would otherwise be required just to compile us. Going through pure
//! Objective-C bindings sidesteps Swift entirely.
//!
//! ## What ScreenCaptureKit does for us
//!
//! Even though we don't want video, SCK forces us to pick a display.
//! We minimise the video path to 2×2 px at 1 fps and never read it. The
//! audio path is what we want: 48 kHz f32 stereo PCM in `CMSampleBuffer`s,
//! delivered on a dispatch queue. We downmix to mono in the callback and
//! push onto a `crossbeam-channel` for the pipeline to consume.
//!
//! ## Self-exclusion
//!
//! `setExcludesCurrentProcessAudio(true)` keeps Promptly's own sounds
//! (alerts, notifications) out of the transcript — critical so the
//! model doesn't end up transcribing its own UI noises.
//!
//! ## Permission
//!
//! Requires Screen Recording. macOS prompts on the first call to
//! `getShareableContentWithCompletionHandler:`. Grants don't apply to
//! the running PID — user must restart the app after granting.

/// One block of mono f32 audio at the source's native sample rate.
/// Defined locally to keep this crate independent of `promptly-core`
/// (avoids a workspace dependency cycle).
pub struct CaptureFrame {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct CaptureError(pub String);

#[cfg(not(target_os = "macos"))]
mod stub {
    use crossbeam_channel::Sender;
    use super::{CaptureError, CaptureFrame};

    pub struct SystemAudioMac;

    impl SystemAudioMac {
        pub fn start(_tx: Sender<CaptureFrame>) -> Result<Self, CaptureError> {
            Err(CaptureError("system audio is macOS-only in this crate".into()))
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub use stub::SystemAudioMac;

#[cfg(target_os = "macos")]
mod imp {
    use super::{CaptureError, CaptureFrame};
    use block2::RcBlock;
    use crossbeam_channel::Sender;
    use dispatch2::DispatchQueue;
    use objc2::{
        define_class, msg_send, rc::Retained, runtime::ProtocolObject, AllocAnyThread, DefinedClass,
    };
    use objc2_core_audio_types::AudioBufferList;
    use objc2_core_media::CMSampleBuffer;
    use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
    use objc2_screen_capture_kit::{
        SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamOutput,
        SCStreamOutputType,
    };
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex as StdMutex};
    use std::time::Duration;

    const SAMPLE_RATE: u32 = 48_000;
    const CHANNELS: u16 = 2;

    /// Held by `Pipeline`; drop = stop capture.
    ///
    /// `Retained<SCStream>` and `Retained<AudioOutput>` are not `Send`/`Sync`
    /// in objc2's safety model. SCK itself is thread-safe for `stopCapture…`
    /// and for the implicit `release` on drop: the underlying ObjC object
    /// uses internal locking on all the methods we call. We never mutate
    /// the stream after `start`, so we manually mark this struct.
    pub struct SystemAudioMac {
        stream: Retained<SCStream>,
        _output: Retained<AudioOutput>,
        stopping: Arc<AtomicBool>,
    }
    unsafe impl Send for SystemAudioMac {}
    unsafe impl Sync for SystemAudioMac {}

    impl SystemAudioMac {
        pub fn start(tx: Sender<CaptureFrame>) -> Result<Self, CaptureError> {
            // 1. Resolve a display synchronously (the SCK API is async; we
            //    block on a one-shot rendezvous).
            let display = block_on_shareable_content_first_display()?;

            // 2. Build the content filter (any display works; we discard frames).
            let filter: Retained<SCContentFilter> = unsafe {
                let empty: Retained<NSArray<_>> = NSArray::new();
                let alloc = SCContentFilter::alloc();
                SCContentFilter::initWithDisplay_excludingWindows(alloc, &display, &empty)
            };

            // 3. Configure the stream — audio on, video shrunk to a token frame.
            let config: Retained<SCStreamConfiguration> = unsafe {
                let alloc = SCStreamConfiguration::alloc();
                let cfg: Retained<SCStreamConfiguration> = msg_send![alloc, init];
                cfg.setWidth(2);
                cfg.setHeight(2);
                cfg.setMinimumFrameInterval(objc2_core_media::CMTime {
                    value: 1,
                    timescale: 1,
                    flags: objc2_core_media::CMTimeFlags::Valid,
                    epoch: 0,
                });
                cfg.setCapturesAudio(true);
                cfg.setExcludesCurrentProcessAudio(true);
                cfg.setSampleRate(SAMPLE_RATE as isize);
                cfg.setChannelCount(CHANNELS as isize);
                cfg
            };

            // 4. Create the stream with no delegate (we only need audio output).
            let stream: Retained<SCStream> = unsafe {
                let alloc = SCStream::alloc();
                SCStream::initWithFilter_configuration_delegate(alloc, &filter, &config, None)
            };

            // 5. Build our SCStreamOutput-conforming class and register it.
            let stopping = Arc::new(AtomicBool::new(false));
            let output_inner = AudioOutputState {
                tx,
                stopping: stopping.clone(),
            };
            let output = AudioOutput::new(output_inner);
            let proto: &ProtocolObject<dyn SCStreamOutput> =
                ProtocolObject::from_ref(&*output);

            // SCK requires a dispatch queue for sample delivery.
            let queue = DispatchQueue::new("dev.promptly.scstream", None);

            unsafe {
                let _: () = msg_send![
                    &*stream,
                    addStreamOutput: proto,
                    type: SCStreamOutputType::Audio,
                    sampleHandlerQueue: &*queue,
                    error: std::ptr::null_mut::<*mut NSError>(),
                ];
            }

            // 6. Start capture, blocking on the completion handler.
            block_on_start(&stream)?;

            tracing::info!(sample_rate = SAMPLE_RATE, channels = CHANNELS, "SCStream audio started");

            Ok(Self {
                stream,
                _output: output,
                stopping,
            })
        }
    }

    impl Drop for SystemAudioMac {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Relaxed);
            // Best-effort stop; SCK lets us drop without explicit stop, but
            // calling it shortens the teardown latency.
            unsafe {
                let stream = &self.stream;
                let block = RcBlock::new(move |_err: *mut NSError| {});
                let _: () = msg_send![&**stream, stopCaptureWithCompletionHandler: &*block];
            }
        }
    }

    // ---- Helpers ----

    fn block_on_shareable_content_first_display(
    ) -> Result<Retained<objc2_screen_capture_kit::SCDisplay>, CaptureError> {
        let (done_tx, done_rx) = crossbeam_channel::bounded::<
            Result<Retained<objc2_screen_capture_kit::SCDisplay>, String>,
        >(1);
        let cell: Arc<StdMutex<Option<_>>> = Arc::new(StdMutex::new(Some(done_tx)));
        let cell_b = cell.clone();

        let block = RcBlock::new(
            move |content: *mut SCShareableContent, err: *mut NSError| {
                let send = match cell_b.lock().unwrap().take() {
                    Some(s) => s,
                    None => return,
                };
                if !err.is_null() {
                    let nserr = unsafe { Retained::retain(err) };
                    let desc = nserr
                        .map(|e| e.localizedDescription().to_string())
                        .unwrap_or_else(|| "unknown SCShareableContent error".into());
                    let _ = send.send(Err(desc));
                    return;
                }
                if content.is_null() {
                    let _ = send.send(Err("SCShareableContent: null content".into()));
                    return;
                }
                let content = unsafe { Retained::retain(content) }
                    .expect("non-null SCShareableContent");
                let displays = unsafe { content.displays() };
                if displays.len() == 0 {
                    let _ = send.send(Err("no displays available".into()));
                    return;
                }
                let display = displays.objectAtIndex(0);
                let _ = send.send(Ok(display));
            },
        );

        unsafe {
            SCShareableContent::getShareableContentWithCompletionHandler(&block);
        }

        match done_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(d)) => Ok(d),
            Ok(Err(msg)) => Err(CaptureError(msg)),
            Err(_) => Err(CaptureError(
                "SCShareableContent timed out (15 s) — likely a permission denial".into(),
            )),
        }
    }

    fn block_on_start(stream: &SCStream) -> Result<(), CaptureError> {
        let (done_tx, done_rx) = crossbeam_channel::bounded::<Result<(), String>>(1);
        let cell: Arc<StdMutex<Option<_>>> = Arc::new(StdMutex::new(Some(done_tx)));
        let cell_b = cell.clone();

        let block = RcBlock::new(move |err: *mut NSError| {
            let send = match cell_b.lock().unwrap().take() {
                Some(s) => s,
                None => return,
            };
            if err.is_null() {
                let _ = send.send(Ok(()));
            } else {
                let nserr = unsafe { Retained::retain(err) };
                let desc = nserr
                    .map(|e| e.localizedDescription().to_string())
                    .unwrap_or_else(|| "unknown start_capture error".into());
                let _ = send.send(Err(desc));
            }
        });

        unsafe {
            let _: () = msg_send![stream, startCaptureWithCompletionHandler: &*block];
        }

        match done_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(msg)) => Err(CaptureError(msg)),
            Err(_) => Err(CaptureError("startCapture timed out (15 s)".into())),
        }
    }

    // ---- SCStreamOutput-conforming class ----

    struct AudioOutputState {
        tx: Sender<CaptureFrame>,
        stopping: Arc<AtomicBool>,
    }

    define_class!(
        /// SCStreamOutput-conforming class. ScreenCaptureKit invokes
        /// `stream:didOutputSampleBuffer:ofType:` on the dispatch queue
        /// we registered.
        #[unsafe(super(NSObject))]
        #[name = "PromptlyAudioOutput"]
        #[ivars = AudioOutputState]
        struct AudioOutput;

        unsafe impl NSObjectProtocol for AudioOutput {}

        unsafe impl SCStreamOutput for AudioOutput {
            #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
            unsafe fn stream_did_output(
                &self,
                _stream: &SCStream,
                sample_buffer: &CMSampleBuffer,
                kind: SCStreamOutputType,
            ) {
                if kind != SCStreamOutputType::Audio {
                    return;
                }
                let st = self.ivars();
                forward_audio(sample_buffer, &st.tx, &st.stopping);
            }
        }
    );

    impl AudioOutput {
        fn new(state: AudioOutputState) -> Retained<Self> {
            let this = Self::alloc().set_ivars(state);
            unsafe { msg_send![super(this), init] }
        }
    }

    fn forward_audio(
        sample: &CMSampleBuffer,
        tx: &Sender<CaptureFrame>,
        stopping: &AtomicBool,
    ) {
        // 1. Ask CoreMedia for the AudioBufferList. We need to first call
        //    with a NULL list pointer to learn the required size, then
        //    allocate and call again.
        let mut size_needed: usize = 0;
        let mut block_buffer: *mut objc2_core_media::CMBlockBuffer = std::ptr::null_mut();

        let status = unsafe {
            sample.audio_buffer_list_with_retained_block_buffer(
                &mut size_needed as *mut usize,
                std::ptr::null_mut(),
                0,
                None,
                None,
                0,
                &mut block_buffer as *mut _,
            )
        };
        if status != 0 || size_needed == 0 {
            tracing::trace!(status, "audio_buffer_list size probe failed");
            return;
        }

        // Allocate a flat buffer big enough for the AudioBufferList header
        // plus its trailing AudioBuffer entries.
        let mut storage = vec![0u8; size_needed];
        let abl_ptr = storage.as_mut_ptr() as *mut AudioBufferList;

        let status = unsafe {
            sample.audio_buffer_list_with_retained_block_buffer(
                std::ptr::null_mut(),
                abl_ptr,
                size_needed,
                None,
                None,
                0,
                &mut block_buffer as *mut _,
            )
        };
        if status != 0 {
            tracing::trace!(status, "audio_buffer_list fill failed");
            return;
        }

        // 2. Walk the AudioBufferList. SCK with channel_count=2 delivers a
        //    single buffer with interleaved f32 samples.
        //
        // `AudioBufferList` is `{ u32 mNumberBuffers, AudioBuffer mBuffers[1] }`
        // with #[repr(C)] — 4 bytes of padding between the u32 and the
        // 8-byte-aligned AudioBuffer. Indexing via `mBuffers[0]` honors
        // that padding; raw arithmetic from the struct base does not (and
        // panics with "misaligned pointer dereference").
        let abl = unsafe { &*abl_ptr };
        let n_buffers = abl.mNumberBuffers as usize;
        let buffers_base = abl.mBuffers.as_ptr();

        for i in 0..n_buffers {
            let buf = unsafe { &*buffers_base.add(i) };
            let n_bytes = buf.mDataByteSize as usize;
            let n_f32 = n_bytes / std::mem::size_of::<f32>();
            if n_f32 == 0 || buf.mData.is_null() {
                continue;
            }
            let interleaved: &[f32] =
                unsafe { std::slice::from_raw_parts(buf.mData as *const f32, n_f32) };
            let channels = buf.mNumberChannels.max(1) as usize;
            let mono = downmix_to_mono(interleaved, channels);

            if tx
                .try_send(CaptureFrame {
                    samples: mono,
                    sample_rate: SAMPLE_RATE,
                })
                .is_err()
            {
                if stopping.load(Ordering::Relaxed) {
                    return;
                }
                static DROPS: AtomicU64 = AtomicU64::new(0);
                let n = DROPS.fetch_add(1, Ordering::Relaxed) + 1;
                if n == 1 || n % 100 == 0 {
                    tracing::warn!(
                        drops = n,
                        "sys audio frame dropped: pipeline consumer too slow"
                    );
                }
            }
        }

        // Drop the retained block buffer the API gave us.
        if !block_buffer.is_null() {
            unsafe {
                let _: Retained<objc2_core_media::CMBlockBuffer> =
                    Retained::from_raw(block_buffer).expect("non-null block buffer");
            }
        }

        // Keep `storage` alive across the slice reads.
        let _ = storage;
    }

    fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
        if channels <= 1 {
            return interleaved.to_vec();
        }
        let n_frames = interleaved.len() / channels;
        let mut out = Vec::with_capacity(n_frames);
        for f in 0..n_frames {
            let mut sum = 0.0;
            for c in 0..channels {
                sum += interleaved[f * channels + c];
            }
            out.push(sum / channels as f32);
        }
        out
    }

    // Avoid unused-import warning on the `c_void` placeholder.
    const _: *const c_void = std::ptr::null();
}

#[cfg(target_os = "macos")]
pub use imp::SystemAudioMac;
