use std::env;
use std::net::SocketAddr;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable: {0}")]
    Missing(&'static str),
    #[error("invalid environment variable {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub host: String,
    pub port: u16,
    pub app_url: String,
    pub auth_secret: String,
    pub auth_url: String,
    pub aws_access_key_id: String,
    pub aws_secret_access_key: String,
    pub aws_endpoint_url_s3: String,
    pub aws_region: String,
    pub s3_bucket_images: String,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url = required_non_empty("DATABASE_URL")?;
        let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port_raw = env::var("PORT").unwrap_or_else(|_| "3000".to_string());
        let port = port_raw.parse::<u16>().map_err(|e| ConfigError::Invalid {
            name: "PORT",
            reason: e.to_string(),
        })?;

        let auth_secret = required_non_empty("BETTER_AUTH_SECRET")?;
        let auth_url = required_non_empty("BETTER_AUTH_URL")?;
        let app_url = env::var("NEXT_PUBLIC_APP_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| auth_url.clone());

        let aws_access_key_id = required_non_empty("AWS_ACCESS_KEY_ID")?;
        let aws_secret_access_key = required_non_empty("AWS_SECRET_ACCESS_KEY")?;
        let aws_endpoint_url_s3 = required_non_empty("AWS_ENDPOINT_URL_S3")?;
        let aws_region = required_non_empty("AWS_REGION")?;
        let s3_bucket_images = required_non_empty("NEXT_PUBLIC_S3_BUCKET_NAME_IMAGES")?;

        Ok(Self {
            database_url,
            host,
            port,
            app_url,
            auth_secret,
            auth_url,
            aws_access_key_id,
            aws_secret_access_key,
            aws_endpoint_url_s3,
            aws_region,
            s3_bucket_images,
        })
    }

    pub fn bind_addr(&self) -> Result<SocketAddr, ConfigError> {
        format!("{}:{}", self.host, self.port)
            .parse::<SocketAddr>()
            .map_err(|e| ConfigError::Invalid {
                name: "HOST/PORT",
                reason: e.to_string(),
            })
    }
}

fn required_non_empty(name: &'static str) -> Result<String, ConfigError> {
    let val = env::var(name).map_err(|_| ConfigError::Missing(name))?;
    if val.trim().is_empty() {
        return Err(ConfigError::Missing(name));
    }
    Ok(val)
}
