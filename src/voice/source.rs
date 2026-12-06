use super::{CHANNELS, SAMPLE_RATE, SAMPLES_PER_FRAME};
use crate::{Error, Result};
use std::{
    ffi::{OsStr, OsString},
    io,
    path::PathBuf,
    pin::Pin,
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    task::JoinHandle,
};

type Reader = Pin<Box<dyn AsyncRead + Send>>;
const PCM_FRAME_BYTES: usize = SAMPLES_PER_FRAME * 2;

/// Input for a voice player. PCM streams use signed 16-bit little-endian stereo at 48 kHz.
pub enum AudioSource {
    Pcm(Reader),
    Encoded(Reader),
    File(PathBuf),
    Url(url::Url),
}

impl AudioSource {
    pub fn pcm(input: impl AsyncRead + Send + 'static) -> Self {
        Self::Pcm(Box::pin(input))
    }

    pub fn encoded(input: impl AsyncRead + Send + 'static) -> Self {
        Self::Encoded(Box::pin(input))
    }

    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::File(path.into())
    }

    pub fn url(address: &str) -> Result<Self> {
        let url =
            url::Url::parse(address).map_err(|_| Error::Configuration("invalid FFmpeg URL"))?;
        if !matches!(url.scheme(), "https" | "http") || !url.has_host() {
            return Err(Error::Configuration(
                "FFmpeg input URL must use HTTP or HTTPS",
            ));
        }
        Ok(Self::Url(url))
    }
}

#[derive(Clone, Debug, Default)]
pub struct FfmpegOptions {
    /// Uses `FFMPEG_PATH` or `ffmpeg` on PATH when omitted.
    pub executable: Option<PathBuf>,
    pub seek: Option<Duration>,
    /// Additional arguments for trusted callers, inserted after the input and before the output.
    pub extra_args: Vec<OsString>,
}

pub(super) struct PcmReader {
    reader: Reader,
    child: Option<Child>,
    stdin: Option<JoinHandle<io::Result<()>>>,
    bytes: [u8; PCM_FRAME_BYTES],
    filled: usize,
    ended: bool,
}

impl PcmReader {
    pub fn open(source: AudioSource, options: &FfmpegOptions) -> Result<Self> {
        let mut cmd = ffmpeg_command(options);
        let mut input = None;
        match source {
            AudioSource::Pcm(reader) => return Ok(Self::new(reader, None, None)),
            AudioSource::Encoded(reader) => {
                cmd.stdin(Stdio::piped()).args(["-i", "pipe:0"]);
                input = Some(reader);
            }
            AudioSource::File(path) => {
                cmd.stdin(Stdio::null()).arg("-i").arg(path);
            }
            AudioSource::Url(url) => {
                if !matches!(url.scheme(), "https" | "http") || !url.has_host() {
                    return Err(Error::Configuration(
                        "FFmpeg input URL must use HTTP or HTTPS",
                    ));
                }
                cmd.stdin(Stdio::null()).args([
                    "-reconnect",
                    "1",
                    "-reconnect_streamed",
                    "1",
                    "-reconnect_delay_max",
                    "5",
                    "-i",
                    url.as_str(),
                ]);
            }
        }
        let mut child = cmd
            .args(&options.extra_args)
            .args([
                "-vn",
                "-ar",
                &SAMPLE_RATE.to_string(),
                "-ac",
                &CHANNELS.to_string(),
                "-f",
                "s16le",
                "pipe:1",
            ])
            .kill_on_drop(true)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(io_error)?;
        let stdout = child
            .stdout
            .take()
            .ok_or(Error::AudioIo(io::ErrorKind::BrokenPipe))?;
        let stdin = input.zip(child.stdin.take()).map(|(mut input, mut stdin)| {
            tokio::spawn(async move {
                tokio::io::copy(&mut input, &mut stdin).await?;
                stdin.shutdown().await
            })
        });
        Ok(Self::new(Box::pin(stdout), Some(child), stdin))
    }

    fn new(
        reader: Reader,
        child: Option<Child>,
        stdin: Option<JoinHandle<io::Result<()>>>,
    ) -> Self {
        Self {
            reader,
            child,
            stdin,
            bytes: [0; PCM_FRAME_BYTES],
            filled: 0,
            ended: false,
        }
    }

    pub async fn next_frame(&mut self) -> Result<Option<[i16; SAMPLES_PER_FRAME]>> {
        if self.ended {
            return Ok(None);
        }
        while self.filled < self.bytes.len() {
            let read = self
                .reader
                .read(&mut self.bytes[self.filled..])
                .await
                .map_err(io_error)?;
            if read == 0 {
                if let Some(child) = &mut self.child {
                    let status = child.wait().await.map_err(io_error)?;
                    if !status.success() {
                        return Err(Error::Ffmpeg(status));
                    }
                }
                if let Some(stdin) = &mut self.stdin {
                    if stdin.is_finished() {
                        if let Ok(Err(error)) = stdin.await
                            && error.kind() != io::ErrorKind::BrokenPipe
                        {
                            return Err(io_error(error));
                        }
                    } else {
                        stdin.abort();
                    }
                }
                self.stdin = None;
                self.ended = true;
                if self.filled == 0 {
                    return Ok(None);
                }
                if !self.filled.is_multiple_of(CHANNELS as usize * 2) {
                    return Err(Error::AudioIo(io::ErrorKind::InvalidData));
                }
                self.bytes[self.filled..].fill(0);
                break;
            }
            self.filled += read;
        }
        let mut samples = [0; SAMPLES_PER_FRAME];
        for (sample, bytes) in samples.iter_mut().zip(self.bytes.as_chunks::<2>().0) {
            *sample = i16::from_le_bytes(*bytes);
        }
        self.filled = 0;
        Ok(Some(samples))
    }
}

impl Drop for PcmReader {
    fn drop(&mut self) {
        if let Some(stdin) = &self.stdin {
            stdin.abort();
        }
    }
}

fn ffmpeg_command(options: &FfmpegOptions) -> Command {
    let fallback = std::env::var_os("FFMPEG_PATH").unwrap_or_else(|| OsString::from("ffmpeg"));
    let executable = options
        .executable
        .as_deref()
        .map_or(fallback.as_os_str(), |path| path.as_os_str());
    let mut cmd = Command::new(executable);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    if let Some(seek) = options.seek {
        cmd.arg(OsStr::new("-ss"))
            .arg(seek.as_secs_f64().to_string());
    }
    cmd
}

fn io_error(error: io::Error) -> Error {
    Error::AudioIo(error.kind())
}
