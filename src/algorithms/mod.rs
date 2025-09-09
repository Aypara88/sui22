//! Image processing algorithms module

pub mod histogram;
pub mod edges;
pub mod noise;
pub mod segmentation;
pub mod features;

use crate::ProcessingParams;
use image::DynamicImage;
use std::collections::HashMap;
use crate::error::ProcessingError;

/// Common trait for all processing algorithms
pub trait ImageAlgorithm {
    async fn process(
        image: &DynamicImage,
        params: &ProcessingParams,
    ) -> Result<(Vec<u8>, HashMap<String, f64>), ProcessingError>;
}
