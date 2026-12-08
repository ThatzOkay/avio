// What `git describe --tags --long --dirty` said at build time: `v0.1.1-2-g52d3b44[-dirty]`, or empty
const DESCRIBE: &str = env!("AVIO_GIT_DESCRIBE");

pub const RELEASE: &str = env!("CARGO_PKG_VERSION");

// The commits since the release tag and the commit hash, None on exactly a tagged, clean checkout
// or when git wasn't there at build time
fn since_release() -> Option<(u32, &'static str, bool)> {
    let (rest, dirty) = match DESCRIBE.strip_suffix("-dirty") {
        Some(rest) => (rest, true),
        None => (DESCRIBE, false),
    };
    let (rest, hash) = rest.rsplit_once("-g")?;
    let (_, ahead) = rest.rsplit_once('-')?;
    let ahead: u32 = ahead.parse().ok()?;
    (ahead > 0 || dirty).then_some((ahead, hash, dirty))
}

// "0.1.1" for a release, "0.1.1-dev+2.52d3b44" for anything past it (".dirty" with local changes)
pub fn display() -> String {
    match since_release() {
        Some((ahead, hash, dirty)) => {
            format!("{RELEASE}-dev+{ahead}.{hash}{}", if dirty { ".dirty" } else { "" })
        }
        None if cfg!(debug_assertions) => format!("{RELEASE}-dev"),
        None => RELEASE.to_string(),
    }
}

// A build that isn't a tagged release, so there is nothing sensible to compare with the latest one
pub fn is_dev() -> bool {
    since_release().is_some()
}
