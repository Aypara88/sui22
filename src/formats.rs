//! Image format handling and metadata extraction

use crate::{ImageMetadata, error::ProcessingError};
use image::{DynamicImage, ImageFormat};
use sha2::{Sha256, Digest};

/// Load image from byte data
pub fn load_image(data: &[u8]) -> Result<DynamicImage, ProcessingError> {
    let format = image::guess_format(data)
        .map_err(|_| ProcessingError::UnsupportedFormat("Unknown format".to_string()))?;
    
    match format {
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Tiff | ImageFormat::Bmp => {
            image::load_from_memory(data).map_err(ProcessingError::ImageError)
        }
        _ => Err(ProcessingError::UnsupportedFormat(format!("{:?}", format))),
    }
}

/// Extract metadata from image
pub fn extract_metadata(image: &DynamicImage, data: &[u8]) -> Result<ImageMetadata, ProcessingError> {
    let (width, height) = image.dimensions();
    let channels = match image {
        DynamicImage::ImageLuma8(_) => 1,
        DynamicImage::ImageLumaA8(_) => 2,
        DynamicImage::ImageRgb8(_) => 3,
        DynamicImage::ImageRgba8(_) => 4,
        DynamicImage::ImageLuma16(_) => 1,
        DynamicImage::ImageLumaA16(_) => 2,
        DynamicImage::ImageRgb16(_) => 3,
        DynamicImage::ImageRgba16(_) => 4,
        _ => 3, // Default to RGB
    };

    let bit_depth = match image {
        DynamicImage::ImageLuma16(_) | 
        DynamicImage::ImageLumaA16(_) | 
        DynamicImage::ImageRgb16(_) | 
        DynamicImage::ImageRgba16(_) => 16,
        _ => 8,
    };

    // Compute SHA256 checksum
    let mut hasher = Sha256::new();
    hasher.update(data);
    let checksum = hasher.finalize().to_vec();

    // Guess format from data
    let format = match image::guess_format(data) {
        Ok(fmt) => format!("{:?}", fmt),
        Err(_) => "Unknown".to_string(),
    };

    Ok(ImageMetadata {
        width,
        height,
        channels,
        bit_depth,
        format,
        file_size: data.len() as u64,
        checksum,
    })
}

/// Convert image to bytes in specified format
pub fn image_to_bytes(image: &DynamicImage, format: ImageFormat) -> Result<Vec<u8>, ProcessingError> {
    let mut buffer = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    
    image.write_to(&mut cursor, format)
        .map_err(ProcessingError::ImageError)?;
    
    Ok(buffer)
}
