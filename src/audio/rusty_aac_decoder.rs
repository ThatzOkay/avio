use rusty_aac::{parse_adts, sf_index_for_rate, AacDecoder};

// Audio object types for an AudioSpecificConfig
const AOT_AAC_LC: u32 = 2;
const AOT_SBR: u32 = 5;

// MSB-first bit packer for the few config fields below
struct BitWriter {
    bytes: Vec<u8>,
    used: usize,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            used: 0,
        }
    }

    fn put(&mut self, value: u32, bits: usize) {
        for shift in (0..bits).rev() {
            if self.used % 8 == 0 {
                self.bytes.push(0);
            }
            let bit = ((value >> shift) & 1) as u8;
            if let Some(last) = self.bytes.last_mut() {
                *last |= bit << (7 - self.used % 8);
            }
            self.used += 1;
        }
    }
}

// An ADTS header cannot say that the frames are 960 samples long or that SBR is on, and DAB+ is
// both (SBR on a 16 or 24 kHz core). Build the AudioSpecificConfig that says so.
fn dab_config(core_rate: u32, channel_config: u16) -> Result<Vec<u8>, String> {
    let core_index = sf_index_for_rate(core_rate)
        .ok_or_else(|| format!("unsupported AAC sample rate {core_rate}"))?;
    let mut w = BitWriter::new();
    if core_rate <= 24000 {
        let rate = core_rate * 2;
        let extension_index =
            sf_index_for_rate(rate).ok_or_else(|| format!("no SBR rate for {core_rate} Hz"))?;
        w.put(AOT_SBR, 5);
        w.put(u32::from(core_index), 4);
        w.put(u32::from(channel_config), 4);
        w.put(u32::from(extension_index), 4);
        w.put(AOT_AAC_LC, 5);
    } else {
        w.put(AOT_AAC_LC, 5);
        w.put(u32::from(core_index), 4);
        w.put(u32::from(channel_config), 4);
    }
    // GASpecificConfig: frame_length_flag (960), dependsOnCoreCoder, extensionFlag
    w.put(1, 1);
    w.put(0, 1);
    w.put(0, 1);
    Ok(w.bytes)
}

/// Decodes the ADTS frames a DAB+ tuner produces (960-sample HE-AAC) with the pure-Rust decoder.
pub struct RustyAacDecoder {
    decoder: Option<AacDecoder>,
    config: Option<(u32, u16)>,
}

impl RustyAacDecoder {
    pub fn new() -> Self {
        Self {
            decoder: None,
            config: None,
        }
    }

    /// Decodes the ADTS frames in `adts` (a DAB+ frame carries several access units, each with its
    /// own header, back to back) into interleaved f32 PCM, along with the sample rate and channel
    /// count that PCM is in (SBR doubles the rate the ADTS header names).
    pub fn decode(&mut self, adts: &[u8]) -> Result<(Vec<f32>, u32, usize), String> {
        let mut samples = Vec::new();
        let mut format = None;
        let mut pos = 0;

        while pos < adts.len() {
            let header = parse_adts(&adts[pos..]).map_err(|e| e.to_string())?;
            let end = (pos + header.frame_length).min(adts.len());
            let payload = adts
                .get(pos + header.header_len..end)
                .filter(|payload| !payload.is_empty())
                .ok_or("empty ADTS payload")?;
            pos = end;

            let config = (header.sample_rate, header.channels);
            if self.config != Some(config) || self.decoder.is_none() {
                let asc = dab_config(config.0, config.1)?;
                self.decoder =
                    Some(AacDecoder::with_config_bytes(&asc).map_err(|e| e.to_string())?);
                self.config = Some(config);
            }

            let Some(decoder) = self.decoder.as_mut() else {
                return Err("decoder not configured".to_string());
            };
            let decoded = decoder.decode(payload, None).map_err(|e| e.to_string())?;
            format = Some((decoded.sample_rate, usize::from(decoded.channels)));
            samples.extend_from_slice(&decoded.samples);
        }

        let (rate, channels) = format.ok_or("no ADTS frame")?;
        Ok((samples, rate, channels))
    }
}
