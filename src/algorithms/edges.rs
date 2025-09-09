//! Edge detection algorithms

use crate::{ProcessingParams, error::ProcessingError};
use image::DynamicImage;
use imageproc::edges::canny;
use std::collections::HashMap;

/// Detect edges using Canny edge detection
pub async fn detect_edges(
    image: &DynamicImage,
    params: &ProcessingParams,
) -> Result<(Vec<u8>, HashMap<String, f64>), ProcessingError> {
    let gray_image = image.to_luma8();
    
    // Extract parameters
    let low_threshold = (params.threshold * 50.0) as f32;
    let high_threshold = (params.threshold * 150.0) as f32;
    
    // Apply Canny edge detection
    let edges = canny(&gray_image, low_threshold, high_threshold);
    
    // Count edge pixels
    let total_pixels = (edges.width() * edges.height()) as f64;
    let edge_pixels = edges.pixels()
        .filter(|&&pixel| pixel.0[0] > 0)
        .count() as f64;
    
    let edge_density = edge_pixels / total_pixels;
    
    // Convert result to bytes
    let mut buffer = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    edges.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(ProcessingError::ImageError)?;
    
    let mut metrics = HashMap::new();
    metrics.insert("edge_density".to_string(), edge_density);
    metrics.insert("edge_pixels".to_string(), edge_pixels);
    metrics.insert("total_pixels".to_string(), total_pixels);
    metrics.insert("low_threshold".to_string(), low_threshold as f64);
    metrics.insert("high_threshold".to_string(), high_threshold as f64);
    
    Ok((buffer, metrics))
}
