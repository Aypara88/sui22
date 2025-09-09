//! Transaction building and management utilities

use crate::error::ProcessingError;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Transaction builder for Sui Move calls
pub struct TransactionBuilder {
    package_id: String,
    gas_budget: u64,
}

impl TransactionBuilder {
    pub fn new(package_id: String, gas_budget: u64) -> Self {
        Self {
            package_id,
            gas_budget,
        }
    }

    /// Build a transaction to submit an image processing job
    pub fn build_submit_job_transaction(
        &self,
        image_data: &[u8],
        width: u32,
        height: u32,
        channels: u8,
        bit_depth: u8,
        format: &str,
        processing_type: u8,
        threshold: f64,
        kernel_size: u8,
        iterations: u32,
        custom_params: &[u8],
    ) -> Result<Value, ProcessingError> {
        let image_data_vec: Vec<u64> = image_data.iter().map(|&b| b as u64).collect();
        let custom_params_vec: Vec<u64> = custom_params.iter().map(|&b| b as u64).collect();
        
        let move_call = json!({
            "packageObjectId": self.package_id,
            "module": "scientific_processor",
            "function": "submit_image_processing",
            "typeArguments": [],
            "arguments": [
                image_data_vec,
                width,
                height,
                channels,
                bit_depth,
                format,
                processing_type,
                (threshold * 1000.0) as u64, // Convert to integer
                kernel_size,
                iterations,
                custom_params_vec,
                "0x6" // Clock object ID
            ]
        });

        Ok(json!({
            "kind": "moveCall",
            "data": move_call
        }))
    }

    /// Build a transaction to process an image
    pub fn build_process_image_transaction(
        &self,
        job_id: &str,
        processor_cap_id: &str,
        registry_id: &str,
        output_data: &[u8],
        metrics: &HashMap<String, f64>,
        processing_time_ms: u64,
        success: bool,
        error_message: &str,
    ) -> Result<Value, ProcessingError> {
        let output_data_vec: Vec<u64> = output_data.iter().map(|&b| b as u64).collect();
        let metrics_vec: Vec<u64> = metrics.values().map(|&v| v as u64).collect();
        
        let move_call = json!({
            "packageObjectId": self.package_id,
            "module": "scientific_processor",
            "function": "process_image",
            "typeArguments": [],
            "arguments": [
                job_id,
                processor_cap_id,
                registry_id,
                output_data_vec,
                metrics_vec,
                processing_time_ms,
                success,
                error_message,
                "0x6" // Clock object ID
            ]
        });

        Ok(json!({
            "kind": "moveCall",
            "data": move_call
        }))
    }

    /// Build a transaction to register a processor
    pub fn build_register_processor_transaction(
        &self,
        registry_id: &str,
    ) -> Result<Value, ProcessingError> {
        let move_call = json!({
            "packageObjectId": self.package_id,
            "module": "scientific_processor",
            "function": "register_processor",
            "typeArguments": [],
            "arguments": [
                registry_id
            ]
        });

        Ok(json!({
            "kind": "moveCall",
            "data": move_call
        }))
    }

    /// Build a transaction to create image storage
    pub fn build_create_storage_transaction(
        &self,
        original_hash: &[u8],
    ) -> Result<Value, ProcessingError> {
        let hash_vec: Vec<u64> = original_hash.iter().map(|&b| b as u64).collect();
        
        let move_call = json!({
            "packageObjectId": self.package_id,
            "module": "image_storage",
            "function": "create_image_storage",
            "typeArguments": [],
            "arguments": [
                hash_vec
            ]
        });

        Ok(json!({
            "kind": "moveCall",
            "data": move_call
        }))
    }

    /// Build a transaction to store processed image
    pub fn build_store_processed_image_transaction(
        &self,
        storage_id: &str,
        processing_type: u8,
        result_data: &[u8],
        metadata: &str,
        timestamp: u64,
        quality_score: u64,
    ) -> Result<Value, ProcessingError> {
        let result_data_vec: Vec<u64> = result_data.iter().map(|&b| b as u64).collect();
        
        let move_call = json!({
            "packageObjectId": self.package_id,
            "module": "image_storage",
            "function": "store_processed_image",
            "typeArguments": [],
            "arguments": [
                storage_id,
                processing_type,
                result_data_vec,
                metadata,
                timestamp,
                quality_score
            ]
        });

        Ok(json!({
            "kind": "moveCall",
            "data": move_call
        }))
    }
}

/// Transaction execution utilities
pub struct TransactionExecutor {
    rpc_url: String,
    private_key: String,
    http_client: reqwest::Client,
}

impl TransactionExecutor {
    pub fn new(rpc_url: String, private_key: String) -> Self {
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            rpc_url,
            private_key,
            http_client,
        }
    }

    /// Execute a transaction on the Sui network
    pub async fn execute_transaction(
        &self,
        transaction: Value,
        gas_budget: u64,
    ) -> Result<String, ProcessingError> {
        // Build transaction block
        let tx_block = json!({
            "version": 1,
            "sender": self.get_sender_address()?,
            "gasData": {
                "payment": [],
                "owner": self.get_sender_address()?,
                "price": 1000,
                "budget": gas_budget
            },
            "expiration": "None",
            "kind": {
                "ProgrammableTransaction": {
                    "inputs": [],
                    "commands": [transaction]
                }
            }
        });

        // Serialize and sign transaction
        let tx_bytes = self.serialize_transaction(&tx_block).await?;
        let signature = self.sign_transaction_bytes(&tx_bytes).await?;

        // Submit transaction
        let request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "sui_executeTransactionBlock",
            "params": [
                {
                    "txBytes": tx_bytes,
                    "signatures": [signature]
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

        let response = self.send_rpc_request(request).await?;
        self.extract_transaction_digest(response)
    }

    /// Get sender address from private key
    fn get_sender_address(&self) -> Result<String, ProcessingError> {
        // In a real implementation, derive address from private key
        Ok("0x1234567890abcdef1234567890abcdef12345678".to_string())
    }

    /// Serialize transaction to bytes
    async fn serialize_transaction(&self, _tx_block: &Value) -> Result<String, ProcessingError> {
        // In a real implementation, serialize the transaction properly
        Ok("serialized_transaction_bytes".to_string())
    }

    /// Sign transaction bytes
    async fn sign_transaction_bytes(&self, _tx_bytes: &str) -> Result<String, ProcessingError> {
        // In a real implementation, sign with the private key
        Ok("transaction_signature".to_string())
    }

    /// Send RPC request
    async fn send_rpc_request(&self, request: Value) -> Result<Value, ProcessingError> {
        let response = self.http_client
            .post(&self.rpc_url)
            .json(&request)
            .send()
            .await
            .map_err(|e| ProcessingError::BlockchainError(format!("RPC request failed: {}", e)))?;

        let json_response: Value = response.json().await
            .map_err(|e| ProcessingError::BlockchainError(format!("Failed to parse JSON: {}", e)))?;

        if let Some(error) = json_response.get("error") {
            return Err(ProcessingError::BlockchainError(format!("RPC error: {}", error)));
        }

        json_response.get("result")
            .cloned()
            .ok_or_else(|| ProcessingError::BlockchainError("No result in response".to_string()))
    }

    /// Extract transaction digest
    fn extract_transaction_digest(&self, response: Value) -> Result<String, ProcessingError> {
        response.get("digest")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| ProcessingError::BlockchainError("No digest in response".to_string()))
    }
}
