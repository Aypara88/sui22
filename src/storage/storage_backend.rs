//! Storage backend implementations

use crate::error::ProcessingError;
use super::StorageBackend;
use async_trait::async_trait;
use std::path::PathBuf;
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Storage backend trait
#[async_trait]
pub trait StorageBackend: Send + Sync {
    async fn store(&self, id: &str, data: &[u8]) -> Result<String, ProcessingError>;
    async fn retrieve(&self, id: &str) -> Result<Vec<u8>, ProcessingError>;
    async fn delete(&self, id: &str) -> Result<(), ProcessingError>;
    async fn exists(&self, id: &str) -> Result<bool, ProcessingError>;
    async fn get_stats(&self) -> Result<BackendStats, ProcessingError>;
}

/// Backend statistics
#[derive(Debug, Clone)]
pub struct BackendStats {
    pub total_files: u64,
    pub total_size: u64,
    pub compressed_files: u64,
    pub compression_savings: f64,
}

/// Create storage backend from configuration
pub async fn create_backend(config: &StorageBackend) -> Result<Box<dyn StorageBackend>, ProcessingError> {
    match config {
        StorageBackend::Local { base_path } => {
            Ok(Box::new(LocalStorageBackend::new(base_path.clone()).await?))
        }
        StorageBackend::Ipfs { gateway_url, api_url } => {
            Ok(Box::new(IpfsStorageBackend::new(gateway_url.clone(), api_url.clone()).await?))
        }
        StorageBackend::S3 { bucket, region, access_key, secret_key } => {
            Ok(Box::new(S3StorageBackend::new(
                bucket.clone(),
                region.clone(),
                access_key.clone(),
                secret_key.clone(),
            ).await?))
        }
        StorageBackend::Sui { package_id, storage_type } => {
            Ok(Box::new(SuiStorageBackend::new(package_id.clone(), storage_type.clone()).await?))
        }
    }
}

/// Local filesystem storage backend
pub struct LocalStorageBackend {
    base_path: PathBuf,
}

impl LocalStorageBackend {
    pub async fn new(base_path: PathBuf) -> Result<Self, ProcessingError> {
        // Create base directory if it doesn't exist
        if !base_path.exists() {
            fs::create_dir_all(&base_path).await
                .map_err(|e| ProcessingError::IoError(e))?;
        }

        Ok(Self { base_path })
    }

    fn get_file_path(&self, id: &str) -> PathBuf {
        // Create subdirectories based on ID prefix for better organization
        let prefix = &id[..2.min(id.len())];
        self.base_path.join(prefix).join(format!("{}.bin", id))
    }
}

#[async_trait]
impl StorageBackend for LocalStorageBackend {
    async fn store(&self, id: &str, data: &[u8]) -> Result<String, ProcessingError> {
        let file_path = self.get_file_path(id);
        
        // Create parent directory if it doesn't exist
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent).await
                .map_err(|e| ProcessingError::IoError(e))?;
        }

        // Write data to file
        let mut file = fs::File::create(&file_path).await
            .map_err(|e| ProcessingError::IoError(e))?;
        
        file.write_all(data).await
            .map_err(|e| ProcessingError::IoError(e))?;
        
        file.sync_all().await
            .map_err(|e| ProcessingError::IoError(e))?;

        Ok(file_path.to_string_lossy().to_string())
    }

    async fn retrieve(&self, id: &str) -> Result<Vec<u8>, ProcessingError> {
        let file_path = self.get_file_path(id);
        
        let mut file = fs::File::open(&file_path).await
            .map_err(|e| ProcessingError::IoError(e))?;
        
        let mut data = Vec::new();
        file.read_to_end(&mut data).await
            .map_err(|e| ProcessingError::IoError(e))?;
        
        Ok(data)
    }

    async fn delete(&self, id: &str) -> Result<(), ProcessingError> {
        let file_path = self.get_file_path(id);
        
        if file_path.exists() {
            fs::remove_file(&file_path).await
                .map_err(|e| ProcessingError::IoError(e))?;
        }
        
        Ok(())
    }

    async fn exists(&self, id: &str) -> Result<bool, ProcessingError> {
        let file_path = self.get_file_path(id);
        Ok(file_path.exists())
    }

    async fn get_stats(&self) -> Result<BackendStats, ProcessingError> {
        let mut total_files = 0u64;
        let mut total_size = 0u64;
        
        let mut entries = fs::read_dir(&self.base_path).await
            .map_err(|e| ProcessingError::IoError(e))?;
        
        while let Some(entry) = entries.next_entry().await
            .map_err(|e| ProcessingError::IoError(e))? {
            
            if entry.file_type().await
                .map_err(|e| ProcessingError::IoError(e))?.is_file() {
                
                let metadata = entry.metadata().await
                    .map_err(|e| ProcessingError::IoError(e))?;
                
                total_files += 1;
                total_size += metadata.len();
            }
        }
        
        Ok(BackendStats {
            total_files,
            total_size,
            compressed_files: 0, // Would need to track this separately
            compression_savings: 0.0,
        })
    }
}

/// IPFS storage backend
pub struct IpfsStorageBackend {
    gateway_url: String,
    api_url: String,
    http_client: reqwest::Client,
}

impl IpfsStorageBackend {
    pub async fn new(gateway_url: String, api_url: String) -> Result<Self, ProcessingError> {
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| ProcessingError::BlockchainError(format!("Failed to create HTTP client: {}", e)))?;

        Ok(Self {
            gateway_url,
            api_url,
            http_client,
        })
    }
}

#[async_trait]
impl StorageBackend for IpfsStorageBackend {
    async fn store(&self, _id: &str, data: &[u8]) -> Result<String, ProcessingError> {
        // Upload to IPFS
        let form = reqwest::multipart::Form::new()
            .part("file", reqwest::multipart::Part::bytes(data.to_vec()));

        let response = self.http_client
            .post(&format!("{}/api/v0/add", self.api_url))
            .multipart(form)
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("IPFS upload failed: {}", e)))?;

        let result: serde_json::Value = response.json().await
            .map_err(|e| ProcessingError::BlockchainError(format!("Failed to parse IPFS response: {}", e)))?;

        let hash = result.get("Hash")
            .and_then(|h| h.as_str())
            .ok_or_else(|| ProcessingError::BlockchainError("No hash in IPFS response".to_string()))?;

        Ok(hash.to_string())
    }

    async fn retrieve(&self, id: &str) -> Result<Vec<u8>, ProcessingError> {
        let url = format!("{}/ipfs/{}", self.gateway_url, id);
        
        let response = self.http_client
            .get(&url)
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("IPFS download failed: {}", e)))?;

        let data = response.bytes().await
            .map_err(|e| ProcessingError::BlockchainError(format!("Failed to read IPFS data: {}", e)))?;

        Ok(data.to_vec())
    }

    async fn delete(&self, _id: &str) -> Result<(), ProcessingError> {
        // IPFS doesn't support deletion in the traditional sense
        // Content is immutable and will be garbage collected if not pinned
        Ok(())
    }

    async fn exists(&self, id: &str) -> Result<bool, ProcessingError> {
        let url = format!("{}/ipfs/{}", self.gateway_url, id);
        
        let response = self.http_client
            .head(&url)
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("IPFS head request failed: {}", e)))?;

        Ok(response.status().is_success())
    }

    async fn get_stats(&self) -> Result<BackendStats, ProcessingError> {
        // IPFS stats would require tracking separately
        Ok(BackendStats {
            total_files: 0,
            total_size: 0,
            compressed_files: 0,
            compression_savings: 0.0,
        })
    }
}

/// S3-compatible storage backend
pub struct S3StorageBackend {
    bucket: String,
    region: String,
    access_key: String,
    secret_key: String,
    http_client: reqwest::Client,
}

impl S3StorageBackend {
    pub async fn new(
        bucket: String,
        region: String,
        access_key: String,
        secret_key: String,
    ) -> Result<Self, ProcessingError> {
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| ProcessingError::BlockchainError(format!("Failed to create HTTP client: {}", e)))?;

        Ok(Self {
            bucket,
            region,
            access_key,
            secret_key,
            http_client,
        })
    }

    fn get_s3_url(&self, key: &str) -> String {
        format!("https://{}.s3.{}.amazonaws.com/{}", self.bucket, self.region, key)
    }
}

#[async_trait]
impl StorageBackend for S3StorageBackend {
    async fn store(&self, id: &str, data: &[u8]) -> Result<String, ProcessingError> {
        let key = format!("images/{}", id);
        let url = self.get_s3_url(&key);
        
        // In a real implementation, you would use AWS SDK or implement S3 authentication
        // This is a simplified placeholder
        let _response = self.http_client
            .put(&url)
            .body(data.to_vec())
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("S3 upload failed: {}", e)))?;

        Ok(key)
    }

    async fn retrieve(&self, id: &str) -> Result<Vec<u8>, ProcessingError> {
        let url = self.get_s3_url(id);
        
        let response = self.http_client
            .get(&url)
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("S3 download failed: {}", e)))?;

        let data = response.bytes().await
            .map_err(|e| ProcessingError::BlockchainError(format!("Failed to read S3 data: {}", e)))?;

        Ok(data.to_vec())
    }

    async fn delete(&self, id: &str) -> Result<(), ProcessingError> {
        let url = self.get_s3_url(id);
        
        let _response = self.http_client
            .delete(&url)
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("S3 delete failed: {}", e)))?;

        Ok(())
    }

    async fn exists(&self, id: &str) -> Result<bool, ProcessingError> {
        let url = self.get_s3_url(id);
        
        let response = self.http_client
            .head(&url)
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("S3 head request failed: {}", e)))?;

        Ok(response.status().is_success())
    }

    async fn get_stats(&self) -> Result<BackendStats, ProcessingError> {
        // S3 stats would require listing objects and calculating totals
        Ok(BackendStats {
            total_files: 0,
            total_size: 0,
            compressed_files: 0,
            compression_savings: 0.0,
        })
    }
}

/// Sui blockchain storage backend
pub struct SuiStorageBackend {
    package_id: String,
    storage_type: String,
}

impl SuiStorageBackend {
    pub async fn new(package_id: String, storage_type: String) -> Result<Self, ProcessingError> {
        Ok(Self {
            package_id,
            storage_type,
        })
    }
}

#[async_trait]
impl StorageBackend for SuiStorageBackend {
    async fn store(&self, id: &str, data: &[u8]) -> Result<String, ProcessingError> {
        // Store data on Sui blockchain using the image_storage module
        // This would involve creating a transaction to call store_processed_image
        
        // For now, return a placeholder object ID
        Ok(format!("sui_object_{}", id))
    }

    async fn retrieve(&self, id: &str) -> Result<Vec<u8>, ProcessingError> {
        // Retrieve data from Sui blockchain by querying the storage object
        
        // Placeholder implementation
        Err(ProcessingError::BlockchainError(format!("Sui storage retrieval not implemented for {}", id)))
    }

    async fn delete(&self, id: &str) -> Result<(), ProcessingError> {
        // Delete from Sui blockchain (if supported by the contract)
        
        // Placeholder implementation
        Err(ProcessingError::BlockchainError(format!("Sui storage deletion not implemented for {}", id)))
    }

    async fn exists(&self, id: &str) -> Result<bool, ProcessingError> {
        // Check if object exists on Sui blockchain
        
        // Placeholder implementation
        Ok(false)
    }

    async fn get_stats(&self) -> Result<BackendStats, ProcessingError> {
        // Get stats from Sui blockchain
        Ok(BackendStats {
            total_files: 0,
            total_size: 0,
            compressed_files: 0,
            compression_savings: 0.0,
        })
    }
}
