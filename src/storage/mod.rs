//! Image storage and metadata management

pub mod metadata;
pub mod storage_backend;
pub mod versioning;
pub mod compression;
pub mod indexing;

use crate::{ImageMetadata, error::ProcessingError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Storage configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub backend: StorageBackend,
    pub compression_enabled: bool,
    pub compression_quality: u8,
    pub metadata_indexing: bool,
    pub versioning_enabled: bool,
    pub max_file_size: u64,
    pub allowed_formats: Vec<String>,
}

/// Storage backend types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StorageBackend {
    Local { base_path: PathBuf },
    Ipfs { gateway_url: String, api_url: String },
    S3 { bucket: String, region: String, access_key: String, secret_key: String },
    Sui { package_id: String, storage_type: String },
}

/// Enhanced image metadata with scientific information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnhancedImageMetadata {
    pub basic: ImageMetadata,
    pub scientific: ScientificMetadata,
    pub processing_history: Vec<ProcessingRecord>,
    pub storage_info: StorageInfo,
    pub quality_metrics: QualityMetrics,
}

/// Scientific metadata for research applications
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScientificMetadata {
    pub acquisition_date: Option<chrono::DateTime<chrono::Utc>>,
    pub instrument: Option<String>,
    pub magnification: Option<f64>,
    pub resolution_dpi: Option<f64>,
    pub pixel_size_um: Option<f64>,
    pub exposure_time_ms: Option<f64>,
    pub wavelength_nm: Option<f64>,
    pub temperature_c: Option<f64>,
    pub ph_level: Option<f64>,
    pub staining_method: Option<String>,
    pub specimen_type: Option<String>,
    pub researcher: Option<String>,
    pub institution: Option<String>,
    pub project_id: Option<String>,
    pub experiment_id: Option<String>,
    pub custom_fields: HashMap<String, String>,
}

/// Processing history record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingRecord {
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub processing_type: String,
    pub parameters: HashMap<String, f64>,
    pub processor_version: String,
    pub execution_time_ms: u64,
    pub success: bool,
    pub output_hash: Option<String>,
    pub quality_score: Option<f64>,
}

/// Storage information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageInfo {
    pub storage_id: String,
    pub backend_type: String,
    pub storage_path: String,
    pub compressed: bool,
    pub compression_ratio: Option<f64>,
    pub stored_at: chrono::DateTime<chrono::Utc>,
    pub last_accessed: chrono::DateTime<chrono::Utc>,
    pub access_count: u64,
    pub replicas: Vec<String>,
}

/// Image quality metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityMetrics {
    pub sharpness_score: Option<f64>,
    pub noise_level: Option<f64>,
    pub contrast_ratio: Option<f64>,
    pub brightness_level: Option<f64>,
    pub saturation_level: Option<f64>,
    pub blur_detection: Option<f64>,
    pub artifact_score: Option<f64>,
    pub overall_quality: Option<f64>,
}

/// Main storage manager
pub struct StorageManager {
    config: StorageConfig,
    backend: Box<dyn storage_backend::StorageBackend>,
    metadata_index: indexing::MetadataIndex,
    version_manager: versioning::VersionManager,
}

impl StorageManager {
    pub async fn new(config: StorageConfig) -> Result<Self, ProcessingError> {
        let backend = storage_backend::create_backend(&config.backend).await?;
        let metadata_index = indexing::MetadataIndex::new(&config).await?;
        let version_manager = versioning::VersionManager::new(&config).await?;

        Ok(Self {
            config,
            backend,
            metadata_index,
            version_manager,
        })
    }

    /// Store image with metadata
    pub async fn store_image(
        &mut self,
        image_data: &[u8],
        metadata: EnhancedImageMetadata,
    ) -> Result<String, ProcessingError> {
        // Validate image format
        self.validate_image_format(&metadata.basic.format)?;
        
        // Validate file size
        if image_data.len() as u64 > self.config.max_file_size {
            return Err(ProcessingError::ImageTooLarge);
        }

        // Compress if enabled
        let (final_data, compression_info) = if self.config.compression_enabled {
            compression::compress_image(image_data, self.config.compression_quality).await?
        } else {
            (image_data.to_vec(), None)
        };

        // Generate storage ID
        let storage_id = self.generate_storage_id(&metadata)?;

        // Store in backend
        let storage_path = self.backend.store(&storage_id, &final_data).await?;

        // Update metadata with storage info
        let mut updated_metadata = metadata;
        updated_metadata.storage_info = StorageInfo {
            storage_id: storage_id.clone(),
            backend_type: self.get_backend_type(),
            storage_path,
            compressed: compression_info.is_some(),
            compression_ratio: compression_info.map(|info| info.ratio),
            stored_at: chrono::Utc::now(),
            last_accessed: chrono::Utc::now(),
            access_count: 0,
            replicas: Vec::new(),
        };

        // Index metadata if enabled
        if self.config.metadata_indexing {
            self.metadata_index.index_metadata(&storage_id, &updated_metadata).await?;
        }

        // Create version if enabled
        if self.config.versioning_enabled {
            self.version_manager.create_version(&storage_id, &updated_metadata).await?;
        }

        Ok(storage_id)
    }

    /// Retrieve image by storage ID
    pub async fn retrieve_image(&mut self, storage_id: &str) -> Result<(Vec<u8>, EnhancedImageMetadata), ProcessingError> {
        // Get metadata
        let mut metadata = self.metadata_index.get_metadata(storage_id).await?
            .ok_or_else(|| ProcessingError::ProcessingFailed("Image not found".to_string()))?;

        // Retrieve from backend
        let compressed_data = self.backend.retrieve(storage_id).await?;

        // Decompress if needed
        let image_data = if metadata.storage_info.compressed {
            compression::decompress_image(&compressed_data).await?
        } else {
            compressed_data
        };

        // Update access info
        metadata.storage_info.last_accessed = chrono::Utc::now();
        metadata.storage_info.access_count += 1;
        
        if self.config.metadata_indexing {
            self.metadata_index.update_metadata(storage_id, &metadata).await?;
        }

        Ok((image_data, metadata))
    }

    /// Search images by metadata criteria
    pub async fn search_images(&self, criteria: SearchCriteria) -> Result<Vec<SearchResult>, ProcessingError> {
        if !self.config.metadata_indexing {
            return Err(ProcessingError::ProcessingFailed("Metadata indexing not enabled".to_string()));
        }

        self.metadata_index.search(&criteria).await
    }

    /// Add processing record to image
    pub async fn add_processing_record(
        &mut self,
        storage_id: &str,
        record: ProcessingRecord,
    ) -> Result<(), ProcessingError> {
        let mut metadata = self.metadata_index.get_metadata(storage_id).await?
            .ok_or_else(|| ProcessingError::ProcessingFailed("Image not found".to_string()))?;

        metadata.processing_history.push(record);

        if self.config.metadata_indexing {
            self.metadata_index.update_metadata(storage_id, &metadata).await?;
        }

        if self.config.versioning_enabled {
            self.version_manager.create_version(storage_id, &metadata).await?;
        }

        Ok(())
    }

    /// Get processing history for image
    pub async fn get_processing_history(&self, storage_id: &str) -> Result<Vec<ProcessingRecord>, ProcessingError> {
        let metadata = self.metadata_index.get_metadata(storage_id).await?
            .ok_or_else(|| ProcessingError::ProcessingFailed("Image not found".to_string()))?;

        Ok(metadata.processing_history)
    }

    /// Update quality metrics
    pub async fn update_quality_metrics(
        &mut self,
        storage_id: &str,
        metrics: QualityMetrics,
    ) -> Result<(), ProcessingError> {
        let mut metadata = self.metadata_index.get_metadata(storage_id).await?
            .ok_or_else(|| ProcessingError::ProcessingFailed("Image not found".to_string()))?;

        metadata.quality_metrics = metrics;

        if self.config.metadata_indexing {
            self.metadata_index.update_metadata(storage_id, &metadata).await?;
        }

        Ok(())
    }

    /// Delete image and metadata
    pub async fn delete_image(&mut self, storage_id: &str) -> Result<(), ProcessingError> {
        // Delete from backend
        self.backend.delete(storage_id).await?;

        // Remove from index
        if self.config.metadata_indexing {
            self.metadata_index.remove_metadata(storage_id).await?;
        }

        // Remove versions
        if self.config.versioning_enabled {
            self.version_manager.delete_versions(storage_id).await?;
        }

        Ok(())
    }

    /// Get storage statistics
    pub async fn get_storage_stats(&self) -> Result<StorageStats, ProcessingError> {
        let backend_stats = self.backend.get_stats().await?;
        let index_stats = if self.config.metadata_indexing {
            Some(self.metadata_index.get_stats().await?)
        } else {
            None
        };

        Ok(StorageStats {
            total_images: backend_stats.total_files,
            total_size_bytes: backend_stats.total_size,
            compressed_images: backend_stats.compressed_files,
            compression_savings: backend_stats.compression_savings,
            indexed_images: index_stats.map(|s| s.indexed_count).unwrap_or(0),
            average_quality_score: index_stats.and_then(|s| s.average_quality),
        })
    }

    // Helper methods
    fn validate_image_format(&self, format: &str) -> Result<(), ProcessingError> {
        if !self.config.allowed_formats.contains(&format.to_lowercase()) {
            return Err(ProcessingError::UnsupportedFormat(format.to_string()));
        }
        Ok(())
    }

    fn generate_storage_id(&self, metadata: &EnhancedImageMetadata) -> Result<String, ProcessingError> {
        use sha2::{Sha256, Digest};
        
        let mut hasher = Sha256::new();
        hasher.update(&metadata.basic.checksum);
        hasher.update(chrono::Utc::now().timestamp().to_string().as_bytes());
        
        let hash = hasher.finalize();
        Ok(format!("img_{}", hex::encode(&hash[..16])))
    }

    fn get_backend_type(&self) -> String {
        match &self.config.backend {
            StorageBackend::Local { .. } => "local".to_string(),
            StorageBackend::Ipfs { .. } => "ipfs".to_string(),
            StorageBackend::S3 { .. } => "s3".to_string(),
            StorageBackend::Sui { .. } => "sui".to_string(),
        }
    }
}

/// Search criteria for finding images
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchCriteria {
    pub format: Option<String>,
    pub min_width: Option<u32>,
    pub max_width: Option<u32>,
    pub min_height: Option<u32>,
    pub max_height: Option<u32>,
    pub processing_types: Option<Vec<String>>,
    pub date_range: Option<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)>,
    pub min_quality: Option<f64>,
    pub instrument: Option<String>,
    pub specimen_type: Option<String>,
    pub researcher: Option<String>,
    pub project_id: Option<String>,
    pub custom_fields: Option<HashMap<String, String>>,
}

/// Search result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub storage_id: String,
    pub metadata: EnhancedImageMetadata,
    pub relevance_score: f64,
}

/// Storage statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageStats {
    pub total_images: u64,
    pub total_size_bytes: u64,
    pub compressed_images: u64,
    pub compression_savings: f64,
    pub indexed_images: u64,
    pub average_quality_score: Option<f64>,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            backend: StorageBackend::Local {
                base_path: PathBuf::from("./storage"),
            },
            compression_enabled: true,
            compression_quality: 85,
            metadata_indexing: true,
            versioning_enabled: true,
            max_file_size: 100 * 1024 * 1024, // 100MB
            allowed_formats: vec![
                "png".to_string(),
                "jpg".to_string(),
                "jpeg".to_string(),
                "tiff".to_string(),
                "bmp".to_string(),
            ],
        }
    }
}
