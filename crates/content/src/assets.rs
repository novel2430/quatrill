//! Resolve legacy music tags without modifying the song folder or cached metadata.
use std::path::{Path, PathBuf};

fn audio_file(p: &Path) -> bool {
    p.is_file()
        && p.extension().and_then(|x| x.to_str()).is_some_and(|x| {
            matches!(
                x.to_ascii_lowercase().as_str(),
                "mp3" | "ogg" | "oga" | "opus" | "wav" | "flac" | "m4a" | "aac"
            )
        })
}
fn unique(mut paths: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let first = paths.next()?;
    if paths.next().is_none() {
        Some(first)
    } else {
        None
    }
}
/// Exact path wins. For a missing tag target, consider only local audio files,
/// prefer a unique case-insensitive filename, then a unique simfile stem,
/// then a single audio file in the song folder. Never pick arbitrarily.
/// Keep the original missing path for useful diagnostics when unresolved.
pub(crate) fn resolve_music(simfile: &Path, declared: Option<PathBuf>) -> Option<PathBuf> {
    if declared.as_ref().is_some_and(|p| p.is_file()) {
        return declared;
    }
    let dir = simfile.parent().unwrap_or(Path::new("."));
    let Ok(entries) = std::fs::read_dir(dir) else {
        return declared;
    };
    let files = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| audio_file(p))
        .collect::<Vec<_>>();
    if let Some(name) = declared
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
    {
        if let Some(p) = unique(
            files
                .iter()
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_lowercase() == name.to_lowercase())
                })
                .cloned(),
        ) {
            return Some(p);
        }
    }
    if let Some(stem) = simfile.file_stem().and_then(|n| n.to_str()) {
        if let Some(p) = unique(
            files
                .iter()
                .filter(|p| {
                    p.file_stem()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_lowercase() == stem.to_lowercase())
                })
                .cloned(),
        ) {
            return Some(p);
        }
    }
    unique(files.into_iter()).or(declared)
}
