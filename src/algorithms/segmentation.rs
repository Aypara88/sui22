//! Image segmentation algorithms

use crate::{ProcessingParams, error::ProcessingError};
use image::{DynamicImage, Rgb, ImageBuffer};
use std::collections::HashMap;

/// Segment image using threshold-based segmentation
pub async fn segment_image(
    image: &DynamicImage,
    params: &ProcessingParams,
) -> Result<(Vec<u8>, HashMap<String, f64>), ProcessingError> {
    let gray_image = image.to_luma8();
    let threshold = (params.threshold * 255.0) as u8;
    
    // Apply binary thresholding
    let (width, height) = gray_image.dimensions();
    let mut segmented = ImageBuffer::new(width, height);
    
    let mut foreground_pixels = 0u32;
    let total_pixels = width * height;
    
    for (x, y, pixel) in gray_image.enumerate_pixels() {
        let value = pixel.0[0];
        let new_value = if value > threshold {
            foreground_pixels += 1;
            Rgb([255, 255, 255]) // White for foreground
        } else {
            Rgb([0, 0, 0]) // Black for background
        };
        segmented.put_pixel(x, y, new_value);
    }
    
    // Calculate segmentation metrics
    let foreground_ratio = foreground_pixels as f64 / total_pixels as f64;
    let background_ratio = 1.0 - foreground_ratio;
    
    // Convert to bytes
    let mut buffer = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    segmented.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(ProcessingError::ImageError)?;
    
    let mut metrics = HashMap::new();
    metrics.insert("threshold".to_string(), threshold as f64);
    metrics.insert("foreground_pixels".to_string(), foreground_pixels as f64);
    metrics.insert("background_pixels".to_string(), (total_pixels - foreground_pixels) as f64);
    metrics.insert("foreground_ratio".to_string(), foreground_ratio);
    metrics.insert("background_ratio".to_string(), background_ratio);
    
    Ok((buffer, metrics))
}
