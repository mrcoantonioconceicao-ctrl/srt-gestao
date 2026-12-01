use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::Client;
use serde_json::{json, Value};

use crate::{
    application::medication_scan::{MedicationLabelScanError, MedicationLabelScanner},
    domain::medication_scan::{MedicationLabelData, MedicationLabelImage},
};

const GEMINI_ENDPOINT: &str =
    "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-2.5-flash:generateContent";

pub struct GeminiLabelScanner {
    client: Client,
    api_key: String,
}

impl GeminiLabelScanner {
    pub fn new(api_key: String) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        Ok(Self { client, api_key })
    }
}

#[async_trait]
impl MedicationLabelScanner for GeminiLabelScanner {
    async fn scan(
        &self,
        image: MedicationLabelImage,
    ) -> Result<MedicationLabelData, MedicationLabelScanError> {
        let request = json!({
            "systemInstruction": {
                "parts": [{
                    "text": "Extraia somente informações legíveis do rótulo do medicamento. Não infira dados ausentes nem forneça recomendações clínicas. Para campos não identificáveis, use string vazia. Retorne expiration_date apenas como YYYY-MM-DD ou string vazia. is_high_alert deve ser true somente quando o medicamento for reconhecido como medicamento potencialmente perigoso (MAV); em caso de dúvida use false. nursing_notes deve conter apenas instruções de armazenamento/administração literalmente visíveis no rótulo, ou string vazia."
                }]
            },
            "contents": [{
                "role": "user",
                "parts": [
                    {"text": "Leia este rótulo e retorne o JSON solicitado."},
                    {
                        "inlineData": {
                            "mimeType": image.mime_type,
                            "data": STANDARD.encode(image.bytes)
                        }
                    }
                ]
            }],
            "generationConfig": {
                "candidateCount": 1,
                "temperature": 0,
                "maxOutputTokens": 1024,
                "responseMimeType": "application/json",
                "responseSchema": {
                    "type": "OBJECT",
                    "properties": {
                        "commercial_name": {"type": "STRING"},
                        "active_ingredient": {"type": "STRING"},
                        "dosage": {"type": "STRING"},
                        "pharmaceutical_form": {"type": "STRING"},
                        "batch_number": {"type": "STRING"},
                        "expiration_date": {"type": "STRING"},
                        "barcode": {"type": "STRING"},
                        "is_high_alert": {"type": "BOOLEAN"},
                        "nursing_notes": {"type": "STRING"}
                    },
                    "required": [
                        "commercial_name",
                        "active_ingredient",
                        "dosage",
                        "pharmaceutical_form",
                        "batch_number",
                        "expiration_date",
                        "barcode",
                        "is_high_alert",
                        "nursing_notes"
                    ],
                    "propertyOrdering": [
                        "commercial_name",
                        "active_ingredient",
                        "dosage",
                        "pharmaceutical_form",
                        "batch_number",
                        "expiration_date",
                        "barcode",
                        "is_high_alert",
                        "nursing_notes"
                    ]
                }
            }
        });

        let response = self
            .client
            .post(GEMINI_ENDPOINT)
            .header("x-goog-api-key", &self.api_key)
            .json(&request)
            .send()
            .await
            .map_err(|error| {
                tracing::error!(%error, "Gemini medication label request failed");
                MedicationLabelScanError::ProviderUnavailable
            })?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            tracing::warn!(
                provider_status = status,
                "Gemini rejected medication label request"
            );
            return Err(MedicationLabelScanError::ProviderRejected { status });
        }

        let response: Value = response.json().await.map_err(|error| {
            tracing::error!(%error, "Gemini returned an unreadable response");
            MedicationLabelScanError::InvalidResponse
        })?;
        let text = response
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|candidates| candidates.first())
            .and_then(|candidate| candidate.get("content"))
            .and_then(|content| content.get("parts"))
            .and_then(Value::as_array)
            .and_then(|parts| parts.iter().find_map(|part| part.get("text")))
            .and_then(Value::as_str)
            .ok_or(MedicationLabelScanError::InvalidResponse)?;

        serde_json::from_str(text).map_err(|error| {
            tracing::error!(%error, "Gemini medication label JSON did not match the schema");
            MedicationLabelScanError::InvalidResponse
        })
    }
}
