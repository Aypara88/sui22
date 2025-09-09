//! Error types for the image processing engine

use thiserror::Error;

#[derive(Error, Debug)]
pub enum ProcessingError {
    #[error("Image format not supported: {0}")]
    UnsupportedFormat(String),
    
    #[error("Image too large: exceeds maximum size limit")]
    ImageTooLarge,
    
    #[error("Invalid processing parameters: {0}")]
    InvalidParameters(String),
    
    #[error("Processing failed: {0}")]
    ProcessingFailed(String),
    
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    
    #[error("Image error: {0}")]
    ImageError(#[from] image::ImageError),
    
    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),
    
    #[error("Blockchain integration error: {0}")]
    BlockchainError(String),
}
