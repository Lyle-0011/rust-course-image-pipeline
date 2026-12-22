use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use course_image_pipeline::{
    course_delivery::{CourseImageRequest, SubmissionState},
    infrai_client::{InfraiClient, InfraiError, BASE_URL},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::env;

#[derive(Clone)]
struct AppState {
    client: InfraiClient,
    bucket: String,
}

#[derive(Debug)]
enum ServiceError {
    BadRequest(&'static str),
    Infrai(InfraiError),
}

impl From<InfraiError> for ServiceError {
    fn from(value: InfraiError) -> Self {
        Self::Infrai(value)
    }
}

impl IntoResponse for ServiceError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, message.to_string()),
            Self::Infrai(error) => (
                StatusCode::from_u16(error.status()).unwrap_or(StatusCode::BAD_GATEWAY),
                error.to_string(),
            ),
        };
        (status, Json(json!({ "ok": false, "error": message }))).into_response()
    }
}

#[derive(Serialize)]
struct UploadTicket {
    course_id: String,
    learner_id: String,
    submission_state: SubmissionState,
    object_key: String,
    upload_url: String,
    upload_method: &'static str,
}

async fn issue_upload(
    State(state): State<AppState>,
    Json(input): Json<CourseImageRequest>,
) -> Result<Json<UploadTicket>, ServiceError> {
    if input.bytes == 0 || input.content_type.is_empty() {
        return Err(ServiceError::BadRequest(
            "bytes and content_type are required",
        ));
    }
    let submission_state = input.submission_state();
    if submission_state == SubmissionState::Closed {
        return Err(ServiceError::BadRequest(
            "the course submission window is closed",
        ));
    }
    let object_key = input.object_key();
    let request_id = format!(
        "upload-{}-{}-{}",
        input.course_id, input.learner_id, input.submitted_at_epoch
    );
    let signed = state
        .client
        .presign_put(
            &state.bucket,
            &object_key,
            &input.content_type,
            input.bytes,
            &request_id,
        )
        .await?;
    Ok(Json(UploadTicket {
        course_id: input.course_id,
        learner_id: input.learner_id,
        submission_state,
        object_key,
        upload_url: signed.url,
        upload_method: "PUT",
    }))
}

#[derive(Deserialize)]
struct VariantRequest {
    course_id: String,
    learner_id: String,
    object_key: String,
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct VariantResponse {
    course_id: String,
    learner_id: String,
    handoff: &'static str,
    base_url: &'static str,
    variant: Value,
}

async fn build_variant(
    State(state): State<AppState>,
    Json(input): Json<VariantRequest>,
) -> Result<Json<VariantResponse>, ServiceError> {
    if input.width == 0 || input.height == 0 {
        return Err(ServiceError::BadRequest(
            "width and height must be positive",
        ));
    }
    let request_id = format!(
        "source-{}-{}-{}x{}",
        input.course_id, input.learner_id, input.width, input.height
    );
    let source = state
        .client
        .presign_get(&state.bucket, &input.object_key, &request_id)
        .await?;
    let variant = state
        .client
        .resize_course_image(&source.url, input.width, input.height)
        .await?;
    Ok(Json(VariantResponse {
        course_id: input.course_id,
        learner_id: input.learner_id,
        handoff: "storage signed URL -> image.resize",
        base_url: BASE_URL,
        variant,
    }))
}

async fn health() -> &'static str {
    "ok"
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = InfraiClient::from_env()?;
    let bucket = env::var("COURSE_IMAGE_BUCKET").unwrap_or_else(|_| "course-submissions".into());
    if bucket.trim().is_empty() {
        return Err("COURSE_IMAGE_BUCKET must not be empty".into());
    }
    let create_bucket = env::var("COURSE_IMAGE_CREATE_BUCKET")
        .unwrap_or_else(|_| "true".into())
        .parse::<bool>()?;
    if create_bucket {
        client.create_bucket(&bucket).await?;
    }

    let app = Router::new()
        .route("/health", get(health))
        .route("/course-images/upload-ticket", post(issue_upload))
        .route("/course-images/variant", post(build_variant))
        .with_state(AppState { client, bucket });
    let addr = env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("course image service listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
