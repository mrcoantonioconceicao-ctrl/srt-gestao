use std::sync::Arc;

use async_trait::async_trait;
use thiserror::Error;

use crate::domain::medication_scan::{MedicationLabelData, MedicationLabelImage};

#[derive(Debug, Error)]
pub enum MedicationLabelScanError {
    #[error("{0}")]
    InvalidInput(&'static str),
    #[error("leitura de rótulo não configurada")]
    NotConfigured,
    #[error("serviço de leitura temporariamente indisponível")]
    ProviderUnavailable,
    #[error("Gemini rejeitou a solicitação com HTTP {status}")]
    ProviderRejected { status: u16 },
    #[error("resposta inválida do serviço de leitura")]
    InvalidResponse,
}

#[async_trait]
pub trait MedicationLabelScanner: Send + Sync {
    async fn scan(
        &self,
        image: MedicationLabelImage,
    ) -> Result<MedicationLabelData, MedicationLabelScanError>;
}

pub struct MedicationLabelScanService {
    scanner: Arc<dyn MedicationLabelScanner>,
}

impl MedicationLabelScanService {
    pub fn new(scanner: Arc<dyn MedicationLabelScanner>) -> Self {
        Self { scanner }
    }

    pub async fn scan(
        &self,
        image_base64: &str,
        mime_type: &str,
    ) -> Result<MedicationLabelData, MedicationLabelScanError> {
        let image = MedicationLabelImage::decode(image_base64, mime_type).map_err(|error| {
            use crate::domain::medication_scan::LabelImageError;

            match error {
                LabelImageError::InvalidFormat => {
                    MedicationLabelScanError::InvalidInput("imagem ou formato não suportado")
                }
                LabelImageError::InvalidSize => {
                    MedicationLabelScanError::InvalidInput("imagem excede o limite de 2 MiB")
                }
            }
        })?;
        let result = self.scanner.scan(image).await?;
        if !result.has_valid_expiration_date() {
            return Err(MedicationLabelScanError::InvalidResponse);
        }
        Ok(result)
    }
}
