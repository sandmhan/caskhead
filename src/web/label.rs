//! Shared wire format for optional label review and confirmed thumbnail saves.
use crate::{
    domain::label_suggestions::Candidate,
    media::{
        LABEL_THUMBNAIL_SIDE, Photo, PhotoError, PhotoProcessor,
        ocr::{LabelReview, OcrError},
    },
};
use axum::{
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

// 192 × 192 RGBA plus PNG framing, encoded as hex in JSON without new dependencies.
const MAX_THUMBNAIL_BYTES: usize = 160 * 1024;
pub(super) const CONFIRM_LIMIT: usize = 12 * 1024 + 2 * MAX_THUMBNAIL_BYTES;

#[derive(Serialize)]
pub(super) struct ReviewResponse<'a> {
    pub(super) text: &'a str,
    pub(super) names: Vec<SourceCandidate<'a, String>>,
    brands: Vec<SourceCandidate<'a, String>>,
    pub(super) age_years: Vec<SourceCandidate<'a, u16>>,
    pub(super) abv: Vec<SourceCandidate<'a, u16>>,
    pub(super) volume_ml: Vec<SourceCandidate<'a, u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thumbnail_png: Option<String>,
}

#[derive(Serialize)]
pub(super) struct SourceCandidate<'a, T> {
    pub(super) value: &'a T,
    pub(super) source: &'a str,
}

impl<'a> ReviewResponse<'a> {
    pub(super) fn from_review(review: &'a LabelReview) -> Result<Self, OcrError> {
        let text = &review.text;
        let suggestions = &review.suggestions;
        Ok(Self {
            text,
            names: with_sources(text, &suggestions.names)?,
            brands: with_sources(text, &suggestions.brands)?,
            age_years: with_sources(text, &suggestions.age_years)?,
            abv: with_sources(text, &suggestions.abv)?,
            volume_ml: with_sources(text, &suggestions.volume)?,
            thumbnail_png: None,
        })
    }
}

fn with_sources<'a, T>(
    text: &'a str,
    candidates: &'a [Candidate<T>],
) -> Result<Vec<SourceCandidate<'a, T>>, OcrError> {
    candidates
        .iter()
        .map(|candidate| {
            Ok(SourceCandidate {
                value: &candidate.value,
                source: text.get(candidate.source.clone()).ok_or(OcrError::Output)?,
            })
        })
        .collect()
}

pub(super) fn response(review: &LabelReview, thumbnail: &Photo) -> Result<Response, StatusCode> {
    use std::fmt::Write;
    if thumbnail.png().len() > MAX_THUMBNAIL_BYTES {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let mut hex = String::with_capacity(thumbnail.png().len() * 2);
    for byte in thumbnail.png() {
        write!(hex, "{byte:02x}").map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    let mut review = ReviewResponse::from_review(review).map_err(ocr_status)?;
    review.thumbnail_png = Some(hex);
    let json = serde_json::to_vec(&review).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], json).into_response())
}

/// Never trust a preview returned by the client. Bound and re-encode it again.
pub(super) async fn prepare_attachment(
    processor: &PhotoProcessor,
    encoded: &str,
) -> Result<Photo, StatusCode> {
    const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
    if encoded.len() > MAX_THUMBNAIL_BYTES * 2 {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    if !encoded.len().is_multiple_of(2) || !encoded.as_bytes().iter().all(u8::is_ascii_hexdigit) {
        return Err(INVALID);
    }
    let mut bytes = Vec::with_capacity(encoded.len() / 2);
    for offset in (0..encoded.len()).step_by(2) {
        bytes.push(u8::from_str_radix(&encoded[offset..offset + 2], 16).map_err(|_| INVALID)?);
    }
    // Preflight the IHDR dimensions before the decoder allocates or inflates pixels.
    for offset in [16, 20] {
        let field: [u8; 4] = bytes
            .get(offset..offset + 4)
            .ok_or(INVALID)?
            .try_into()
            .map_err(|_| INVALID)?;
        if !(1..=LABEL_THUMBNAIL_SIDE).contains(&u32::from_be_bytes(field)) {
            return Err(INVALID);
        }
    }
    let photo = processor.prepare(bytes).await.map_err(photo_status)?;
    let (width, height) = photo.dimensions();
    if width.max(height) > LABEL_THUMBNAIL_SIDE || photo.png().len() > MAX_THUMBNAIL_BYTES {
        return Err(INVALID);
    }
    Ok(photo)
}

pub(super) fn photo_status(error: PhotoError) -> StatusCode {
    match error {
        PhotoError::Busy => StatusCode::TOO_MANY_REQUESTS,
        PhotoError::Timeout => StatusCode::REQUEST_TIMEOUT,
        PhotoError::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
        PhotoError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        PhotoError::Failed => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

pub(super) fn ocr_status(error: OcrError) -> StatusCode {
    match error {
        OcrError::Busy => StatusCode::TOO_MANY_REQUESTS,
        OcrError::Timeout => StatusCode::REQUEST_TIMEOUT,
        OcrError::Unavailable | OcrError::Failed | OcrError::Output => {
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}
