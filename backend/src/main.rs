mod application;
mod config;
mod domain;
mod infrastructure;
mod observability;
mod presentation;

use std::{error::Error, net::SocketAddr, sync::Arc};

use infrastructure::assistant::PgAssistantRepository;
use infrastructure::auth::PgAuthRepository;
use infrastructure::compliance::PgComplianceRepository;
use infrastructure::management::PgManagementRepository;
use infrastructure::medication_label_scan::GeminiLabelScanner;
use infrastructure::medications::PgMedicationRepository;
use infrastructure::postgres::PgShiftRepository;
use infrastructure::resident_chart::PgResidentChartRepository;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    if let Err(error) = dotenvy::dotenv() {
        if !matches!(
            error,
            dotenvy::Error::Io(ref io_error)
                if io_error.kind() == std::io::ErrorKind::NotFound
        ) {
            return Err(error.into());
        }
    }
    observability::init()?;
    let config = config::Config::from_env()?;

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await?;

    let repository = Arc::new(PgShiftRepository::new(pool.clone()));
    let service = Arc::new(application::ShiftService::new(repository));
    let medication_repository = Arc::new(PgMedicationRepository::new(pool.clone()));
    let medication_service = Arc::new(application::medications::MedicationService::new(
        medication_repository,
    ));
    let compliance_repository = Arc::new(PgComplianceRepository::new(pool.clone()));
    let compliance_service = Arc::new(application::compliance::ComplianceService::new(
        compliance_repository,
    ));
    let auth_repository = Arc::new(PgAuthRepository::new(pool.clone()));
    let auth_service = Arc::new(application::auth::AuthService::new(
        auth_repository,
        config.jwt_secret,
        config.jwt_ttl_seconds,
    )?);
    let management_repository = Arc::new(PgManagementRepository::new(pool.clone()));
    let management_service = Arc::new(application::management::ManagementService::new(
        management_repository,
    ));
    let resident_chart_repository = Arc::new(PgResidentChartRepository::new(pool.clone()));
    let resident_chart_service = Arc::new(application::resident_chart::ResidentChartService::new(
        resident_chart_repository,
    ));
    let assistant_repository = Arc::new(PgAssistantRepository::new(pool.clone()));
    let assistant_service = Arc::new(application::assistant::AssistantService::new(
        assistant_repository,
    ));
    let medication_label_scan_service = config
        .gemini_api_key
        .map(|api_key| {
            let scanner = Arc::new(GeminiLabelScanner::new(api_key)?);
            Ok::<_, reqwest::Error>(Arc::new(
                application::medication_scan::MedicationLabelScanService::new(scanner),
            ))
        })
        .transpose()?;
    let origins = config
        .frontend_origins
        .iter()
        .map(|origin| origin.parse::<axum::http::HeaderValue>())
        .collect::<Result<Vec<_>, _>>()?;
    let app = presentation::router(presentation::AppState {
        service,
        medication_service,
        compliance_service,
        auth_service,
        management_service,
        resident_chart_service,
        assistant_service,
        medication_label_scan_service,
        pool,
    })
    .layer(
        CorsLayer::new()
            .allow_origin(origins)
            .allow_methods([
                axum::http::Method::GET,
                axum::http::Method::POST,
                axum::http::Method::PATCH,
                axum::http::Method::PUT,
            ])
            .allow_headers([
                axum::http::header::CONTENT_TYPE,
                axum::http::header::AUTHORIZATION,
            ]),
    )
    .layer(TraceLayer::new_for_http());

    let address: SocketAddr = config.bind_addr.parse()?;
    let listener = TcpListener::bind(address).await?;
    tracing::info!(%address, "SRT Gestao API listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install terminate handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
