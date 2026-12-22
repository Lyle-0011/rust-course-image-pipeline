use reqwest::{header::RETRY_AFTER, Client, Method};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{env, fmt, time::Duration};

pub const BASE_URL: &str = "https://api.infrai.cc";

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    ok: bool,
    data: Option<T>,
    error: Option<ApiErrorBody>,
    #[allow(dead_code)]
    metadata: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct ApiErrorBody {
    code: Option<String>,
    message: Option<String>,
    hint: Option<String>,
}

#[derive(Debug)]
pub enum InfraiError {
    Config(&'static str),
    Transport(String),
    Decode(String),
    Api {
        status: u16,
        code: String,
        message: String,
    },
    MissingData,
}

impl InfraiError {
    pub fn status(&self) -> u16 {
        match self {
            Self::Api { status, .. } if (400..500).contains(status) => *status,
            Self::Config(_) => 500,
            _ => 502,
        }
    }
}

impl fmt::Display for InfraiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(message) => write!(f, "{message}"),
            Self::Transport(message) => write!(f, "transport: {message}"),
            Self::Decode(message) => write!(f, "decode: {message}"),
            Self::Api {
                status,
                code,
                message,
            } => write!(f, "Infrai {status} {code}: {message}"),
            Self::MissingData => write!(f, "Infrai success envelope had no data"),
        }
    }
}

impl std::error::Error for InfraiError {}

#[derive(Clone)]
pub struct InfraiClient {
    http: Client,
    key: String,
    base_url: &'static str,
}

#[derive(Debug, Deserialize)]
pub struct PresignData {
    pub url: String,
}

#[derive(Serialize)]
struct PresignBody<'a> {
    op: &'a str,
    expires_seconds: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_type: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_bytes: Option<u64>,
    idempotency_key: &'a str,
}

impl InfraiClient {
    pub fn from_env() -> Result<Self, InfraiError> {
        let key =
            env::var("INFRAI_API_KEY").map_err(|_| InfraiError::Config("set INFRAI_API_KEY"))?;
        Ok(Self {
            http: Client::new(),
            key,
            base_url: BASE_URL,
        })
    }

    pub async fn create_bucket(&self, name: &str) -> Result<Value, InfraiError> {
        self.call(
            Method::POST,
            "/v1/storage/bucket/create",
            &json!({ "name": name }),
        )
        .await
    }

    pub async fn presign_put(
        &self,
        bucket: &str,
        key: &str,
        content_type: &str,
        max_bytes: u64,
        request_id: &str,
    ) -> Result<PresignData, InfraiError> {
        let path = format!("/v1/storage/object/presign/{bucket}/{key}");
        let body = PresignBody {
            op: "put",
            expires_seconds: 600,
            content_type: Some(content_type),
            max_bytes: Some(max_bytes),
            idempotency_key: request_id,
        };
        self.call(Method::POST, &path, &body).await
    }

    pub async fn presign_get(
        &self,
        bucket: &str,
        key: &str,
        request_id: &str,
    ) -> Result<PresignData, InfraiError> {
        let path = format!("/v1/storage/object/presign/{bucket}/{key}");
        let body = PresignBody {
            op: "get",
            expires_seconds: 300,
            content_type: None,
            max_bytes: None,
            idempotency_key: request_id,
        };
        self.call(Method::POST, &path, &body).await
    }

    pub async fn resize_course_image(
        &self,
        image: &str,
        width: u32,
        height: u32,
    ) -> Result<Value, InfraiError> {
        self.call(
            Method::POST,
            "/v1/image/resize",
            &json!({
                "image": image,
                "width": width,
                "height": height,
                "fit": "cover",
                "enlarge": false,
                "format": "webp",
                "store": true
            }),
        )
        .await
    }

    async fn call<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        body: &B,
    ) -> Result<T, InfraiError> {
        let mut delay = Duration::from_millis(250);
        for attempt in 0..4 {
            let response = self
                .http
                .request(method.clone(), format!("{}{}", self.base_url, path))
                .header("Authorization", format!("Bearer {}", self.key))
                .json(body)
                .send()
                .await
                .map_err(|error| InfraiError::Transport(error.to_string()))?;
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok());
            let envelope: Envelope<T> = response
                .json()
                .await
                .map_err(|error| InfraiError::Decode(error.to_string()))?;

            if status == 429 && attempt < 3 {
                tokio::time::sleep(retry_after.map(Duration::from_secs).unwrap_or(delay)).await;
                delay *= 2;
                continue;
            }
            if !envelope.ok {
                let error = envelope.error.unwrap_or(ApiErrorBody {
                    code: None,
                    message: None,
                    hint: None,
                });
                return Err(InfraiError::Api {
                    status,
                    code: error.code.unwrap_or_else(|| "API_ERROR".into()),
                    message: error
                        .hint
                        .or(error.message)
                        .unwrap_or_else(|| "request rejected".into()),
                });
            }
            return envelope.data.ok_or(InfraiError::MissingData);
        }
        unreachable!("retry loop returns on its final attempt")
    }
}
