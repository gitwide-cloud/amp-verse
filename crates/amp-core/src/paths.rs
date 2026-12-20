//! Paths as the stable text AMP Verse stores and compares: forward slashes on
//! every platform, so a playlist or catalog written on Windows matches on
//! Linux and Android.
use std::{ffi::OsStr, path::Path};

pub trait Slashed {
    /// The path as text with `\` turned into `/`. Unreadable characters become
    /// U+FFFD, as `to_string_lossy` does.
    fn slashed(&self) -> String;
}
impl Slashed for Path {
    fn slashed(&self) -> String {
        self.as_os_str().slashed()
    }
}
impl Slashed for OsStr {
    fn slashed(&self) -> String {
        self.to_string_lossy().replace('\\', "/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_separators_become_forward_slashes() {
        assert_eq!(Path::new(r"Old\Song.mp3").slashed(), "Old/Song.mp3");
        assert_eq!(
            Path::new("Live/Song (Live).mp3").slashed(),
            "Live/Song (Live).mp3"
        );
        assert_eq!(OsStr::new(r"a\b").slashed(), "a/b");
    }
}
