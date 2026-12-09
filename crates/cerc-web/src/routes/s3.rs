use axum::Router;

use crate::state::AppState;

/// Wave 0 stub — owned by Slice 1C.
pub fn router() -> Router<AppState> {
    Router::new()
}
