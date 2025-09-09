//! Enhanced metadata extraction and management

use crate::{ImageMetadata, error::ProcessingError};
use super::{EnhancedImageMetadata, ScientificMetadata, QualityMetrics, StorageInfo, ProcessingRecord};
use image::DynamicImage;
use std::collections::HashMap;

/// Metadata extractor for scientific images
pub struct MetadataExtractor {
    enable_quality_analysis: bool,
    enable_exif_extraction: bool,
}

impl MetadataExtractor {
    pub fn new(enable_quality_analysis: bool, enable_exif_extraction: bool) -> Self {
        Self {
            enable_quality_analysis,
            enable_exif_extraction,
        }
    }

    /// Extract comprehensive metadata from image
    pub async fn extract_metadata(
        &self,
        image: &DynamicImage,
        image_data: &[u8],
        scientific_info: Option<ScientificMetadata>,
    ) -> Result<EnhancedImageMetadata, ProcessingError> {
        // Extract basic metadata
        let basic = crate::formats::extract_metadata(image, image_data)?;

        // Extract scientific metadata
        let scientific = if let Some(sci) = scientific_info {
            sci
        } else {
            self.extract_scientific_metadata(image_data).await?
        };

        // Calculate quality metrics
        let quality_metrics = if self.enable_quality_analysis {
            self.calculate_quality_metrics(image).await?
        } else {
            QualityMetrics {
                sharpness_score: None,
                noise_level: None,
                contrast_ratio: None,
                brightness_level: None,
                saturation_level: None,
                blur_detection: None,
                artifact_score: None,
                overall_quality: None,
            }
        };

        // Initialize empty storage info (will be filled by storage manager)
        let storage_info = StorageInfo {
            storage_id: String::new(),
            backend_type: String::new(),
            storage_path: String::new(),
            compressed: false,
            compression_ratio: None,
            stored_at: chrono::Utc::now(),
            last_accessed: chrono::Utc::now(),
            access_count: 0,
            replicas: Vec::new(),
        };

        Ok(EnhancedImageMetadata {
            basic,
            scientific,
            processing_history: Vec::new(),
            storage_info,
            quality_metrics,
        })
    }

    /// Extract scientific metadata from EXIF and other sources
    async fn extract_scientific_metadata(&self, image_data: &[u8]) -> Result<ScientificMetadata, ProcessingError> {
        let mut scientific = ScientificMetadata {
            acquisition_date: None,
            instrument: None,
            magnification: None,
            resolution_dpi: None,
            pixel_size_um: None,
            exposure_time_ms: None,
            wavelength_nm: None,
            temperature_c: None,
            ph_level: None,
            staining_method: None,
            specimen_type: None,
            researcher: None,
            institution: None,
            project_id: None,
            experiment_id: None,
            custom_fields: HashMap::new(),
        };

        if self.enable_exif_extraction {
            if let Ok(exif_data) = self.extract_exif_data(image_data).await {
                scientific = self.parse_exif_to_scientific(exif_data, scientific)?;
            }
        }

        Ok(scientific)
    }

    /// Calculate image quality metrics
    async fn calculate_quality_metrics(&self, image: &DynamicImage) -> Result<QualityMetrics, ProcessingError> {
        let gray_image = image.to_luma8();
        let (width, height) = gray_image.dimensions();
        
        // Calculate sharpness using Laplacian variance
        let sharpness_score = self.calculate_sharpness(&gray_image).await?;
        
        // Calculate noise level using local standard deviation
        let noise_level = self.calculate_noise_level(&gray_image).await?;
        
        // Calculate contrast ratio
        let contrast_ratio = self.calculate_contrast_ratio(&gray_image).await?;
        
        // Calculate brightness level
        let brightness_level = self.calculate_brightness_level(&gray_image).await?;
        
        // Calculate saturation for color images
        let saturation_level = if image.color().has_color() {
            Some(self.calculate_saturation_level(image).await?)
        } else {
            None
        };
        
        // Detect blur using edge density
        let blur_detection = self.detect_blur(&gray_image).await?;
        
        // Calculate artifact score (compression artifacts, etc.)
        let artifact_score = self.calculate_artifact_score(&gray_image).await?;
        
        // Calculate overall quality score
        let overall_quality = self.calculate_overall_quality(
            sharpness_score,
            noise_level,
            contrast_ratio,
            brightness_level,
            blur_detection,
            artifact_score,
        ).await?;

        Ok(QualityMetrics {
            sharpness_score: Some(sharpness_score),
            noise_level: Some(noise_level),
            contrast_ratio: Some(contrast_ratio),
            brightness_level: Some(brightness_level),
            saturation_level,
            blur_detection: Some(blur_detection),
            artifact_score: Some(artifact_score),
            overall_quality: Some(overall_quality),
        })
    }

    /// Calculate image sharpness using Laplacian variance
    async fn calculate_sharpness(&self, image: &image::GrayImage) -> Result<f64, ProcessingError> {
        use imageproc::filter::filter3x3;
        
        // Laplacian kernel for edge detection
        let laplacian_kernel = [
            0.0, -1.0, 0.0,
            -1.0, 4.0, -1.0,
            0.0, -1.0, 0.0,
        ];
        
        let filtered = filter3x3(image, &laplacian_kernel);
        
        // Calculate variance of the filtered image
        let pixels: Vec<f64> = filtered.pixels().map(|p| p.0[0] as f64).collect();
        let mean = pixels.iter().sum::<f64>() / pixels.len() as f64;
        let variance = pixels.iter()
            .map(|&x| (x - mean).powi(2))
            .sum::<f64>() / pixels.len() as f64;
        
        Ok(variance)
    }

    /// Calculate noise level using local standard deviation
    async fn calculate_noise_level(&self, image: &image::GrayImage) -> Result<f64, ProcessingError> {
        let (width, height) = image.dimensions();
        let window_size = 5u32;
        let mut noise_values = Vec::new();
        
        for y in window_size..height-window_size {
            for x in window_size..width-window_size {
                let mut window_pixels = Vec::new();
                
                for dy in 0..window_size {
                    for dx in 0..window_size {
                        let pixel = image.get_pixel(x + dx - window_size/2, y + dy - window_size/2);
                        window_pixels.push(pixel.0[0] as f64);
                    }
                }
                
                let mean = window_pixels.iter().sum::<f64>() / window_pixels.len() as f64;
                let std_dev = (window_pixels.iter()
                    .map(|&x| (x - mean).powi(2))
                    .sum::<f64>() / window_pixels.len() as f64).sqrt();
                
                noise_values.push(std_dev);
            }
        }
        
        let average_noise = noise_values.iter().sum::<f64>() / noise_values.len() as f64;
        Ok(average_noise)
    }

    /// Calculate contrast ratio
    async fn calculate_contrast_ratio(&self, image: &image::GrayImage) -> Result<f64, ProcessingError> {
        let pixels: Vec<u8> = image.pixels().map(|p| p.0[0]).collect();
        let min_val = *pixels.iter().min().unwrap_or(&0) as f64;
        let max_val = *pixels.iter().max().unwrap_or(&255) as f64;
        
        let contrast_ratio = if min_val > 0.0 {
            max_val / min_val
        } else {
            max_val
        };
        
        Ok(contrast_ratio)
    }

    /// Calculate brightness level
    async fn calculate_brightness_level(&self, image: &image::GrayImage) -> Result<f64, ProcessingError> {
        let pixels: Vec<f64> = image.pixels().map(|p| p.0[0] as f64).collect();
        let mean_brightness = pixels.iter().sum::<f64>() / pixels.len() as f64;
        Ok(mean_brightness / 255.0) // Normalize to 0-1
    }

    /// Calculate saturation level for color images
    async fn calculate_saturation_level(&self, image: &DynamicImage) -> Result<f64, ProcessingError> {
        let rgb_image = image.to_rgb8();
        let mut total_saturation = 0.0;
        let mut pixel_count = 0;
        
        for pixel in rgb_image.pixels() {
            let r = pixel.0[0] as f64 / 255.0;
            let g = pixel.0[1] as f64 / 255.0;
            let b = pixel.0[2] as f64 / 255.0;
            
            let max_val = r.max(g).max(b);
            let min_val = r.min(g).min(b);
            
            let saturation = if max_val > 0.0 {
                (max_val - min_val) / max_val
            } else {
                0.0
            };
            
            total_saturation += saturation;
            pixel_count += 1;
        }
        
        Ok(total_saturation / pixel_count as f64)
    }

    /// Detect blur using edge density
    async fn detect_blur(&self, image: &image::GrayImage) -> Result<f64, ProcessingError> {
        use imageproc::edges::canny;
        
        // Apply Canny edge detection
        let edges = canny(image, 50.0, 150.0);
        
        // Count edge pixels
        let edge_pixels = edges.pixels().filter(|p| p.0[0] > 0).count();
        let total_pixels = (edges.width() * edges.height()) as usize;
        
        let edge_density = edge_pixels as f64 / total_pixels as f64;
        
        // Higher edge density indicates less blur
        Ok(1.0 - edge_density.min(1.0))
    }

    /// Calculate artifact score (compression artifacts, etc.)
    async fn calculate_artifact_score(&self, image: &image::GrayImage) -> Result<f64, ProcessingError> {
        // Simple artifact detection using high-frequency noise
        use imageproc::filter::filter3x3;
        
        let high_pass_kernel = [
            -1.0, -1.0, -1.0,
            -1.0, 8.0, -1.0,
            -1.0, -1.0, -1.0,
        ];
        
        let filtered = filter3x3(image, &high_pass_kernel);
        
        // Calculate mean absolute deviation of high-frequency components
        let high_freq_values: Vec<f64> = filtered.pixels()
            .map(|p| (p.0[0] as i16 - 128).abs() as f64)
            .collect();
        
        let mean_artifact = high_freq_values.iter().sum::<f64>() / high_freq_values.len() as f64;
        
        // Normalize to 0-1 scale (lower is better)
        Ok((mean_artifact / 127.0).min(1.0))
    }

    /// Calculate overall quality score
    async fn calculate_overall_quality(
        &self,
        sharpness: f64,
        noise: f64,
        contrast: f64,
        brightness: f64,
        blur: f64,
        artifacts: f64,
    ) -> Result<f64, ProcessingError> {
        // Normalize sharpness (higher is better)
        let norm_sharpness = (sharpness / 1000.0).min(1.0);
        
        // Normalize noise (lower is better)
        let norm_noise = 1.0 - (noise / 50.0).min(1.0);
        
        // Normalize contrast (higher is better, but cap at reasonable level)
        let norm_contrast = (contrast / 10.0).min(1.0);
        
        // Normalize brightness (closer to 0.5 is better)
        let norm_brightness = 1.0 - (brightness - 0.5).abs() * 2.0;
        
        // Blur is already normalized (lower is better)
        let norm_blur = 1.0 - blur;
        
        // Artifacts is already normalized (lower is better)
        let norm_artifacts = 1.0 - artifacts;
        
        // Weighted average of quality factors
        let weights = [0.25, 0.20, 0.15, 0.10, 0.15, 0.15]; // sharpness, noise, contrast, brightness, blur, artifacts
        let values = [norm_sharpness, norm_noise, norm_contrast, norm_brightness, norm_blur, norm_artifacts];
        
        let weighted_sum: f64 = weights.iter().zip(values.iter())
            .map(|(w, v)| w * v)
            .sum();
        
        Ok(weighted_sum.max(0.0).min(1.0))
    }

    /// Extract EXIF data from image
    async fn extract_exif_data(&self, _image_data: &[u8]) -> Result<HashMap<String, String>, ProcessingError> {
        // Placeholder for EXIF extraction
        // In a real implementation, use a library like `exif` or `kamadak-exif`
        let mut exif_data = HashMap::new();
        
        // Example EXIF fields that might be relevant for scientific images
        exif_data.insert("DateTime".to_string(), "2024-01-01T00:00:00Z".to_string());
        exif_data.insert("Make".to_string(), "Scientific Instruments Inc.".to_string());
        exif_data.insert("Model".to_string(), "MicroScope Pro 3000".to_string());
        exif_data.insert("XResolution".to_string(), "300".to_string());
        exif_data.insert("YResolution".to_string(), "300".to_string());
        
        Ok(exif_data)
    }

    /// Parse EXIF data into scientific metadata
    fn parse_exif_to_scientific(
        &self,
        exif_data: HashMap<String, String>,
        mut scientific: ScientificMetadata,
    ) -> Result<ScientificMetadata, ProcessingError> {
        // Parse acquisition date
        if let Some(datetime_str) = exif_data.get("DateTime") {
            if let Ok(datetime) = chrono::DateTime::parse_from_rfc3339(datetime_str) {
                scientific.acquisition_date = Some(datetime.with_timezone(&chrono::Utc));
            }
        }
        
        // Parse instrument information
        if let Some(make) = exif_data.get("Make") {
            if let Some(model) = exif_data.get("Model") {
                scientific.instrument = Some(format!("{} {}", make, model));
            } else {
                scientific.instrument = Some(make.clone());
            }
        }
        
        // Parse resolution
        if let Some(x_res_str) = exif_data.get("XResolution") {
            if let Ok(x_res) = x_res_str.parse::<f64>() {
                scientific.resolution_dpi = Some(x_res);
            }
        }
        
        // Parse custom scientific fields from EXIF comments or user fields
        for (key, value) in exif_data {
            if key.starts_with("UserComment") || key.starts_with("ImageDescription") {
                // Try to parse structured scientific metadata from comments
                if let Ok(parsed_fields) = self.parse_scientific_comment(&value) {
                    for (field_name, field_value) in parsed_fields {
                        scientific.custom_fields.insert(field_name, field_value);
                    }
                }
            }
        }
        
        Ok(scientific)
    }

    /// Parse scientific metadata from EXIF comments
    fn parse_scientific_comment(&self, comment: &str) -> Result<HashMap<String, String>, ProcessingError> {
        let mut fields = HashMap::new();
        
        // Simple key=value parsing
        for line in comment.lines() {
            if let Some((key, value)) = line.split_once('=') {
                fields.insert(key.trim().to_string(), value.trim().to_string());
            }
        }
        
        Ok(fields)
    }
}

/// Metadata validator for ensuring data integrity
pub struct MetadataValidator;

impl MetadataValidator {
    /// Validate enhanced metadata
    pub fn validate_metadata(metadata: &EnhancedImageMetadata) -> Result<(), ProcessingError> {
        // Validate basic metadata
        Self::validate_basic_metadata(&metadata.basic)?;
        
        // Validate scientific metadata
        Self::validate_scientific_metadata(&metadata.scientific)?;
        
        // Validate quality metrics
        Self::validate_quality_metrics(&metadata.quality_metrics)?;
        
        Ok(())
    }

    fn validate_basic_metadata(metadata: &ImageMetadata) -> Result<(), ProcessingError> {
        if metadata.width == 0 || metadata.height == 0 {
            return Err(ProcessingError::InvalidParameters("Invalid image dimensions".to_string()));
        }
        
        if metadata.channels == 0 || metadata.channels > 4 {
            return Err(ProcessingError::InvalidParameters("Invalid channel count".to_string()));
        }
        
        if metadata.bit_depth != 8 && metadata.bit_depth != 16 && metadata.bit_depth != 32 {
            return Err(ProcessingError::InvalidParameters("Invalid bit depth".to_string()));
        }
        
        Ok(())
    }

    fn validate_scientific_metadata(metadata: &ScientificMetadata) -> Result<(), ProcessingError> {
        // Validate magnification
        if let Some(mag) = metadata.magnification {
            if mag <= 0.0 || mag > 100000.0 {
                return Err(ProcessingError::InvalidParameters("Invalid magnification value".to_string()));
            }
        }
        
        // Validate pixel size
        if let Some(pixel_size) = metadata.pixel_size_um {
            if pixel_size <= 0.0 || pixel_size > 1000.0 {
                return Err(ProcessingError::InvalidParameters("Invalid pixel size".to_string()));
            }
        }
        
        // Validate temperature
        if let Some(temp) = metadata.temperature_c {
            if temp < -273.15 || temp > 1000.0 {
                return Err(ProcessingError::InvalidParameters("Invalid temperature".to_string()));
            }
        }
        
        // Validate pH level
        if let Some(ph) = metadata.ph_level {
            if ph < 0.0 || ph > 14.0 {
                return Err(ProcessingError::InvalidParameters("Invalid pH level".to_string()));
            }
        }
        
        Ok(())
    }

    fn validate_quality_metrics(metrics: &QualityMetrics) -> Result<(), ProcessingError> {
        let validate_range = |value: Option<f64>, name: &str| -> Result<(), ProcessingError> {
            if let Some(v) = value {
                if v < 0.0 || v > 1.0 {
                    return Err(ProcessingError::InvalidParameters(
                        format!("Invalid {} value: must be between 0.0 and 1.0", name)
                    ));
                }
            }
            Ok(())
        };
        
        validate_range(metrics.brightness_level, "brightness")?;
        validate_range(metrics.saturation_level, "saturation")?;
        validate_range(metrics.blur_detection, "blur detection")?;
        validate_range(metrics.artifact_score, "artifact score")?;
        validate_range(metrics.overall_quality, "overall quality")?;
        
        Ok(())
    }
}
