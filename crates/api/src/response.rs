use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ApiSuccess<T: Serialize> {
    pub data: T,
}

impl<T: Serialize> ApiSuccess<T> {
    #[must_use]
    pub const fn new(data: T) -> Self {
        Self { data }
    }

    #[must_use]
    pub fn with_status(status: StatusCode, data: T) -> Response {
        (status, Json(Self { data })).into_response()
    }
}

impl<T: Serialize> IntoResponse for ApiSuccess<T> {
    fn into_response(self) -> Response {
        (StatusCode::OK, Json(self)).into_response()
    }
}
