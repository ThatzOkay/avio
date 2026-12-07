use fdk_aac_rust::{
    adts::AdtsFrame,
    asc::{AudioSpecificConfig, AudioSpecificConfigExtension},
    decoder::AacLcDecoder,
};

// Audio object type for SBR in an AudioSpecificConfig extension
const AOT_SBR: u8 = 5;

const SAMPLE_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

// ADTS carries no SBR signalling, so the decoder would stop at the core rate. DAB+ always runs SBR
// on a 16 or 24 kHz core, so say so explicitly and the output comes back at double that rate.
fn config_for(index: u8, channel_configuration: u8) -> Result<AudioSpecificConfig, String> {
    let core = *SAMPLE_RATES
        .get(index as usize)
        .ok_or_else(|| format!("bad sampling frequency index {index}"))?;
    let mut config =
        AudioSpecificConfig::aac_lc(core, channel_configuration).map_err(|e| e.to_string())?;
    // DAB+ frames are 960 samples long (15 SBR time slots), not AAC's usual 1024, and an ADTS
    // header has no field for it
    if let Some(ga) = config.ga_specific.as_mut() {
        ga.frame_length_flag = true;
    }
    if core <= 24000 {
        let rate = core * 2;
        let extension_index = SAMPLE_RATES
            .iter()
            .position(|&r| r == rate)
            .ok_or_else(|| format!("no SBR rate for {core} Hz"))? as u8;
        config.extension = Some(AudioSpecificConfigExtension {
            audio_object_type: AOT_SBR,
            sampling_frequency_index: extension_index,
            sampling_frequency: rate,
            ps_present: false,
        });
    }
    Ok(config)
}

pub struct FdkAacDecoder {
    decoder: Option<AacLcDecoder>,
    config: Option<(u8, u8)>,
}

impl FdkAacDecoder {
    pub fn new() -> Self {
        Self {
            decoder: None,
            config: None,
        }
    }

    /// Decodes one ADTS frame into interleaved f32 PCM, along with the sample rate and channel
    /// count that PCM is in (SBR can double the rate the ADTS header names).
    pub fn decode(&mut self, adts: &[u8]) -> Result<(Vec<f32>, u32, usize), String> {
        let frame = AdtsFrame::parse(adts)
            .map_err(|e| e.to_string())?;

        let config = (
            frame.header.sampling_frequency_index,
            frame.header.channel_configuration,
        );

        if self.config != Some(config) {
            let asc = config_for(config.0, config.1)?;
            self.decoder =
                Some(AacLcDecoder::from_audio_specific_config(&asc).map_err(|e| e.to_string())?);
            self.config = Some(config);
        }

        let decoder = self.decoder.as_mut().unwrap();
        let pcm = decoder
            .decode_adts_frame_interleaved_f32(adts)
            .map_err(|e| e.to_string())?;
        let info = decoder.stream_info();
        Ok((pcm, info.sample_rate, info.num_channels))
    }
}
