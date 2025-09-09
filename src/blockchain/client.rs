//! Sui blockchain client implementation

use crate::{ProcessingResult, error::ProcessingError};
use super::{BlockchainConfig, BlockchainJob, JobStatus};
use serde_json::{json, Value};
use std::collections::HashMap;
use tokio::time::{sleep, Duration};

/// Sui RPC client for blockchain interactions
pub struct SuiClient {
    rpc_url: String,
    private_key: String,
    http_client: reqwest::Client,
}

impl SuiClient {
    pub async fn new(config: &BlockchainConfig) -> Result<Self, ProcessingError> {
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| ProcessingError::BlockchainError(format!("Failed to create HTTP client: {}", e)))?;

        Ok(Self {
            rpc_url: config.sui_rpc_url.clone(),
            private_key: config.private_key.clone(),
            http_client,
        })
    }

    /// Get pending jobs from the blockchain
    pub async fn get_pending_jobs(&self, package_id: &str) -> Result<Vec<BlockchainJob>, ProcessingError> {
        let query = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "suix_queryEvents",
            "params": {
                "query": {
                    "MoveEventType": format!("{}::scientific_processor::JobCreated", package_id)
                },
                "cursor": null,
                "limit": 50,
                "descending_order": false
            }
        });

        let response = self.send_rpc_request(query).await?;
        let events = self.parse_job_events(response)?;
        
        // Filter for pending jobs and fetch full details
        let mut pending_jobs = Vec::new();
        for event in events {
            if let Some(job_id) = event.get("job_id").and_then(|v| v.as_str()) {
                if let Some(job) = self.get_job_by_id(job_id).await? {
                    if matches!(job.status, JobStatus::Pending) {
                        pending_jobs.push(job);
                    }
                }
            }
        }

        Ok(pending_jobs)
    }

    /// Get job details by ID
    pub async fn get_job_by_id(&self, job_id: &str) -> Result<Option<BlockchainJob>, ProcessingError> {
        let query = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "sui_getObject",
            "params": [
                job_id,
                {
                    "showType": true,
                    "showOwner": true,
                    "showPreviousTransaction": true,
                    "showDisplay": false,
                    "showContent": true,
                    "showBcs": false,
                    "showStorageRebate": false
                }
            ]
        });

        let response = self.send_rpc_request(query).await?;
        self.parse_job_object(response)
    }

    /// Submit processing result to blockchain
    pub async fn submit_result(
        &self,
        job_id: &str,
        result: &ProcessingResult,
        processor_cap_id: &str,
        package_id: &str,
        gas_budget: u64,
    ) -> Result<String, ProcessingError> {
        // Serialize result data
        let output_data_base64 = base64::encode(&result.output_data);
        let metrics_vec: Vec<u64> = result.metrics.values().map(|&v| v as u64).collect();
        
        let move_call = json!({
            "packageObjectId": package_id,
            "module": "scientific_processor",
            "function": "process_image",
            "typeArguments": [],
            "arguments": [
                job_id,
                processor_cap_id,
                "0x0", // Registry object ID - would be dynamic in real implementation
                output_data_base64,
                metrics_vec,
                result.processing_time_ms,
                result.success,
                result.error_message.as_ref().unwrap_or(&String::new()),
                "0x6" // Clock object ID
            ]
        });

        let tx_data = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "sui_executeTransactionBlock",
            "params": [
                {
                    "txBytes": self.build_transaction_bytes(move_call, gas_budget).await?,
                    "signatures": [self.sign_transaction("dummy_tx_bytes").await?]
                },
                {
                    "showInput": true,
                    "showRawInput": false,
                    "showEffects": true,
                    "showEvents": true,
                    "showObjectChanges": false,
                    "showBalanceChanges": false
                },
                "WaitForLocalExecution"
            ]
        });

        let response = self.send_rpc_request(tx_data).await?;
        self.extract_transaction_digest(response)
    }

    /// Update job status on blockchain
    pub async fn update_job_status(
        &self,
        job_id: &str,
        status: JobStatus,
        processor_cap_id: &str,
        package_id: &str,
        gas_budget: u64,
    ) -> Result<String, ProcessingError> {
        // This would be a custom function to update status
        // For now, we'll use the process_image function with empty result
        let empty_result = ProcessingResult {
            success: matches!(status, JobStatus::Completed),
            output_data: Vec::new(),
            metrics: HashMap::new(),
            processing_time_ms: 0,
            error_message: if matches!(status, JobStatus::Failed) {
                Some("Status update".to_string())
            } else {
                None
            },
        };

        self.submit_result(job_id, &empty_result, processor_cap_id, package_id, gas_budget).await
    }

    /// Listen for job creation events
    pub async fn listen_for_job_events<F>(
        &self,
        package_id: &str,
        callback: F,
    ) -> Result<(), ProcessingError>
    where
        F: Fn(BlockchainJob) + Send + Sync + 'static,
    {
        let mut last_cursor: Option<String> = None;
        
        loop {
            let query = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "suix_queryEvents",
                "params": {
                    "query": {
                        "MoveEventType": format!("{}::scientific_processor::JobCreated", package_id)
                    },
                    "cursor": last_cursor,
                    "limit": 10,
                    "descending_order": false
                }
            });

            match self.send_rpc_request(query).await {
                Ok(response) => {
                    let events = self.parse_job_events(response)?;
                    
                    for event in events {
                        if let Some(job_id) = event.get("job_id").and_then(|v| v.as_str()) {
                            if let Ok(Some(job)) = self.get_job_by_id(job_id).await {
                                callback(job);
                            }
                        }
                        
                        // Update cursor
                        if let Some(cursor) = event.get("cursor").and_then(|v| v.as_str()) {
                            last_cursor = Some(cursor.to_string());
                        }
                    }
                }
                Err(e) => {
                    log::error!("Error listening for events: {}", e);
                }
            }

            // Poll every 5 seconds
            sleep(Duration::from_secs(5)).await;
        }
    }

    /// Send RPC request to Sui network
    async fn send_rpc_request(&self, request: Value) -> Result<Value, ProcessingError> {
        let response = self.http_client
            .post(&self.rpc_url)
            .json(&request)
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("RPC request failed: {}", e)))?;

        if !response.status().is_success() {
            return Err(ProcessingError::BlockchainError(
                format!("RPC request failed with status: {}", response.status())
            ));
        }

        let json_response: Value = response.json().await
            .map_err(|e| ProcessingError::BlockchainError(format!("Failed to parse JSON response: {}", e)))?;

        if let Some(error) = json_response.get("error") {
            return Err(ProcessingError::BlockchainError(
                format!("RPC error: {}", error)
            ));
        }

        json_response.get("result")
            .cloned()
            .ok_or_else(|| ProcessingError::BlockchainError("No result in RPC response".to_string()))
    }

    /// Parse job events from RPC response
    fn parse_job_events(&self, response: Value) -> Result<Vec<HashMap<String, Value>>, ProcessingError> {
        let events = response.get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| ProcessingError::BlockchainError("Invalid events response format".to_string()))?;

        let mut parsed_events = Vec::new();
        for event in events {
            if let Some(parsed_data) = event.get("parsedJson") {
                let mut event_data = HashMap::new();
                
                if let Some(job_id) = parsed_data.get("job_id") {
                    event_data.insert("job_id".to_string(), job_id.clone());
                }
                if let Some(owner) = parsed_data.get("owner") {
                    event_data.insert("owner".to_string(), owner.clone());
                }
                if let Some(processing_type) = parsed_data.get("processing_type") {
                    event_data.insert("processing_type".to_string(), processing_type.clone());
                }
                if let Some(timestamp) = parsed_data.get("timestamp") {
                    event_data.insert("timestamp".to_string(), timestamp.clone());
                }
                
                parsed_events.push(event_data);
            }
        }

        Ok(parsed_events)
    }

    /// Parse job object from RPC response
    fn parse_job_object(&self, response: Value) -> Result<Option<BlockchainJob>, ProcessingError> {
        let data = response.get("data");
        if data.is_none() {
            return Ok(None);
        }

        let content = data
            .and_then(|d| d.get("content"))
            .and_then(|c| c.get("fields"))
            .ok_or_else(|| ProcessingError::BlockchainError("Invalid job object format".to_string()))?;

        // Extract job fields
        let job_id = content.get("id")
            .and_then(|id| id.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        let owner = content.get("owner")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        let image_data = content.get("image_data")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_u64().map(|n| n as u8)).collect())
            .unwrap_or_default();

        let status_num = content.get("status")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u8;

        let status = match status_num {
            0 => JobStatus::Pending,
            1 => JobStatus::Processing,
            2 => JobStatus::Completed,
            3 => JobStatus::Failed,
            _ => JobStatus::Pending,
        };

        let created_at = content.get("created_at")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        let completed_at = content.get("completed_at")
            .and_then(|v| v.get("vec"))
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_u64());

        // Parse metadata (simplified)
        let metadata = crate::ImageMetadata {
            width: 0,
            height: 0,
            channels: 3,
            bit_depth: 8,
            format: "PNG".to_string(),
            file_size: image_data.len() as u64,
            checksum: Vec::new(),
        };

        // Parse processing params (simplified)
        let processing_params = crate::ProcessingParams {
            processing_type: crate::ProcessingType::HistogramAnalysis,
            threshold: 0.5,
            kernel_size: 3,
            iterations: 1,
            custom_params: HashMap::new(),
        };

        Ok(Some(BlockchainJob {
            job_id,
            owner,
            image_data,
            metadata,
            processing_params,
            status,
            created_at,
            completed_at,
        }))
    }

    /// Build transaction bytes (simplified implementation)
    async fn build_transaction_bytes(&self, _move_call: Value, _gas_budget: u64) -> Result<String, ProcessingError> {
        // In a real implementation, this would build proper transaction bytes
        // For now, return a placeholder
        Ok("dummy_transaction_bytes".to_string())
    }

    /// Sign transaction (simplified implementation)
    async fn sign_transaction(&self, _tx_bytes: &str) -> Result<String, ProcessingError> {
        // In a real implementation, this would sign the transaction with the private key
        // For now, return a placeholder signature
        Ok("dummy_signature".to_string())
    }

    /// Extract transaction digest from response
    fn extract_transaction_digest(&self, response: Value) -> Result<String, ProcessingError> {
        response.get("digest")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| ProcessingError::BlockchainError("No transaction digest in response".to_string()))
    }
}
