//! Noise reduction algorithms

use crate::{ProcessingParams, error::ProcessingError};
use image::DynamicImage;
use imageproc::filter::{gaussian_blur_f32, median_filter};
use std::collections::HashMap;

/// Reduce noise using Gaussian blur or median filtering
pub async fn reduce_noise(
    image: &DynamicImage,
    params: &ProcessingParams,
) -> Result<(Vec<u8>, HashMap<String, f64>), ProcessingError> {
    let sigma = params.threshold * 2.0; // Use threshold as sigma parameter
    let kernel_size = params.kernel_size as u32;
    
    let processed_image = if kernel_size % 2 == 1 && kernel_size >= 3 {
        // Use median filter for odd kernel sizes
        let gray_image = image.to_luma8();
        let filtered = median_filter(&gray_image, kernel_size, kernel_size);
        DynamicImage::ImageLuma8(filtered)
    } else {
        // Use Gaussian blur
        let rgb_image = image.to_rgb32f();
        let blurred = gaussian_blur_f32(&rgb_image, sigma as f32);
        DynamicImage::ImageRgb32F(blurred)
    };
    
    // Calculate noise reduction metrics (simplified)
    let original_variance = calculate_image_variance(image);
    let processed_variance = calculate_image_variance(&processed_image);
    let noise_reduction_ratio = 1.0 - (processed_variance / original_variance);
    
    // Convert to bytes
    let mut buffer = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    processed_image.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(ProcessingError::ImageError)?;
    
    let mut metrics = HashMap::new();
    metrics.insert("original_variance".to_string(), original_variance);
    metrics.insert("processed_variance".to_string(), processed_variance);
    metrics.insert("noise_reduction_ratio".to_string(), noise_reduction_ratio);
    metrics.insert("sigma".to_string(), sigma);
    metrics.insert("kernel_size".to_string(), kernel_size as f64);
    
    Ok((buffer, metrics))
}

fn calculate_image_variance(image: &DynamicImage) -> f64 {
    let gray = image.to_luma8();
    let pixels: Vec<u8> = gray.pixels().map(|p| p.0[0]).collect();
    
    let mean = pixels.iter().map(|&x| x as f64).sum::<f64>() / pixels.len() as f64;
    let variance = pixels.iter()
        .map(|&x| {
            let diff = x as f64 - mean;
            diff * diff
        })
        .sum::<f64>() / pixels.len() as f64;
    
    variance
}
