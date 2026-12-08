use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use serde::Deserialize;
use sha2::{Digest, Sha256};

const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/ThatzOkay/avio/releases/latest";

// What a release archive holds besides the license (see .github/workflows/build.yml)
const BINARIES: [&str; 2] = ["avio", "gst-host"];

#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    // Lowercase hex, when GitHub reports a digest for the upload
    pub sha256: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub notes: String,
    pub newer: bool,
    // The archive built for this platform, if the release has one
    pub asset: Option<Asset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

// The platform part of the archive name `avio-<tag>-<platform>.<ext>`, known at compile time since
// only the build for this exact platform can run here. None where CI doesn't build a release.
fn platform() -> Option<(&'static str, &'static str)> {
    let arch = std::env::consts::ARCH;
    if cfg!(target_os = "linux") {
        // Releases are all musl builds, which also run on a glibc system as they are static
        let arch = match arch {
            "arm" => "armv7",
            "aarch64" => "arm64",
            "x86" => "x86",
            "x86_64" => "x86_64",
            _ => return None,
        };
        Some((
            match arch {
                "armv7" => "linux-musl-armv7",
                "arm64" => "linux-musl-arm64",
                "x86" => "linux-musl-x86",
                _ => "linux-musl-x86_64",
            },
            "tar.gz",
        ))
    } else if cfg!(target_os = "windows") && arch == "x86_64" {
        Some(("windows-x86_64", "zip"))
    } else if cfg!(target_os = "macos") {
        match arch {
            "aarch64" => Some(("macos-arm64", "tar.gz")),
            "x86_64" => Some(("macos-x86_64", "tar.gz")),
            _ => None,
        }
    } else {
        None
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(concat!("avio/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

// Blocking: call it from `spawn_blocking`
fn fetch_latest() -> Result<Release, String> {
    let release: GithubRelease = agent()
        .get(LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|err| err.to_string())?
        .body_mut()
        .read_json()
        .map_err(|err| err.to_string())?;

    let version = release.tag_name.trim_start_matches('v').to_string();
    let latest = semver::Version::parse(&version).map_err(|err| format!("{}: {err}", release.tag_name))?;
    let current = semver::Version::parse(crate::version::RELEASE).map_err(|err| err.to_string())?;

    let asset = platform().and_then(|(platform, ext)| {
        let name = format!("avio-{}-{platform}.{ext}", release.tag_name);
        release.assets.into_iter().find(|asset| asset.name == name).map(|asset| Asset {
            sha256: asset.digest.and_then(|digest| digest.strip_prefix("sha256:").map(str::to_lowercase)),
            name: asset.name,
            url: asset.browser_download_url,
            size: asset.size,
        })
    });

    // A dev build is already past its release tag, so only a strictly newer release counts as an update
    Ok(Release {
        version,
        url: release.html_url,
        notes: release.body.unwrap_or_default(),
        newer: latest > current,
        asset,
    })
}

pub async fn check() -> Result<Release, String> {
    crate::runtime::spawn(async { tokio::task::spawn_blocking(fetch_latest).await })
        .await
        .map_err(|err| err.to_string())?
        .map_err(|err| err.to_string())?
}

// Where the binaries get replaced, None for a build that runs out of the source tree
pub fn install_dir() -> Option<PathBuf> {
    if crate::version::is_dev() || cfg!(debug_assertions) {
        return None;
    }
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

fn exe_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

// Download progress for the UI: bytes so far, polled while `install` runs on another thread
pub type Progress = Arc<AtomicU64>;

struct Counting<R> {
    inner: R,
    progress: Progress,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.progress.fetch_add(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}

fn download(asset: &Asset, to: &Path, progress: &Progress) -> Result<(), String> {
    let mut response = agent().get(&asset.url).call().map_err(|err| err.to_string())?;
    let mut reader = Counting { inner: response.body_mut().as_reader(), progress: progress.clone() };
    let mut file = fs::File::create(to).map_err(|err| err.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buf).map_err(|err| err.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
        file.write_all(&buf[..read]).map_err(|err| err.to_string())?;
    }
    if let Some(expected) = &asset.sha256 {
        let actual = format!("{:x}", hasher.finalize());
        if &actual != expected {
            return Err(format!("Checksum mismatch: expected {expected}, got {actual}"));
        }
    }
    Ok(())
}

// Unpacks the binaries from the archive into `dir` under a `.new` name. The archive holds a single
// folder with them in it.
fn unpack(archive: &Path, dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut staged = Vec::new();
    let mut stage = |name: &str, mut source: &mut dyn Read| -> Result<(), String> {
        let name = Path::new(name).file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let Some(binary) = BINARIES.iter().find(|binary| exe_name(binary) == name) else {
            return Ok(());
        };
        let target = dir.join(exe_name(binary));
        let new = dir.join(format!("{}.new", exe_name(binary)));
        let mut file = fs::File::create(&new).map_err(|err| format!("{}: {err}", new.display()))?;
        io::copy(&mut source, &mut file).map_err(|err| err.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).map_err(|err| err.to_string())?;
        }
        staged.push((new, target));
        Ok(())
    };

    #[cfg(windows)]
    {
        let mut zip = zip::ZipArchive::new(fs::File::open(archive).map_err(|err| err.to_string())?)
            .map_err(|err| err.to_string())?;
        for at in 0..zip.len() {
            let mut entry = zip.by_index(at).map_err(|err| err.to_string())?;
            if entry.is_file() {
                let name = entry.name().to_string();
                stage(&name, &mut entry)?;
            }
        }
    }
    #[cfg(not(windows))]
    {
        let file = fs::File::open(archive).map_err(|err| err.to_string())?;
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for entry in tar.entries().map_err(|err| err.to_string())? {
            let mut entry = entry.map_err(|err| err.to_string())?;
            if entry.header().entry_type().is_file() {
                let name = entry.path().map_err(|err| err.to_string())?.to_string_lossy().into_owned();
                stage(&name, &mut entry)?;
            }
        }
    }

    // A release without the main binary is not one to install over a working app
    if !staged.iter().any(|(_, target)| target.file_name().is_some_and(|n| n == exe_name("avio").as_str())) {
        for (new, _) in &staged {
            fs::remove_file(new).ok();
        }
        return Err("The archive has no avio binary".into());
    }
    Ok(staged)
}

// Blocking. Swaps the new binaries in; they take effect on the next start.
fn install_blocking(asset: Asset, progress: Progress) -> Result<(), String> {
    let dir = install_dir().ok_or("This build can't update itself")?;
    let archive = dir.join(format!("{}.download", asset.name));
    let result = download(&asset, &archive, &progress).and_then(|()| unpack(&archive, &dir));
    fs::remove_file(&archive).ok();
    let staged = result?;

    for (new, target) in staged {
        // A running executable can't be overwritten on Windows but it can be renamed, and on Unix
        // the rename over it leaves the running process on its old inode
        #[cfg(windows)]
        if target.exists() {
            let old = target.with_extension("exe.old");
            fs::remove_file(&old).ok();
            fs::rename(&target, &old).map_err(|err| format!("{}: {err}", target.display()))?;
        }
        fs::rename(&new, &target).map_err(|err| format!("{}: {err}", target.display()))?;
    }
    Ok(())
}

// Returns the task to wait on, and the bytes downloaded so far
pub fn install(asset: Asset) -> (tokio::task::JoinHandle<Result<(), String>>, Progress) {
    let progress = Progress::default();
    let counted = progress.clone();
    let handle = crate::runtime::spawn(async move {
        tokio::task::spawn_blocking(move || install_blocking(asset, counted))
            .await
            .map_err(|err| err.to_string())?
    });
    (handle, progress)
}

// Left behind by a Windows update, which can't delete the executable it replaced while it ran
pub fn clean_up() {
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        for binary in BINARIES {
            fs::remove_file(dir.join(format!("{}.old", exe_name(binary)))).ok();
        }
    }
}
