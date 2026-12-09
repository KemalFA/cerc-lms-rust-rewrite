use aws_config::{BehaviorVersion, Region};
use aws_sdk_s3::config::Credentials;
use aws_sdk_s3::Client;

use crate::config::Config;

/// Concrete S3 client wrapper (Wave 0 stub; Slice 1C implements presigning, streaming & delete).
#[derive(Debug, Clone)]
pub struct S3Service {
    pub client: Client,
    pub bucket: String,
    pub endpoint_url: String,
}

impl S3Service {
    pub fn from_config(config: &Config) -> Self {
        let creds = Credentials::new(
            config.aws_access_key_id.clone(),
            config.aws_secret_access_key.clone(),
            None,
            None,
            "cerc-env",
        );

        let s3_conf = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new(config.aws_region.clone()))
            .endpoint_url(config.aws_endpoint_url_s3.clone())
            .credentials_provider(creds)
            .force_path_style(false)
            .build();

        Self {
            client: Client::from_conf(s3_conf),
            bucket: config.s3_bucket_images.clone(),
            endpoint_url: config.aws_endpoint_url_s3.clone(),
        }
    }
}
