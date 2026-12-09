use std::time::Duration;

use cerc_domain::{AdminDashboardStats, LeaderboardResult};
use moka::future::Cache;
use sqlx::PgPool;

use crate::config::Config;
use crate::services::s3::S3Service;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Config,
    pub s3: S3Service,
    pub leaderboard_cache: Cache<String, LeaderboardResult>,
    pub admin_stats_cache: Cache<(), AdminDashboardStats>,
}

impl AppState {
    pub fn new(db: PgPool, config: Config) -> Self {
        let s3 = S3Service::from_config(&config);
        let leaderboard_cache = Cache::builder()
            .max_capacity(32)
            .time_to_live(Duration::from_secs(30))
            .build();
        let admin_stats_cache = Cache::builder()
            .max_capacity(4)
            .time_to_live(Duration::from_secs(60))
            .build();

        Self {
            db,
            config,
            s3,
            leaderboard_cache,
            admin_stats_cache,
        }
    }

    pub fn invalidate_leaderboard(&self) {
        self.leaderboard_cache.invalidate_all();
    }

    pub fn invalidate_admin_stats(&self) {
        self.admin_stats_cache.invalidate_all();
    }
}
