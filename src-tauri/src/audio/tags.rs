//! Etiketleri ve kapak resmini çıktıya taşır.
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, TagType};
use std::path::Path;

type AnyResult = Result<(), Box<dyn std::error::Error>>;

pub fn copy(from: &Path, to: &Path) -> AnyResult {
    let file = Probe::open(from)?.guess_file_type()?.read()?;
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Ok(());
    };
    let mut tag = tag.clone();
    // Eski ReplayGain değerleri artık yanlış: oynatıcı sesi ikinci kez değiştirirdi.
    for key in [
        ItemKey::ReplayGainAlbumGain,
        ItemKey::ReplayGainAlbumPeak,
        ItemKey::ReplayGainTrackGain,
        ItemKey::ReplayGainTrackPeak,
        ItemKey::R128TrackGain,
        ItemKey::R128AlbumGain,
        ItemKey::EncoderSoftware,
        ItemKey::EncoderSettings,
    ] {
        tag.remove_key(key);
    }
    let target = match to.extension().and_then(|e| e.to_str()) {
        Some("flac" | "ogg") => TagType::VorbisComments,
        _ => TagType::Id3v2,
    };
    tag.re_map(target);
    tag.save_to_path(to, WriteOptions::default())?;
    Ok(())
}
