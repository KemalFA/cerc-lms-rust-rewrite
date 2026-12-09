use std::time::Duration;

use aws_config::{BehaviorVersion, Region};
use aws_sdk_s3::config::Credentials;
use aws_sdk_s3::error::ProvideErrorMetadata;
use aws_sdk_s3::presigning::PresigningConfig;
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::Client;

use crate::config::Config;
use crate::error::AppError;

/// Default presigned PUT URL lifetime in seconds (5 minutes).
const PRESIGN_EXPIRY_SECS: u64 = 300;

/// Streaming S3 object response containing the byte stream and MIME content type.
pub struct S3ObjectStream {
    pub body: ByteStream,
    pub content_type: String,
}

/// Presigned upload payload returned after generating an S3 PUT URL.
#[derive(Debug, Clone)]
pub struct PresignedUpload {
    pub presigned_url: String,
    pub key: String,
}

/// Concrete S3 client wrapper for presigning uploads, streaming objects, and deleting objects.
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

    /// Generates a 300-second presigned `PUT` URL for uploading an object to S3.
    pub async fn presign_put(
        &self,
        key: &str,
        content_type: &str,
        content_length: i64,
    ) -> Result<PresignedUpload, AppError> {
        let presigning_config =
            PresigningConfig::expires_in(Duration::from_secs(PRESIGN_EXPIRY_SECS))
                .map_err(|err| AppError::Internal(format!("Invalid S3 presign config: {err}")))?;

        let presigned = self
            .client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_type(content_type)
            .content_length(content_length)
            .presigned(presigning_config)
            .await
            .map_err(|err| AppError::Internal(format!("Failed to generate presigned URL: {err}")))?;

        Ok(PresignedUpload {
            presigned_url: presigned.uri().to_string(),
            key: key.to_string(),
        })
    }

    /// Streams an object from S3, mapping `NoSuchKey` to `AppError::NotFound`.
    pub async fn get_object_stream(&self, key: &str) -> Result<S3ObjectStream, AppError> {
        let output = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|err| {
                let is_not_found = err
                    .as_service_error()
                    .is_some_and(|svc| svc.is_no_such_key() || svc.code() == Some("NoSuchKey"));
                if is_not_found {
                    AppError::NotFound("File not found".to_string())
                } else {
                    AppError::Internal(format!("Failed to fetch S3 object: {err}"))
                }
            })?;

        let content_type = output
            .content_type
            .filter(|ct| !ct.trim().is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_string());

        Ok(S3ObjectStream {
            body: output.body,
            content_type,
        })
    }

    /// Deletes an object from S3 by key.
    pub async fn delete_object(&self, key: &str) -> Result<(), AppError> {
        self.client
            .delete_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|err| AppError::Internal(format!("Failed to delete S3 object: {err}")))?;

        Ok(())
    }
}
