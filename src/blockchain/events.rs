//! Event handling and monitoring for blockchain integration

use crate::error::ProcessingError;
use super::{BlockchainJob, JobStatus};
use serde_json::{json, Value};
use std::collections::HashMap;
use tokio::sync::mpsc;
use tokio::time::{sleep, Duration, Instant};

/// Event types from the blockchain
#[derive(Debug, Clone)]
pub enum BlockchainEvent {
    JobCreated {
        job_id: String,
        owner: String,
        processing_type: u8,
        timestamp: u64,
    },
    JobCompleted {
        job_id: String,
        success: bool,
        processing_time_ms: u64,
        timestamp: u64,
    },
    ProcessorRegistered {
        processor: String,
        timestamp: u64,
    },
    ImageStored {
        storage_id: String,
        processing_type: u8,
        timestamp: u64,
    },
}

/// Event listener for monitoring blockchain events
pub struct EventListener {
    rpc_url: String,
    package_id: String,
    http_client: reqwest::Client,
    event_sender: mpsc::UnboundedSender<BlockchainEvent>,
    last_cursors: HashMap<String, String>,
}

impl EventListener {
    pub fn new(
        rpc_url: String,
        package_id: String,
    ) -> (Self, mpsc::UnboundedReceiver<BlockchainEvent>) {
        let (event_sender, event_receiver) = mpsc::unbounded_channel();
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client");

        let listener = Self {
            rpc_url,
            package_id,
            http_client,
            event_sender,
            last_cursors: HashMap::new(),
        };

        (listener, event_receiver)
    }

    /// Start listening for all events
    pub async fn start_listening(&mut self) -> Result<(), ProcessingError> {
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        
        loop {
            interval.tick().await;
            
            // Listen for different event types
            if let Err(e) = self.listen_for_job_created_events().await {
                log::error!("Error listening for JobCreated events: {}", e);
            }
            
            if let Err(e) = self.listen_for_job_completed_events().await {
                log::error!("Error listening for JobCompleted events: {}", e);
            }
            
            if let Err(e) = self.listen_for_processor_registered_events().await {
                log::error!("Error listening for ProcessorRegistered events: {}", e);
            }
            
            if let Err(e) = self.listen_for_image_stored_events().await {
                log::error!("Error listening for ImageStored events: {}", e);
            }
        }
    }

    /// Listen for job creation events
    async fn listen_for_job_created_events(&mut self) -> Result<(), ProcessingError> {
        let event_type = format!("{}::scientific_processor::JobCreated", self.package_id);
        let events = self.query_events(&event_type).await?;
        
        for event in events {
            if let Some(parsed) = event.get("parsedJson") {
                if let (Some(job_id), Some(owner), Some(processing_type), Some(timestamp)) = (
                    parsed.get("job_id").and_then(|v| v.as_str()),
                    parsed.get("owner").and_then(|v| v.as_str()),
                    parsed.get("processing_type").and_then(|v| v.as_u64()),
                    parsed.get("timestamp").and_then(|v| v.as_u64()),
                ) {
                    let blockchain_event = BlockchainEvent::JobCreated {
                        job_id: job_id.to_string(),
                        owner: owner.to_string(),
                        processing_type: processing_type as u8,
                        timestamp,
                    };
                    
                    if let Err(e) = self.event_sender.send(blockchain_event) {
                        log::error!("Failed to send JobCreated event: {}", e);
                    }
                }
            }
        }
        
        Ok(())
    }

    /// Listen for job completion events
    async fn listen_for_job_completed_events(&mut self) -> Result<(), ProcessingError> {
        let event_type = format!("{}::scientific_processor::JobCompleted", self.package_id);
        let events = self.query_events(&event_type).await?;
        
        for event in events {
            if let Some(parsed) = event.get("parsedJson") {
                if let (Some(job_id), Some(success), Some(processing_time), Some(timestamp)) = (
                    parsed.get("job_id").and_then(|v| v.as_str()),
                    parsed.get("success").and_then(|v| v.as_bool()),
                    parsed.get("processing_time_ms").and_then(|v| v.as_u64()),
                    parsed.get("timestamp").and_then(|v| v.as_u64()),
                ) {
                    let blockchain_event = BlockchainEvent::JobCompleted {
                        job_id: job_id.to_string(),
                        success,
                        processing_time_ms: processing_time,
                        timestamp,
                    };
                    
                    if let Err(e) = self.event_sender.send(blockchain_event) {
                        log::error!("Failed to send JobCompleted event: {}", e);
                    }
                }
            }
        }
        
        Ok(())
    }

    /// Listen for processor registration events
    async fn listen_for_processor_registered_events(&mut self) -> Result<(), ProcessingError> {
        let event_type = format!("{}::scientific_processor::ProcessorRegistered", self.package_id);
        let events = self.query_events(&event_type).await?;
        
        for event in events {
            if let Some(parsed) = event.get("parsedJson") {
                if let (Some(processor), Some(timestamp)) = (
                    parsed.get("processor").and_then(|v| v.as_str()),
                    parsed.get("timestamp").and_then(|v| v.as_u64()),
                ) {
                    let blockchain_event = BlockchainEvent::ProcessorRegistered {
                        processor: processor.to_string(),
                        timestamp,
                    };
                    
                    if let Err(e) = self.event_sender.send(blockchain_event) {
                        log::error!("Failed to send ProcessorRegistered event: {}", e);
                    }
                }
            }
        }
        
        Ok(())
    }

    /// Listen for image storage events
    async fn listen_for_image_stored_events(&mut self) -> Result<(), ProcessingError> {
        let event_type = format!("{}::image_storage::ImageStored", self.package_id);
        let events = self.query_events(&event_type).await?;
        
        for event in events {
            if let Some(parsed) = event.get("parsedJson") {
                if let (Some(storage_id), Some(processing_type), Some(timestamp)) = (
                    parsed.get("storage_id").and_then(|v| v.as_str()),
                    parsed.get("processing_type").and_then(|v| v.as_u64()),
                    parsed.get("timestamp").and_then(|v| v.as_u64()),
                ) {
                    let blockchain_event = BlockchainEvent::ImageStored {
                        storage_id: storage_id.to_string(),
                        processing_type: processing_type as u8,
                        timestamp,
                    };
                    
                    if let Err(e) = self.event_sender.send(blockchain_event) {
                        log::error!("Failed to send ImageStored event: {}", e);
                    }
                }
            }
        }
        
        Ok(())
    }

    /// Query events from the blockchain
    async fn query_events(&mut self, event_type: &str) -> Result<Vec<Value>, ProcessingError> {
        let cursor = self.last_cursors.get(event_type).cloned();
        
        let query = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "suix_queryEvents",
            "params": {
                "query": {
                    "MoveEventType": event_type
                },
                "cursor": cursor,
                "limit": 50,
                "descending_order": false
            }
        });

        let response = self.send_rpc_request(query).await?;
        
        let events = response.get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| ProcessingError::BlockchainError("Invalid events response".to_string()))?;

        // Update cursor for next query
        if let Some(last_event) = events.last() {
            if let Some(cursor) = last_event.get("id").and_then(|id| id.get("txDigest")).and_then(|v| v.as_str()) {
                self.last_cursors.insert(event_type.to_string(), cursor.to_string());
            }
        }

        Ok(events.clone())
    }

    /// Send RPC request to Sui network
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
}

/// Event processor for handling blockchain events
pub struct EventProcessor {
    event_receiver: mpsc::UnboundedReceiver<BlockchainEvent>,
}

impl EventProcessor {
    pub fn new(event_receiver: mpsc::UnboundedReceiver<BlockchainEvent>) -> Self {
        Self { event_receiver }
    }

    /// Process events with custom handlers
    pub async fn process_events<F>(&mut self, mut handler: F) -> Result<(), ProcessingError>
    where
        F: FnMut(BlockchainEvent) -> Result<(), ProcessingError>,
    {
        while let Some(event) = self.event_receiver.recv().await {
            if let Err(e) = handler(event) {
                log::error!("Error processing event: {}", e);
            }
        }
        
        Ok(())
    }

    /// Process events with separate handlers for each event type
    pub async fn process_events_with_handlers<F1, F2, F3, F4>(
        &mut self,
        mut job_created_handler: F1,
        mut job_completed_handler: F2,
        mut processor_registered_handler: F3,
        mut image_stored_handler: F4,
    ) -> Result<(), ProcessingError>
    where
        F1: FnMut(String, String, u8, u64) -> Result<(), ProcessingError>,
        F2: FnMut(String, bool, u64, u64) -> Result<(), ProcessingError>,
        F3: FnMut(String, u64) -> Result<(), ProcessingError>,
        F4: FnMut(String, u8, u64) -> Result<(), ProcessingError>,
    {
        while let Some(event) = self.event_receiver.recv().await {
            match event {
                BlockchainEvent::JobCreated { job_id, owner, processing_type, timestamp } => {
                    if let Err(e) = job_created_handler(job_id, owner, processing_type, timestamp) {
                        log::error!("Error handling JobCreated event: {}", e);
                    }
                }
                BlockchainEvent::JobCompleted { job_id, success, processing_time_ms, timestamp } => {
                    if let Err(e) = job_completed_handler(job_id, success, processing_time_ms, timestamp) {
                        log::error!("Error handling JobCompleted event: {}", e);
                    }
                }
                BlockchainEvent::ProcessorRegistered { processor, timestamp } => {
                    if let Err(e) = processor_registered_handler(processor, timestamp) {
                        log::error!("Error handling ProcessorRegistered event: {}", e);
                    }
                }
                BlockchainEvent::ImageStored { storage_id, processing_type, timestamp } => {
                    if let Err(e) = image_stored_handler(storage_id, processing_type, timestamp) {
                        log::error!("Error handling ImageStored event: {}", e);
                    }
                }
            }
        }
        
        Ok(())
    }
}
