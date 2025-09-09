//! Feature extraction algorithms

use crate::{ProcessingParams, error::ProcessingError};
use image::DynamicImage;
use std::collections::HashMap;
use nalgebra::{DMatrix, DVector};

/// Extract features from image using various methods
pub async fn extract_features(
    image: &DynamicImage,
    params: &ProcessingParams,
) -> Result<(Vec<u8>, HashMap<String, f64>), ProcessingError> {
    let gray_image = image.to_luma8();
    let (width, height) = gray_image.dimensions();
    
    // Convert to matrix for processing
    let mut matrix = DMatrix::zeros(height as usize, width as usize);
    for (x, y, pixel) in gray_image.enumerate_pixels() {
        matrix[(y as usize, x as usize)] = pixel.0[0] as f64 / 255.0;
    }
    
    // Extract various features
    let features = extract_texture_features(&matrix, params)?;
    let shape_features = extract_shape_features(&matrix)?;
    let statistical_features = extract_statistical_features(&matrix)?;
    
    // Combine all features
    let mut all_features = features;
    all_features.extend(shape_features);
    all_features.extend(statistical_features);
    
    // Create feature visualization (heatmap)
    let feature_image = create_feature_heatmap(&matrix, width, height)?;
    
    Ok((feature_image, all_features))
}

fn extract_texture_features(
    matrix: &DMatrix<f64>,
    _params: &ProcessingParams,
) -> Result<HashMap<String, f64>, ProcessingError> {
    let mut features = HashMap::new();
    
    // Calculate Local Binary Pattern (simplified)
    let lbp_uniformity = calculate_lbp_uniformity(matrix);
    features.insert("lbp_uniformity".to_string(), lbp_uniformity);
    
    // Calculate contrast
    let contrast = calculate_contrast(matrix);
    features.insert("contrast".to_string(), contrast);
    
    // Calculate energy
    let energy = calculate_energy(matrix);
    features.insert("energy".to_string(), energy);
    
    Ok(features)
}

fn extract_shape_features(matrix: &DMatrix<f64>) -> Result<HashMap<String, f64>, ProcessingError> {
    let mut features = HashMap::new();
    
    // Calculate moments
    let (m00, m10, m01) = calculate_moments(matrix);
    
    if m00 > 0.0 {
        let centroid_x = m10 / m00;
        let centroid_y = m01 / m00;
        
        features.insert("centroid_x".to_string(), centroid_x);
        features.insert("centroid_y".to_string(), centroid_y);
        features.insert("area".to_string(), m00);
    }
    
    Ok(features)
}

fn extract_statistical_features(matrix: &DMatrix<f64>) -> Result<HashMap<String, f64>, ProcessingError> {
    let mut features = HashMap::new();
    
    let values: Vec<f64> = matrix.iter().copied().collect();
    let n = values.len() as f64;
    
    // Mean
    let mean = values.iter().sum::<f64>() / n;
    features.insert("mean".to_string(), mean);
    
    // Standard deviation
    let variance = values.iter()
        .map(|&x| (x - mean).powi(2))
        .sum::<f64>() / n;
    let std_dev = variance.sqrt();
    features.insert("std_dev".to_string(), std_dev);
    
    // Skewness
    let skewness = values.iter()
        .map(|&x| ((x - mean) / std_dev).powi(3))
        .sum::<f64>() / n;
    features.insert("skewness".to_string(), skewness);
    
    // Kurtosis
    let kurtosis = values.iter()
        .map(|&x| ((x - mean) / std_dev).powi(4))
        .sum::<f64>() / n - 3.0;
    features.insert("kurtosis".to_string(), kurtosis);
    
    Ok(features)
}

fn calculate_lbp_uniformity(matrix: &DMatrix<f64>) -> f64 {
    // Simplified LBP uniformity calculation
    let (rows, cols) = matrix.shape();
    let mut uniform_patterns = 0;
    let mut total_patterns = 0;
    
    for i in 1..rows-1 {
        for j in 1..cols-1 {
            let center = matrix[(i, j)];
            let mut pattern = 0u8;
            let mut transitions = 0;
            
            let neighbors = [
                matrix[(i-1, j-1)], matrix[(i-1, j)], matrix[(i-1, j+1)],
                matrix[(i, j+1)], matrix[(i+1, j+1)], matrix[(i+1, j)],
                matrix[(i+1, j-1)], matrix[(i, j-1)]
            ];
            
            let mut prev_bit = if neighbors[7] >= center { 1 } else { 0 };
            
            for (k, &neighbor) in neighbors.iter().enumerate() {
                let bit = if neighbor >= center { 1 } else { 0 };
                pattern |= bit << k;
                
                if bit != prev_bit {
                    transitions += 1;
                }
                prev_bit = bit;
            }
            
            if transitions <= 2 {
                uniform_patterns += 1;
            }
            total_patterns += 1;
        }
    }
    
    if total_patterns > 0 {
        uniform_patterns as f64 / total_patterns as f64
    } else {
        0.0
    }
}

fn calculate_contrast(matrix: &DMatrix<f64>) -> f64 {
    let (rows, cols) = matrix.shape();
    let mut contrast = 0.0;
    let mut count = 0;
    
    for i in 0..rows-1 {
        for j in 0..cols-1 {
            let diff_h = (matrix[(i, j)] - matrix[(i, j+1)]).abs();
            let diff_v = (matrix[(i, j)] - matrix[(i+1, j)]).abs();
            contrast += diff_h + diff_v;
            count += 2;
        }
    }
    
    if count > 0 {
        contrast / count as f64
    } else {
        0.0
    }
}

fn calculate_energy(matrix: &DMatrix<f64>) -> f64 {
    matrix.iter().map(|&x| x * x).sum()
}

fn calculate_moments(matrix: &DMatrix<f64>) -> (f64, f64, f64) {
    let (rows, cols) = matrix.shape();
    let mut m00 = 0.0;
    let mut m10 = 0.0;
    let mut m01 = 0.0;
    
    for i in 0..rows {
        for j in 0..cols {
            let value = matrix[(i, j)];
            m00 += value;
            m10 += j as f64 * value;
            m01 += i as f64 * value;
        }
    }
    
    (m00, m10, m01)
}

fn create_feature_heatmap(
    matrix: &DMatrix<f64>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, ProcessingError> {
    use image::{ImageBuffer, Rgb};
    
    let mut heatmap = ImageBuffer::new(width, height);
    
    // Normalize matrix values to 0-255 range
    let min_val = matrix.iter().fold(f64::INFINITY, |a, &b| a.min(b));
    let max_val = matrix.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b));
    let range = max_val - min_val;
    
    for (x, y, pixel) in heatmap.enumerate_pixels_mut() {
        let normalized = if range > 0.0 {
            (matrix[(y as usize, x as usize)] - min_val) / range
        } else {
            0.0
        };
        
        // Create color based on intensity (blue to red heatmap)
        let intensity = (normalized * 255.0) as u8;
        *pixel = if intensity < 128 {
            Rgb([0, 0, intensity * 2])
        } else {
            Rgb([(intensity - 128) * 2, 0, 255 - (intensity - 128) * 2])
        };
    }
    
    // Convert to bytes
    let mut buffer = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    heatmap.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(ProcessingError::ImageError)?;
    
    Ok(buffer)
}
