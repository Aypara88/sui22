//! Blockchain integration module for Sui network

pub mod client;
pub mod transactions;
pub mod events;
pub mod types;

use crate::{ProcessingParams, ProcessingResult, ImageMetadata, error::ProcessingError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Blockchain configuration
#[derive(Debug, Clone)]
pub struct BlockchainConfig {
    pub sui_rpc_url: String,
    pub package_id: String,
    pub processor_cap_id: String,
    pub private_key: String,
    pub gas_budget: u64,
}

/// Job status on blockchain
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JobStatus {
    Pending = 0,
    Processing = 1,
    Completed = 2,
    Failed = 3,
}

/// Blockchain job representation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockchainJob {
    pub job_id: String,
    pub owner: String,
    pub image_data: Vec<u8>,
    pub metadata: ImageMetadata,
    pub processing_params: ProcessingParams,
    pub status: JobStatus,
    pub created_at: u64,
    pub completed_at: Option<u64>,
}

/// Main blockchain integration interface
pub struct SuiIntegration {
    config: BlockchainConfig,
    client: client::SuiClient,
}

impl SuiIntegration {
    pub async fn new(config: BlockchainConfig) -> Result<Self, ProcessingError> {
        let client = client::SuiClient::new(&config).await?;
        
        Ok(Self {
            config,
            client,
        })
    }

    /// Fetch pending jobs from the blockchain
    pub async fn fetch_pending_jobs(&self) -> Result<Vec<BlockchainJob>, ProcessingError> {
        self.client.get_pending_jobs(&self.config.package_id).await
    }

    /// Submit processing result to blockchain
    pub async fn submit_processing_result(
        &self,
        job_id: &str,
        result: &ProcessingResult,
    ) -> Result<String, ProcessingError> {
        self.client.submit_result(
            job_id,
            result,
            &self.config.processor_cap_id,
            &self.config.package_id,
            self.config.gas_budget,
        ).await
    }

    /// Listen for new job events
    pub async fn listen_for_jobs<F>(&self, callback: F) -> Result<(), ProcessingError>
    where
        F: Fn(BlockchainJob) + Send + Sync + 'static,
    {
        self.client.listen_for_job_events(&self.config.package_id, callback).await
    }

    /// Get job details by ID
    pub async fn get_job_details(&self, job_id: &str) -> Result<Option<BlockchainJob>, ProcessingError> {
        self.client.get_job_by_id(job_id).await
    }

    /// Update job status
    pub async fn update_job_status(
        &self,
        job_id: &str,
        status: JobStatus,
    ) -> Result<String, ProcessingError> {
        self.client.update_job_status(
            job_id,
            status,
            &self.config.processor_cap_id,
            &self.config.package_id,
            self.config.gas_budget,
        ).await
    }
}
