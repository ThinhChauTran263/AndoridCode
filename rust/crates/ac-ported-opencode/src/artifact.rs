//! The Rust port of `packages/util/src/artifact.ts`.


use serde_json::Value;

fn artifact_extension(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    match name.rfind('.') {
        Some(index) if index > 0 => name[index + 1..].to_lowercase(),
        _ => String::new(),
    }
}

fn mime_for_ext(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "tif" | "tiff" => "image/tiff",
        "heic" => "image/heic",
        "svg" => "image/svg+xml",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "weba" => "audio/webm",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "ogv" => "video/ogg",
        "mkv" => "video/x-matroska",
        "pdf" => "application/pdf",
        "html" | "htm" => "text/html",
        "md" | "markdown" | "mdx" => "text/markdown",
        "mmd" | "mermaid" => "text/vnd.mermaid",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => return None,
    })
}

/// Port of `artifactMime` (`packages/util/src/artifact.ts:78`).
pub fn artifact_mime(path: String) -> Result<Value, String> {
    let ext = artifact_extension(&path);
    Ok(match mime_for_ext(&ext) {
        Some(mime) => Value::String(mime.to_string()),
        None => crate::js::undefined(),
    })
}

/// Port of `artifactKind` (`packages/util/src/artifact.ts:82`).
pub fn artifact_kind(path: String) -> Result<String, String> {
    let ext = artifact_extension(&path);
    let Some(mime) = mime_for_ext(&ext) else {
        return Ok("text".to_string());
    };
    let kind = match mime {
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "text/html" => "html",
        "text/markdown" => "markdown",
        "text/vnd.mermaid" => "mermaid",
        "text/csv" | "text/tab-separated-values" => "table",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "document",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "spreadsheet",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => {
            "presentation"
        }
        m if m.starts_with("image/") => "image",
        m if m.starts_with("audio/") => "audio",
        m if m.starts_with("font/") => "font",
        _ => "video",
    };
    Ok(kind.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn mime_and_kind_for_known_and_unknown_paths() {
        assert_eq!(
            artifact_mime("a/b/photo.PNG".into()),
            Ok(Value::String("image/png".into()))
        );
        assert_eq!(
            artifact_mime("C:\\dir\\doc.docx".into()),
            Ok(Value::String(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document".into()
            ))
        );
        assert_eq!(artifact_mime(".png".into()), Ok(crate::js::undefined()));
        assert_eq!(
            artifact_mime("dir/file.png/".into()),
            Ok(crate::js::undefined())
        );
        assert_eq!(artifact_kind("icon.svg".into()), Ok("svg".into()));
        assert_eq!(artifact_kind("pic.webp".into()), Ok("image".into()));
        assert_eq!(artifact_kind("clip.mp4".into()), Ok("video".into()));
        assert_eq!(artifact_kind("track.opus".into()), Ok("audio".into()));
        assert_eq!(artifact_kind("sheet.xlsx".into()), Ok("spreadsheet".into()));
        assert_eq!(
            artifact_kind("slides.pptx".into()),
            Ok("presentation".into())
        );
        assert_eq!(artifact_kind("data.tsv".into()), Ok("table".into()));
        assert_eq!(artifact_kind("font.woff2".into()), Ok("font".into()));
        assert_eq!(artifact_kind("diagram.mmd".into()), Ok("mermaid".into()));
        assert_eq!(artifact_kind("notes.mdx".into()), Ok("markdown".into()));
        assert_eq!(artifact_kind("plain.rs".into()), Ok("text".into()));
        assert_eq!(artifact_kind("a.m\u{212a}v".into()), Ok("video".into()));
    }
}
