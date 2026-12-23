//! Writes video with the encoder that comes with Windows. It lives here
//! because this is the only crate allowed to call the system directly.

use std::path::Path;

use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonQuality, CODECAPI_AVEncCommonRateControlMode, IMFAttributes, IMFMediaType,
    IMFSinkWriter, MF_MT_ALL_SAMPLES_INDEPENDENT, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MAX_KEYFRAME_SPACING,
    MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_TRANSFER_FUNCTION,
    MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX, MF_VERSION,
    MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFCreateSinkWriterFromURL, MFMediaType_Video, MFNominalRange_16_235, MFSTARTUP_LITE,
    MFShutdown, MFStartup, MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
    MFVideoPrimaries_BT709, MFVideoTransFunc_709, MFVideoTransferMatrix_BT709,
    eAVEncCommonRateControlMode_Quality, eAVEncH264VProfile_High,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::{Error, GUID, HSTRING};

/// Units of time of the system in a second.
const SECOND: u64 = 10_000_000;

/// An MP4 file with H.264 video that is being written. All of it happens in
/// the thread that made it.
pub struct Mp4 {
    // It goes before what it needs.
    writer: IMFSinkWriter,
    stream: u32,
    size: (u32, u32),
    fps: u32,
    next: u64,
    _system: System,
}

/// The parts of Windows that write video, ready while this lives.
struct System {
    com: bool,
    // They belong to the thread that prepared them.
    _here: std::marker::PhantomData<*const ()>,
}

impl System {
    fn new() -> Result<Self, Error> {
        // SAFETY: it has no conditions. When the thread was already prepared
        // another way it fails, which is just as good, and is not undone.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let system = Self {
            com,
            _here: std::marker::PhantomData,
        };
        // SAFETY: the version is the one these bindings were made for. Each
        // start that works has its end in `drop`.
        if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) } {
            system.forget_media();
            return Err(error);
        }
        Ok(system)
    }

    /// Leave without ending what did not start.
    fn forget_media(self) {
        let com = self.com;
        std::mem::forget(self);
        if com {
            // SAFETY: the same thread prepared it, once.
            unsafe { CoUninitialize() };
        }
    }
}

impl Drop for System {
    fn drop(&mut self) {
        // SAFETY: both were started by this value, in this same thread, and
        // everything made with them was released before.
        unsafe {
            let _ = MFShutdown();
            if self.com {
                CoUninitialize();
            }
        }
    }
}

fn failed(error: Error) -> String {
    format!("write the video: {}", error.message())
}

/// Two numbers in one, as the system keeps sizes and proportions.
fn pair(first: u32, second: u32) -> u64 {
    (u64::from(first) << 32) | u64::from(second)
}

/// What a video is, whether it is still in pixels or already compressed.
fn describe(kind: &GUID, (width, height): (u32, u32), fps: u32) -> Result<IMFMediaType, Error> {
    // SAFETY: plain calls on an object made here; every pointer is to a
    // constant that is alive for the whole call.
    unsafe {
        let media = MFCreateMediaType()?;
        media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        media.SetGUID(&MF_MT_SUBTYPE, kind)?;
        media.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
        media.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
        media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        media.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        // Whoever plays it takes the colors as they were drawn.
        media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(media)
    }
}

fn attributes(count: u32) -> Result<IMFAttributes, Error> {
    let mut made = None;
    // SAFETY: the pointer is to a value that is alive for the whole call.
    unsafe { MFCreateAttributes(&raw mut made, count)? };
    made.ok_or_else(Error::empty)
}

impl Mp4 {
    /// Longest side a video can have.
    pub const LONGEST: u32 = 4096;

    /// Start a file, which must end in `.mp4`. Both sides are even. `quality`
    /// goes from 0 to 1.
    ///
    /// # Errors
    ///
    /// When the file cannot be made, or this Windows has no encoder.
    pub fn new(path: &Path, size: (u32, u32), fps: u32, quality: f32) -> Result<Self, String> {
        let system = System::new().map_err(failed)?;
        let writer = Self::open(path, size, fps, quality).map_err(failed);
        let (writer, stream) = match writer {
            Ok(made) => made,
            Err(error) => return Err(error),
        };
        Ok(Self {
            writer,
            stream,
            size,
            fps,
            next: 0,
            _system: system,
        })
    }

    fn open(
        path: &Path,
        size: (u32, u32),
        fps: u32,
        quality: f32,
    ) -> Result<(IMFSinkWriter, u32), Error> {
        let pixels = u64::from(size.0) * u64::from(size.1);
        // Only a hint: what rules is the quality.
        let rate = (pixels * u64::from(fps) / 8).clamp(500_000, 120_000_000) as u32;
        let compressed = describe(&MFVideoFormat_H264, size, fps)?;
        let raw = describe(&MFVideoFormat_NV12, size, fps)?;
        let control = attributes(2)?;
        // SAFETY: plain calls on objects made here; every pointer is to a
        // constant or a value that is alive for the whole call.
        unsafe {
            compressed.SetUINT32(&MF_MT_AVG_BITRATE, rate)?;
            compressed.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            // Players can jump to any second or two.
            compressed.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, fps * 2)?;
            raw.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
            let mode = eAVEncCommonRateControlMode_Quality.0 as u32;
            control.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, mode)?;
            let quality = 45.0 + 50.0 * quality.clamp(0.0, 1.0);
            control.SetUINT32(&CODECAPI_AVEncCommonQuality, quality as u32)?;
            let name = HSTRING::from(path.as_os_str());
            let writer = MFCreateSinkWriterFromURL(&name, None, None)?;
            let stream = writer.AddStream(&compressed)?;
            writer.SetInputMediaType(stream, &raw, &control)?;
            writer.BeginWriting()?;
            Ok((writer, stream))
        }
    }

    /// One more frame, in rows of RGBA8, all of it opaque.
    ///
    /// # Errors
    ///
    /// When it has another size or it cannot be written.
    pub fn frame(&mut self, pixels: &[u8]) -> Result<(), String> {
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        if pixels.len() != width * height * 4 {
            return Err("write the video: a frame has another size".into());
        }
        let time = |index: u64| index * SECOND / u64::from(self.fps);
        let (start, end) = (time(self.next), time(self.next + 1));
        self.write(pixels, start as i64, (end - start) as i64)
            .map_err(failed)?;
        self.next += 1;
        Ok(())
    }

    fn write(&self, pixels: &[u8], start: i64, length: i64) -> Result<(), Error> {
        let width = self.size.0 as usize;
        let bytes = pixels.len() / 4 * 3 / 2;
        // SAFETY: `Lock` gives a place of at least the length the buffer was
        // made with, which nothing else touches until `Unlock`, and the slice
        // over it is gone by then.
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes as u32)?;
            let mut place = std::ptr::null_mut();
            buffer.Lock(&raw mut place, None, None)?;
            to_nv12(pixels, width, std::slice::from_raw_parts_mut(place, bytes));
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(start)?;
            sample.SetSampleDuration(length)?;
            self.writer.WriteSample(self.stream, &sample)
        }
    }

    /// Close the file. Without this it cannot be played.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn finish(self) -> Result<(), String> {
        // SAFETY: a plain call on a live object.
        unsafe { self.writer.Finalize() }.map_err(failed)
    }
}

/// Brightness for each pixel, and then color for each four of them, as video
/// keeps them. Both sides are even.
fn to_nv12(pixels: &[u8], width: usize, to: &mut [u8]) {
    const HALF: i32 = 1 << 15;
    let (bright, tint) = to.split_at_mut(pixels.len() / 4);
    for (pixel, bright) in pixels.chunks_exact(4).zip(bright) {
        let [r, g, b] = [0, 1, 2].map(|at| i32::from(pixel[at]));
        *bright = (16 + ((11_966 * r + 40_254 * g + 4_064 * b + HALF) >> 16)) as u8;
    }
    let row = width * 4;
    for (lines, tint) in pixels
        .chunks_exact(row * 2)
        .zip(tint.chunks_exact_mut(width))
    {
        let (above, below) = lines.split_at(row);
        let blocks = above.chunks_exact(8).zip(below.chunks_exact(8));
        for ((above, below), tint) in blocks.zip(tint.chunks_exact_mut(2)) {
            let [r, g, b] = [0, 1, 2].map(|at| {
                let sum = |line: &[u8]| i32::from(line[at]) + i32::from(line[at + 4]);
                (sum(above) + sum(below) + 2) >> 2
            });
            tint[0] = (128 + ((-6_596 * r - 22_189 * g + 28_785 * b + HALF) >> 16)) as u8;
            tint[1] = (128 + ((28_785 * r - 26_145 * g - 2_640 * b + HALF) >> 16)) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::MediaFoundation::{
        MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READERF_ENDOFSTREAM,
        MFCreateSourceReaderFromURL,
    };

    fn plain(color: [u8; 3]) -> Vec<u8> {
        let mut to = vec![0; 6];
        let pixel = [color[0], color[1], color[2], 255];
        to_nv12(&pixel.repeat(4), 2, &mut to);
        to
    }

    #[test]
    fn colors_are_kept_as_video_keeps_them() {
        assert_eq!(plain([0, 0, 0]), [16, 16, 16, 16, 128, 128]);
        assert_eq!(plain([255, 255, 255]), [235, 235, 235, 235, 128, 128]);
        // The values the standard gives for pure red.
        assert_eq!(plain([255, 0, 0]), [63, 63, 63, 63, 102, 240]);
    }

    /// The brightness of every picture of a video, as Windows plays it.
    fn play(path: &Path, (width, height): (u32, u32)) -> Vec<Vec<u8>> {
        let _system = System::new().expect("system");
        let mut all = Vec::new();
        let size = (width * height) as usize;
        // SAFETY: plain calls on objects made here, with pointers to values
        // that are alive for each call; the slice stays inside the length
        // that `Lock` gives and is gone before `Unlock`.
        unsafe {
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None)
                .expect("reader");
            let wanted = MFCreateMediaType().expect("type");
            (wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)).expect("type");
            (wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)).expect("type");
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            (reader.SetCurrentMediaType(stream, None, &wanted)).expect("decoder");
            loop {
                let (mut flags, mut sample) = (0, None);
                (reader.ReadSample(
                    stream,
                    0,
                    None,
                    Some(&raw mut flags),
                    None,
                    Some(&raw mut sample),
                ))
                .expect("read");
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer().expect("buffer");
                    let (mut place, mut length) = (std::ptr::null_mut(), 0);
                    (buffer.Lock(&raw mut place, None, Some(&raw mut length))).expect("lock");
                    assert!(length as usize >= size);
                    all.push(std::slice::from_raw_parts(place, size).to_vec());
                    buffer.Unlock().expect("unlock");
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return all;
                }
            }
        }
    }

    #[test]
    fn a_video_is_written_and_closed() {
        let folder = std::env::temp_dir().join(format!("designer-video-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let path = folder.join("cuadro.mp4");
        let mut video = Mp4::new(&path, (320, 180), 30, 0.7).expect("start");
        for index in 0..45u32 {
            let mut pixels = [240, 230, 220, 255].repeat(320 * 180);
            for line in 60..120 {
                let from = (line * 320 + index as usize * 5) * 4;
                pixels[from..from + 160].copy_from_slice(&[200, 30, 80, 255].repeat(40));
            }
            video.frame(&pixels).expect("frame");
        }
        assert!(video.frame(&[0; 4]).is_err(), "another size");
        video.finish().expect("finish");
        let bytes = std::fs::read(&path).expect("file");
        let has = |name: &[u8]| bytes.windows(4).any(|part| part == name);
        assert!(has(b"ftyp") && has(b"moov") && has(b"avc1"), "an MP4");
        // What is played is what was given: how many, and where the box is.
        let played = play(&path, (320, 180));
        assert_eq!(played.len(), 45);
        for (index, picture) in played.iter().enumerate() {
            let at = |x: usize| i32::from(picture[90 * 320 + x]);
            let (paper, inside) = (at(319), at(index * 5 + 20));
            let bright = |color: [u8; 3]| i32::from(plain(color)[0]);
            let given = (bright([240, 230, 220]), bright([200, 30, 80]));
            assert!((paper - given.0).abs() <= 4, "{index}: {paper} {given:?}");
            assert!((inside - given.1).abs() <= 6, "{index}: {inside} {given:?}");
        }
        assert!(
            bytes.len() > 2_000 && bytes.len() < 400_000,
            "{}",
            bytes.len()
        );
        std::fs::remove_dir_all(&folder).expect("tidy up");
    }
}
