use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

pub const MAX_LABEL_IMAGE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MedicationLabelImage {
    pub bytes: Vec<u8>,
    pub mime_type: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelImageError {
    InvalidFormat,
    InvalidSize,
}

impl MedicationLabelImage {
    pub fn decode(image_base64: &str, mime_type: &str) -> Result<Self, LabelImageError> {
        let mime_type = mime_type.trim().to_ascii_lowercase();
        let (data, data_url_mime) = match image_base64.split_once(',') {
            Some((metadata, data)) if metadata.starts_with("data:") => {
                let Some(mime) = metadata
                    .strip_prefix("data:")
                    .and_then(|value| value.strip_suffix(";base64"))
                else {
                    return Err(LabelImageError::InvalidFormat);
                };
                (data, Some(mime.to_ascii_lowercase()))
            }
            _ => (image_base64, None),
        };
        if data_url_mime
            .as_deref()
            .is_some_and(|data_url_mime| data_url_mime != mime_type)
        {
            return Err(LabelImageError::InvalidFormat);
        }

        let mime_type = match mime_type.as_str() {
            "image/jpeg" => "image/jpeg",
            "image/png" => "image/png",
            "image/webp" => "image/webp",
            _ => return Err(LabelImageError::InvalidFormat),
        };
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| LabelImageError::InvalidFormat)?;
        if bytes.is_empty() || bytes.len() > MAX_LABEL_IMAGE_BYTES {
            return Err(LabelImageError::InvalidSize);
        }

        let signature_matches = match mime_type {
            "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
            "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
            _ => false,
        };
        if !signature_matches {
            return Err(LabelImageError::InvalidFormat);
        }

        Ok(Self { bytes, mime_type })
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MedicationLabelData {
    pub commercial_name: String,
    pub active_ingredient: String,
    pub dosage: String,
    pub pharmaceutical_form: String,
    pub batch_number: String,
    pub expiration_date: String,
    pub barcode: String,
    pub is_high_alert: bool,
    pub nursing_notes: String,
}

impl MedicationLabelData {
    pub fn has_valid_expiration_date(&self) -> bool {
        self.expiration_date.is_empty()
            || NaiveDate::parse_from_str(&self.expiration_date, "%Y-%m-%d")
                .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == self.expiration_date)
    }
}

#[cfg(test)]
mod tests {
    use base64::{Engine, engine::general_purpose::STANDARD};

    use super::{
        LabelImageError, MAX_LABEL_IMAGE_BYTES, MedicationLabelData, MedicationLabelImage,
    };

    #[test]
    fn image_requires_supported_matching_mime_and_valid_size() {
        let jpeg = STANDARD.encode([0xff, 0xd8, 0xff, 0x00]);
        assert_eq!(
            MedicationLabelImage::decode(&jpeg, "image/png"),
            Err(LabelImageError::InvalidFormat)
        );
        assert_eq!(
            MedicationLabelImage::decode(&jpeg, "image/jpeg")
                .expect("valid JPEG signature")
                .mime_type,
            "image/jpeg"
        );
        assert_eq!(
            MedicationLabelImage::decode("", "image/jpeg"),
            Err(LabelImageError::InvalidSize)
        );
    }

    #[test]
    fn image_size_limit_is_enforced_after_base64_decoding() {
        let mut bytes = vec![0; MAX_LABEL_IMAGE_BYTES + 1];
        bytes[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
        let encoded = STANDARD.encode(bytes);

        assert_eq!(
            MedicationLabelImage::decode(&encoded, "image/jpeg"),
            Err(LabelImageError::InvalidSize)
        );
    }

    #[test]
    fn expiration_date_must_be_iso_formatted_or_empty() {
        let mut data = MedicationLabelData {
            commercial_name: String::new(),
            active_ingredient: String::new(),
            dosage: String::new(),
            pharmaceutical_form: String::new(),
            batch_number: String::new(),
            expiration_date: "2030-12-31".to_owned(),
            barcode: String::new(),
            is_high_alert: false,
            nursing_notes: String::new(),
        };
        assert!(data.has_valid_expiration_date());
        data.expiration_date = "31/12/2030".to_owned();
        assert!(!data.has_valid_expiration_date());
        data.expiration_date = "2030-1-2".to_owned();
        assert!(!data.has_valid_expiration_date());
        data.expiration_date.clear();
        assert!(data.has_valid_expiration_date());
    }
}
