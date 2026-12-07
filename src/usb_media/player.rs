use id3::{Tag, TagLike};
use rand::seq::SliceRandom;
use ringbuf::{HeapCons, HeapProd, HeapRb, traits::Split};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error::ResetRequired,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::{MetadataOptions, StandardTag},
};
use sysinfo::Disks;
use tokio::sync::mpsc;
use walkdir::WalkDir;

use crate::{
    projection::driver::aa::stack::channels::media_info_channel::{
        MediaPlaybackMetadata, MediaPlaybackStatus,
    },
    usb_media::player::PlayerCommand::Play,
};

const SAMPLE_RATE: usize = 48_000;
const CHANNELS: usize = 2;
// Interleaved f32 samples. The main ring is what the output drains; the next ring is just big
// enough to hold the crossfade overlap, so the following track is decoded ahead of the cut
const MAIN_SECONDS: usize = 10;
const NEXT_SECONDS: usize = 3;

const MUSIC_EXTENSIONS: &[&str] = &[
    // Lossy
    "mp3", "aac", "m4a", "ogg", "mp2", // Lossless
    "flac", "wav", "aiff", "aif", "alac",
];

#[derive(Debug)]
pub enum PlayerCommand {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    Shuffle,
    Repeat,
    ShuffleAll,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct FileMedia {
    pub path: String,
    pub metadata: MediaPlaybackMetadata,
}

#[derive(Default)]
pub struct UsbMediaPlayer {
    pub playing: bool,
    pub media_status: Option<MediaPlaybackStatus>,
    pub media_metadata: Option<MediaPlaybackMetadata>,
    pub queue: Vec<FileMedia>,
}

// Lives in the player task, so it needs no locking. The decoder fills the producers and the audio
// output drains the consumers; during a crossfade the output mixes `main` with `next`
struct Engine {
    main_in: HeapProd<f32>,
    main_out: HeapCons<f32>,
    next_in: HeapProd<f32>,
    next_out: HeapCons<f32>,
    current_track: Option<FileMedia>,
    next_track: Option<FileMedia>,
    current_track_len: usize,
    current_track_pos: usize,
    next_track_len: usize,
    next_track_pos: usize,
    next_track_ready: bool,
    track_num: usize,
    stop_requested: bool,
}

impl Engine {
    fn new() -> Self {
        let (main_in, main_out) = HeapRb::<f32>::new(MAIN_SECONDS * SAMPLE_RATE * CHANNELS).split();
        let (next_in, next_out) = HeapRb::<f32>::new(NEXT_SECONDS * SAMPLE_RATE * CHANNELS).split();
        Self {
            main_in,
            main_out,
            next_in,
            next_out,
            current_track: None,
            next_track: None,
            current_track_len: 0,
            current_track_pos: 0,
            next_track_len: 0,
            next_track_pos: 0,
            next_track_ready: false,
            track_num: 0,
            stop_requested: false,
        }
    }

    fn play(&mut self, queue: &[FileMedia]) {
        // Implement the logic to start playing the queue using the engine
        if queue.is_empty() {
            return;
        }

        loop {
            let track = queue[self.track_num].clone();
            let path = track.path.clone();
            self.current_track = Some(track.clone());
            let metadata = fs::metadata(&path);

            let ms = Box::new(fs::File::open(&path));

            if ms.is_err() {
                eprintln!("usb media: failed to open file: {}", &path);
                self.track_num += 1;
                if self.track_num >= queue.len() {
                    self.track_num = 0;
                }
                continue;
            }

            match metadata {
                Ok(meta) => {
                    self.current_track_len = meta.len() as usize;
                }
                Err(_) => {
                    self.current_track_len = 0;
                    self.track_num += 1;
                    //toto repeat mode switch
                    if self.track_num >= queue.len() {
                        self.track_num = 0;
                    }
                    continue;
                }
            }
            self.current_track_pos = 0;

            let mss = MediaSourceStream::new(Box::new(ms.unwrap()), Default::default());

            let hint = Hint::new();

            let format = symphonia::default::get_probe().probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            );

            if format.is_err() {
                eprintln!("usb media: failed to probe file: {}", &path);
                self.track_num += 1;
                if self.track_num >= queue.len() {
                    self.track_num = 0;
                }
                continue;
            }

            let mut format = format.unwrap();

            let audio_track = format.default_track(TrackType::Audio);

            let track = match audio_track {
                Some(t) => t,
                None => {
                    eprintln!("usb media: no default audio track found in file: {}", &path);
                    self.track_num += 1;
                    if self.track_num >= queue.len() {
                        self.track_num = 0;
                    }
                    continue;
                }
            };

            let track_id = track.id;
            let params = track.codec_params.as_ref().and_then(|p| p.audio());

            let params = match params {
                Some(p) => p,
                None => {
                    eprintln!("usb media: no audio params found in file: {}", &path);
                    self.track_num += 1;
                    if self.track_num >= queue.len() {
                        self.track_num = 0;
                    }
                    continue;
                }
            };

            let mut decoder = symphonia::default::get_codecs()
                .make_audio_decoder(params, &AudioDecoderOptions::default());

            loop {
                let packet = match format.next_packet() {
                    Ok(Some(p)) => p,
                    Ok(None) => break, // End of stream
                    Err(ResetRequired) => break,
                    Err(e) => {
                        eprintln!("usb media: error reading packet: {}", e);
                        break;
                    }
                };
                if packet.track_id != track_id {
                    continue;
                }
            }
        }
    }
}

static PLAYER: OnceLock<mpsc::UnboundedSender<PlayerCommand>> = OnceLock::new();

//TODO into gpui entity
impl UsbMediaPlayer {
    // pub fn queue_changed(&mut self);

    // pub fn playing_changed(&mut self);

    fn shuffle_all(&self) {
        Self::send(PlayerCommand::ShuffleAll);
    }

    fn play(&self) {
        Self::send(PlayerCommand::Play);
    }

    // Never blocks
    pub fn send(command: PlayerCommand) {
        let Some(player) = PLAYER.get() else {
            eprintln!("usb media: player not started");
            return;
        };
        if player.send(command).is_err() {
            eprintln!("usb media: player stopped");
        }
    }

    pub fn init(&mut self) {
        let (tx, rx) = mpsc::unbounded_channel();
        if PLAYER.set(tx).is_err() {
            eprintln!("usb media: init called twice");
            return;
        }

        crate::runtime::spawn(Self::event_loop(rx));
    }

    async fn event_loop(mut rx: mpsc::UnboundedReceiver<PlayerCommand>) {
        let mut engine = Engine::new();
        let mut queue: Vec<FileMedia> = Vec::new();
        while let Some(command) = rx.recv().await {
            match command {
                PlayerCommand::Play => {
                    // Starts the decoder thread and returns, so it doesn't need spawn_blocking
                    engine.play(&queue);
                }
                PlayerCommand::ShuffleAll => {
                    // Walking a USB drive blocks, so it goes to a blocking thread
                    match tokio::task::spawn_blocking(Self::scan_shuffled).await {
                        Ok(Ok(files)) => {
                            crate::debug_log!("usb media: found {} files", files.len());
                            let json = serde_json::to_string(&files).unwrap_or_default();
                            queue = files;
                        }
                        Ok(Err(why)) => eprintln!("usb media: {why}"),
                        Err(e) => eprintln!("usb media: scan task failed: {e}"),
                    }
                }
                other => crate::debug_log!("usb media: {other:?} not handled yet"),
            }
        }
    }

    // The player task reports back here, on Qt's thread
    fn queue_set(&mut self, json: String) {
        match serde_json::from_str(&json) {
            Ok(queue) => {
                self.queue = queue;
                //self.queue_changed();
            }
            Err(e) => eprintln!("usb media: bad queue: {e}"),
        }
    }

    fn play_set(&mut self, playing: bool) {
        self.playing = playing;
        //self.playing_changed();
    }

    pub fn queue(&self) -> String {
        serde_json::to_string(&self.queue).unwrap_or_else(|_| "[]".to_string())
    }

    fn find_usb_mount() -> Option<PathBuf> {
        let disks = Disks::new_with_refreshed_list();
        if disks.is_err() {
            return None;
        }
        disks
            .unwrap()
            .iter()
            .find(|disk| disk.is_removable())
            .map(|disk| disk.mount_point().to_path_buf())
    }

    fn find_music(root: &Path) -> Vec<PathBuf> {
        WalkDir::new(root)
            .follow_links(false)
            .sort_by_file_name()
            // hidden dirs and files: .Trash-1000, macOS ._ copies
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .filter(|e| {
                e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| MUSIC_EXTENSIONS.iter().any(|m| m.eq_ignore_ascii_case(x)))
            })
            .map(|e| e.into_path())
            .collect()
    }

    fn read_tags(path: &Path) -> Option<MediaPlaybackMetadata> {
        let file = std::fs::File::open(path).ok()?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let mut format = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .ok()?;

        let mut metadata = MediaPlaybackMetadata::default();
        // `metadata()` is a log of revisions. skip_to_latest() gives the newest one
        let mut log = format.metadata();
        let revision = log.skip_to_latest()?;
        for tag in &revision.media.tags {
            match &tag.std {
                Some(StandardTag::TrackTitle(v)) => metadata.song = Some(v.to_string()),
                Some(StandardTag::Artist(v)) => metadata.artist = Some(v.to_string()),
                Some(StandardTag::Album(v)) => metadata.album = Some(v.to_string()),
                _ => {}
            }
        }
        Some(metadata)
    }

    // All the music on the USB drive, shuffled. Errs when there is no drive to look at
    fn scan_shuffled() -> Result<Vec<FileMedia>, String> {
        let mount = Self::find_usb_mount().ok_or("no removable disk found")?;
        crate::debug_log!("usb media: scanning {}", mount.display());

        let mut music_files: Vec<FileMedia> = Self::find_music(&mount)
            .into_iter()
            .map(|path| {
                let tags = Self::read_tags(&path);

                let mut metadata = MediaPlaybackMetadata::default();

                if let Some(tag) = tags {
                    metadata = tag;
                }

                FileMedia {
                    path: path.to_string_lossy().into_owned(),
                    metadata,
                }
            })
            .collect();

        music_files.shuffle(&mut rand::rng());
        Ok(music_files)
    }
}
