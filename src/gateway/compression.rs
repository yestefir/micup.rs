use super::{MAX_DISPATCH_BYTES, MAX_DISPATCH_QUEUE, MAX_MESSAGE, Packet};
use crate::{Error, Result};
use std::{collections::VecDeque, io::Write};
use zstd::stream::{
    raw::{DParameter, Decoder, Operation},
    write::Encoder,
};

pub(super) struct Compression {
    encoder: Encoder<'static, Vec<u8>>,
    decoder: Decoder<'static>,
    packets: JsonPackets,
}

impl Compression {
    pub(super) fn new() -> Result<Self> {
        let error = |_| Error::Gateway("could not initialize Micup Gateway compression");
        let mut encoder = Encoder::new(Vec::new(), 0).map_err(error)?;
        encoder.window_log(20).map_err(error)?;
        let mut decoder = Decoder::new().map_err(error)?;
        decoder
            .set_parameter(DParameter::WindowLogMax(26))
            .map_err(error)?;
        Ok(Self {
            encoder,
            decoder,
            packets: JsonPackets::default(),
        })
    }

    pub(super) fn encode(&mut self, json: &[u8]) -> Result<Vec<u8>> {
        self.encoder
            .write_all(json)
            .and_then(|()| self.encoder.flush())
            .map_err(|_| Error::Gateway("could not compress Micup Gateway command"))?;
        Ok(std::mem::take(self.encoder.get_mut()))
    }

    pub(super) fn ingest(&mut self, mut input: &[u8]) -> Result<()> {
        let mut buffer = [0; 8192];
        let mut expanded = 0;
        loop {
            let status = self
                .decoder
                .run_on_buffers(input, &mut buffer)
                .map_err(|_| Error::Gateway("could not decompress Micup Gateway frame"))?;
            expanded += status.bytes_written;
            if expanded > MAX_DISPATCH_BYTES {
                return Err(Error::Gateway(
                    "expanded Micup Gateway frame exceeded the size limit",
                ));
            }
            self.packets.ingest(&buffer[..status.bytes_written])?;
            input = &input[status.bytes_read..];
            if input.is_empty() && status.bytes_written < buffer.len() {
                return Ok(());
            }
            if status.bytes_read == 0 && status.bytes_written == 0 {
                return Err(Error::Gateway("Micup Gateway decompression stalled"));
            }
        }
    }

    pub(super) fn next(&mut self) -> Result<Option<(Packet, usize)>> {
        self.packets
            .ready
            .pop_front()
            .map(|bytes| Ok((serde_json::from_slice(&bytes)?, bytes.len())))
            .transpose()
    }
}

#[derive(Default)]
struct JsonPackets {
    partial: Vec<u8>,
    ready: VecDeque<Vec<u8>>,
    depth: usize,
    quoted: bool,
    escaped: bool,
}

impl JsonPackets {
    fn ingest(&mut self, chunk: &[u8]) -> Result<()> {
        for &byte in chunk {
            if self.depth == 0 && matches!(byte, b' ' | b'\t' | b'\r' | b'\n') {
                continue;
            }
            if self.depth == 0 && byte != b'{' {
                return Err(Error::Gateway("invalid Micup Gateway JSON stream"));
            }
            if self.partial.len() == MAX_MESSAGE {
                return Err(Error::Gateway(
                    "Micup Gateway packet exceeded the size limit",
                ));
            }
            self.partial.push(byte);
            if self.quoted {
                if self.escaped {
                    self.escaped = false;
                } else if byte == b'\\' {
                    self.escaped = true;
                } else if byte == b'"' {
                    self.quoted = false;
                }
                continue;
            }
            match byte {
                b'"' => self.quoted = true,
                b'{' | b'[' => self.depth += 1,
                b'}' | b']' => {
                    self.depth -= 1;
                    if self.depth == 0 {
                        if self.ready.len() == MAX_DISPATCH_QUEUE {
                            return Err(Error::Gateway("Micup Gateway packet queue is full"));
                        }
                        self.ready.push_back(std::mem::take(&mut self.partial));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
