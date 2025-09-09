//! Scientific Image Processing Engine for Sui Blockchain
//! 
//! This library provides comprehensive image processing capabilities
//! designed for scientific applications on the Sui blockchain.

pub mod algorithms;
pub mod formats;
pub mod pipeline;
pub mod metrics;
pub mod blockchain;
pub mod error;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Processing types supported by the engine
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ProcessingType {
    HistogramAnalysis = 1,
    EdgeDetection = 2,
    NoiseReduction = 3,
    Segmentation = 4,
    FeatureExtraction = 5,
}

/// Image metadata structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageMetadata {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub bit_depth: u8,
    pub format: String,
    pub file_size: u64,
    pub checksum: Vec<u8>,
}

/// Processing parameters
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingParams {
    pub processing_type: ProcessingType,
    pub threshold: f64,
    pub kernel_size: u8,
    pub iterations: u32,
    pub custom_params: HashMap<String, f64>,
}

/// Processing result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingResult {
    pub success: bool,
    pub output_data: Vec<u8>,
    pub metrics: HashMap<String, f64>,
    pub processing_time_ms: u64,
    pub error_message: Option<String>,
}

/// Main image processing engine
pub struct ImageProcessor {
    config: ProcessorConfig,
}

#[derive(Debug, Clone)]
pub struct ProcessorConfig {
    pub max_image_size: usize,
    pub parallel_processing: bool,
    pub quality_threshold: f64,
}

impl Default for ProcessorConfig {
    fn default() -> Self {
        Self {
            max_image_size: 100 * 1024 * 1024, // 100MB
            parallel_processing: true,
            quality_threshold: 0.8,
        }
    }
}

impl ImageProcessor {
    pub fn new(config: ProcessorConfig) -> Self {
        Self { config }
    }

    pub fn with_default_config() -> Self {
        Self::new(ProcessorConfig::default())
    }

    /// Process an image with the given parameters
    pub async fn process_image(
        &self,
        image_data: &[u8],
        params: &ProcessingParams,
    ) -> Result<ProcessingResult, error::ProcessingError> {
        let start_time = std::time::Instant::now();
        
        // Validate input
        if image_data.len() > self.config.max_image_size {
            return Err(error::ProcessingError::ImageTooLarge);
        }

        // Load and validate image
        let image = formats::load_image(image_data)?;
        let metadata = formats::extract_metadata(&image, image_data)?;

        // Execute processing pipeline
        let result = match params.processing_type {
            ProcessingType::HistogramAnalysis => {
                algorithms::histogram::analyze_histogram(&image, params).await
            }
            ProcessingType::EdgeDetection => {
                algorithms::edges::detect_edges(&image, params).await
            }
            ProcessingType::NoiseReduction => {
                algorithms::noise::reduce_noise(&image, params).await
            }
            ProcessingType::Segmentation => {
                algorithms::segmentation::segment_image(&image, params).await
            }
            ProcessingType::FeatureExtraction => {
                algorithms::features::extract_features(&image, params).await
            }
        };

        let processing_time = start_time.elapsed().as_millis() as u64;

        match result {
            Ok((output_data, metrics)) => Ok(ProcessingResult {
                success: true,
                output_data,
                metrics,
                processing_time_ms: processing_time,
                error_message: None,
            }),
            Err(e) => Ok(ProcessingResult {
                success: false,
                output_data: Vec::new(),
                metrics: HashMap::new(),
                processing_time_ms: processing_time,
                error_message: Some(e.to_string()),
            }),
        }
    }

    /// Validate processing parameters
    pub fn validate_params(&self, params: &ProcessingParams) -> Result<(), error::ProcessingError> {
        if params.threshold < 0.0 || params.threshold > 1.0 {
            return Err(error::ProcessingError::InvalidParameters("Threshold must be between 0.0 and 1.0".to_string()));
        }

        if params.kernel_size == 0 || params.kernel_size > 31 {
            return Err(error::ProcessingError::InvalidParameters("Kernel size must be between 1 and 31".to_string()));
        }

        if params.iterations == 0 || params.iterations > 1000 {
            return Err(error::ProcessingError::InvalidParameters("Iterations must be between 1 and 1000".to_string()));
        }

        Ok(())
    }
}
