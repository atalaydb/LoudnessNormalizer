//! Etiketleri ve kapak resmini çıktıya taşır.
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::id3::v2::{AttachedPictureFrame, Frame, FrameId, Id3v2Tag};
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag, TagType};
use lofty::TextEncoding;
use std::borrow::Cow;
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
    match to.extension().and_then(|e| e.to_str()) {
        Some("flac" | "ogg") => {
            tag.re_map(TagType::VorbisComments);
            tag.save_to_path(to, WriteOptions::default())?;
        }
        _ => {
            tag.re_map(TagType::Id3v2);
            id3(tag).save_to_path(to, WriteOptions::default())?;
        }
    }
    Ok(())
}

/// Windows, açıklaması UTF-8 yazılmış kapakları göstermez (lofty'nin varsayılanı UTF-8'dir).
/// Bu yüzden resim açıklamaları Latin-1, gerekirse UTF-16 yazılır.
fn id3(tag: Tag) -> Id3v2Tag {
    let mut tag = Id3v2Tag::from(tag);
    let pictures: Vec<_> = tag.remove(&FrameId::Valid(Cow::Borrowed("APIC"))).collect();
    for frame in pictures {
        let Frame::Picture(old) = frame else { continue };
        let ascii = old.picture.description().is_none_or(str::is_ascii);
        let encoding = if ascii { TextEncoding::Latin1 } else { TextEncoding::UTF16 };
        tag.insert(Frame::Picture(AttachedPictureFrame::new(encoding, old.picture)));
    }
    tag
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::picture::{MimeType, Picture, PictureType};

    #[test]
    fn cover_descriptions_are_never_utf8() {
        let mut tag = Tag::new(TagType::Id3v2);
        for (kind, text) in [(PictureType::CoverFront, Some("Cover")), (PictureType::CoverBack, Some("Kapağı")), (PictureType::Other, None)] {
            let mut p = Picture::unchecked(vec![1, 2, 3]).pic_type(kind).mime_type(MimeType::Jpeg);
            if let Some(t) = text {
                p = p.description(t);
            }
            tag.push_picture(p.build());
        }
        let out = id3(tag);
        let found: Vec<_> = (&out)
            .into_iter()
            .filter_map(|f| match f {
                Frame::Picture(p) => Some((p.encoding, p.picture.description().unwrap_or("").to_string())),
                _ => None,
            })
            .collect();
        assert_eq!(
            found,
            [
                (TextEncoding::Latin1, "Cover".into()),
                (TextEncoding::UTF16, "Kapağı".into()),
                (TextEncoding::Latin1, String::new()),
            ]
        );
    }
}
