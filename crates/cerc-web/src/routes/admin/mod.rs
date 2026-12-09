use axum::Router;

use crate::state::AppState;

pub mod courses;
pub mod curriculum;
pub mod leaderboard;
pub mod logs;
pub mod overview;
pub mod review;
pub mod users;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(overview::router())
        .merge(courses::router())
        .merge(curriculum::router())
        .merge(users::router())
        .merge(review::router())
        .merge(leaderboard::router())
        .merge(logs::router())
}
