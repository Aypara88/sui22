//! Histogram analysis algorithms

use crate::{ProcessingParams, error::ProcessingError};
use image::{DynamicImage, Rgb};
use std::collections::HashMap;
use rayon::prelude::*;

/// Analyze image histogram and compute statistics
pub async fn analyze_histogram(
    image: &DynamicImage,
    _params: &ProcessingParams,
) -> Result<(Vec<u8>, HashMap<String, f64>), ProcessingError> {
    let rgb_image = image.to_rgb8();
    let (width, height) = rgb_image.dimensions();
    
    // Compute histograms for each channel
    let mut red_hist = vec![0u32; 256];
    let mut green_hist = vec![0u32; 256];
    let mut blue_hist = vec![0u32; 256];
    
    // Parallel histogram computation
    let pixels: Vec<_> = rgb_image.pixels().collect();
    let chunk_size = pixels.len() / rayon::current_num_threads().max(1);
    
    let histograms: Vec<_> = pixels
        .par_chunks(chunk_size)
        .map(|chunk| {
            let mut r_hist = vec![0u32; 256];
            let mut g_hist = vec![0u32; 256];
            let mut b_hist = vec![0u32; 256];
            
            for pixel in chunk {
                let Rgb([r, g, b]) = **pixel;
                r_hist[r as usize] += 1;
                g_hist[g as usize] += 1;
                b_hist[b as usize] += 1;
            }
            
            (r_hist, g_hist, b_hist)
        })
        .collect();
    
    // Combine histograms
    for (r_hist, g_hist, b_hist) in histograms {
        for i in 0..256 {
            red_hist[i] += r_hist[i];
            green_hist[i] += g_hist[i];
            blue_hist[i] += b_hist[i];
        }
    }
    
    // Compute statistics
    let total_pixels = (width * height) as f64;
    let red_mean = compute_mean(&red_hist, total_pixels);
    let green_mean = compute_mean(&green_hist, total_pixels);
    let blue_mean = compute_mean(&blue_hist, total_pixels);
    
    let red_std = compute_std(&red_hist, red_mean, total_pixels);
    let green_std = compute_std(&green_hist, green_mean, total_pixels);
    let blue_std = compute_std(&blue_hist, blue_mean, total_pixels);
    
    // Create output data (histogram visualization)
    let output_data = create_histogram_visualization(&red_hist, &green_hist, &blue_hist)?;
    
    let mut metrics = HashMap::new();
    metrics.insert("red_mean".to_string(), red_mean);
    metrics.insert("green_mean".to_string(), green_mean);
    metrics.insert("blue_mean".to_string(), blue_mean);
    metrics.insert("red_std".to_string(), red_std);
    metrics.insert("green_std".to_string(), green_std);
    metrics.insert("blue_std".to_string(), blue_std);
    metrics.insert("total_pixels".to_string(), total_pixels);
    
    Ok((output_data, metrics))
}

fn compute_mean(histogram: &[u32], total_pixels: f64) -> f64 {
    let sum: f64 = histogram
        .iter()
        .enumerate()
        .map(|(value, &count)| value as f64 * count as f64)
        .sum();
    sum / total_pixels
}

fn compute_std(histogram: &[u32], mean: f64, total_pixels: f64) -> f64 {
    let variance: f64 = histogram
        .iter()
        .enumerate()
        .map(|(value, &count)| {
            let diff = value as f64 - mean;
            diff * diff * count as f64
        })
        .sum::<f64>() / total_pixels;
    variance.sqrt()
}

fn create_histogram_visualization(
    red_hist: &[u32],
    green_hist: &[u32],
    blue_hist: &[u32],
) -> Result<Vec<u8>, ProcessingError> {
    // Create a simple histogram visualization as PNG
    use image::{ImageBuffer, Rgb};
    
    let width = 256u32;
    let height = 200u32;
    let mut img = ImageBuffer::new(width, height);
    
    // Find max value for normalization
    let max_val = red_hist.iter()
        .chain(green_hist.iter())
        .chain(blue_hist.iter())
        .max()
        .copied()
        .unwrap_or(1);
    
    // Draw histograms
    for x in 0..256 {
        let red_h = (red_hist[x] as f32 / max_val as f32 * height as f32) as u32;
        let green_h = (green_hist[x] as f32 / max_val as f32 * height as f32) as u32;
        let blue_h = (blue_hist[x] as f32 / max_val as f32 * height as f32) as u32;
        
        for y in 0..height {
            let pixel = if y < height - red_h {
                if y < height - green_h {
                    if y < height - blue_h {
                        Rgb([0, 0, 0]) // Background
                    } else {
                        Rgb([0, 0, 255]) // Blue
                    }
                } else {
                    Rgb([0, 255, 0]) // Green
                }
            } else {
                Rgb([255, 0, 0]) // Red
            };
            
            img.put_pixel(x as u32, y, pixel);
        }
    }
    
    // Convert to bytes
    let mut buffer = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buffer);
    img.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(ProcessingError::ImageError)?;
    
    Ok(buffer)
}
