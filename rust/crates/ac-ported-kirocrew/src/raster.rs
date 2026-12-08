//! The Rust port of `raster.py`.


/// Port of `sniff_raster_mime` (`raster.py:41`).
pub fn sniff_raster_mime(head: Vec<u8>) -> Result<Option<String>, String> {
    let mime = if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP".as_slice()) {
        Some("image/webp")
    } else if head.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    };
    Ok(mime.map(str::to_owned))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::sniff_raster_mime;

    #[test]
    fn sniffs_supported_raster_signatures() {
        assert_eq!(
            sniff_raster_mime(b"\x89PNG\r\n\x1a\nextra".to_vec()),
            Ok(Some("image/png".into()))
        );
        assert_eq!(
            sniff_raster_mime(b"\xff\xd8\xff\xe0".to_vec()),
            Ok(Some("image/jpeg".into()))
        );
        assert_eq!(
            sniff_raster_mime(b"GIF87a\x00".to_vec()),
            Ok(Some("image/gif".into()))
        );
        assert_eq!(
            sniff_raster_mime(b"GIF89a\x00".to_vec()),
            Ok(Some("image/gif".into()))
        );
        assert_eq!(
            sniff_raster_mime(b"RIFF\x00\x00\x00\x00WEBPextra".to_vec()),
            Ok(Some("image/webp".into()))
        );
        assert_eq!(
            sniff_raster_mime(b"BM\x00\x00".to_vec()),
            Ok(Some("image/bmp".into()))
        );
    }

    #[test]
    fn rejects_non_rasters_and_truncated_headers() {
        assert_eq!(sniff_raster_mime(Vec::new()), Ok(None));
        assert_eq!(
            sniff_raster_mime(b"RIFF\x00\x00\x00\x00WAVE".to_vec()),
            Ok(None)
        );
        assert_eq!(
            sniff_raster_mime(b"RIFF\x00\x00\x00\x00WEB".to_vec()),
            Ok(None)
        );
        assert_eq!(sniff_raster_mime(b"GIF88a".to_vec()), Ok(None));
        assert_eq!(sniff_raster_mime(b"<svg></svg>".to_vec()), Ok(None));
    }
}
