//! HTTP errors shared by the standalone viewer and the service.
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({"code":self.code,"message":self.message})),
        )
            .into_response()
    }
}

pub(crate) fn failure(status: StatusCode, code: &'static str, message: &'static str) -> ApiError {
    ApiError {
        status,
        code,
        message: message.into(),
    }
}
pub(crate) fn missing() -> ApiError {
    failure(
        StatusCode::NOT_FOUND,
        "not_found",
        "Project or run not found",
    )
}
pub(crate) fn identity_error(error: crate::portable::Error) -> ApiError {
    failure(
        StatusCode::BAD_REQUEST,
        error.code,
        "Configure identity with qar config identity --from-git or --name NAME --email EMAIL; check the user configuration",
    )
}
