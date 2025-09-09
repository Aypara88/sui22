//! Processing pipeline and workflow management

pub mod workflow;
pub mod scheduler;
pub mod queue;
pub mod executor;
pub mod monitor;

use crate::{ProcessingParams, ProcessingResult, ImageProcessor, error::ProcessingError};
use crate::blockchain::{SuiIntegration, BlockchainJob, JobStatus};
use crate::storage::{StorageManager, EnhancedImageMetadata, ProcessingRecord};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

/// Pipeline configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineConfig {
    pub max_concurrent_jobs: usize,
    pub job_timeout_seconds: u64,
    pub retry_attempts: u32,
    pub retry_delay_seconds: u64,
    pub batch_size: usize,
    pub enable_monitoring: bool,
    pub enable_quality_control: bool,
    pub quality_threshold: f64,
}

/// Workflow definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub steps: Vec<WorkflowStep>,
    pub parallel_execution: bool,
    pub error_handling: ErrorHandlingStrategy,
}

/// Individual workflow step
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub id: String,
    pub name: String,
    pub step_type: StepType,
    pub parameters: HashMap<String, serde_json::Value>,
    pub dependencies: Vec<String>,
    pub timeout_seconds: Option<u64>,
    pub retry_on_failure: bool,
}

/// Types of workflow steps
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StepType {
    ImageProcessing { processing_type: String },
    QualityCheck { min_quality: f64 },
    MetadataExtraction,
    StorageOperation { operation: String },
    BlockchainUpdate { update_type: String },
    CustomScript { script_path: String },
}

/// Error handling strategies
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ErrorHandlingStrategy {
    StopOnError,
    ContinueOnError,
    RetryWithBackoff { max_retries: u32, backoff_multiplier: f64 },
    SkipFailedSteps,
}

/// Job execution context
#[derive(Debug, Clone)]
pub struct ExecutionContext {
    pub job_id: String,
    pub workflow_id: String,
    pub step_id: String,
    pub attempt: u32,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub metadata: HashMap<String, serde_json::Value>,
}

/// Processing pipeline manager
pub struct PipelineManager {
    config: PipelineConfig,
    image_processor: Arc<ImageProcessor>,
    blockchain_integration: Arc<SuiIntegration>,
    storage_manager: Arc<Mutex<StorageManager>>,
    job_queue: Arc<Mutex<queue::JobQueue>>,
    workflow_executor: Arc<executor::WorkflowExecutor>,
    performance_monitor: Arc<RwLock<monitor::PerformanceMonitor>>,
    active_jobs: Arc<RwLock<HashMap<String, ExecutionContext>>>,
}

impl PipelineManager {
    pub async fn new(
        config: PipelineConfig,
        image_processor: ImageProcessor,
        blockchain_integration: SuiIntegration,
        storage_manager: StorageManager,
    ) -> Result<Self, ProcessingError> {
        let job_queue = Arc::new(Mutex::new(queue::JobQueue::new(config.batch_size)));
        let workflow_executor = Arc::new(executor::WorkflowExecutor::new(config.clone()));
        let performance_monitor = Arc::new(RwLock::new(monitor::PerformanceMonitor::new()));

        Ok(Self {
            config,
            image_processor: Arc::new(image_processor),
            blockchain_integration: Arc::new(blockchain_integration),
            storage_manager: Arc::new(Mutex::new(storage_manager)),
            job_queue,
            workflow_executor,
            performance_monitor,
            active_jobs: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    /// Start the processing pipeline
    pub async fn start(&self) -> Result<(), ProcessingError> {
        log::info!("Starting processing pipeline...");

        // Start job monitoring
        let blockchain_clone = Arc::clone(&self.blockchain_integration);
        let queue_clone = Arc::clone(&self.job_queue);
        
        tokio::spawn(async move {
            if let Err(e) = Self::monitor_blockchain_jobs(blockchain_clone, queue_clone).await {
                log::error!("Blockchain monitoring error: {}", e);
            }
        });

        // Start job processing workers
        for worker_id in 0..self.config.max_concurrent_jobs {
            let pipeline_clone = self.clone_for_worker();
            
            tokio::spawn(async move {
                if let Err(e) = Self::process_jobs_worker(worker_id, pipeline_clone).await {
                    log::error!("Worker {} error: {}", worker_id, e);
                }
            });
        }

        // Start performance monitoring if enabled
        if self.config.enable_monitoring {
            let monitor_clone = Arc::clone(&self.performance_monitor);
            
            tokio::spawn(async move {
                if let Err(e) = Self::performance_monitoring_loop(monitor_clone).await {
                    log::error!("Performance monitoring error: {}", e);
                }
            });
        }

        log::info!("Processing pipeline started successfully");
        Ok(())
    }

    /// Process a single job through the workflow
    pub async fn process_job(&self, job: BlockchainJob, workflow: Workflow) -> Result<ProcessingResult, ProcessingError> {
        let execution_context = ExecutionContext {
            job_id: job.job_id.clone(),
            workflow_id: workflow.id.clone(),
            step_id: String::new(),
            attempt: 1,
            started_at: chrono::Utc::now(),
            metadata: HashMap::new(),
        };

        // Add to active jobs
        {
            let mut active_jobs = self.active_jobs.write().await;
            active_jobs.insert(job.job_id.clone(), execution_context.clone());
        }

        // Update job status to processing
        if let Err(e) = self.blockchain_integration.update_job_status(&job.job_id, JobStatus::Processing).await {
            log::warn!("Failed to update job status to processing: {}", e);
        }

        // Execute workflow
        let result = self.workflow_executor.execute_workflow(
            &workflow,
            &job,
            execution_context,
            Arc::clone(&self.image_processor),
            Arc::clone(&self.storage_manager),
        ).await;

        // Remove from active jobs
        {
            let mut active_jobs = self.active_jobs.write().await;
            active_jobs.remove(&job.job_id);
        }

        // Update blockchain with result
        match &result {
            Ok(processing_result) => {
                if let Err(e) = self.blockchain_integration.submit_processing_result(&job.job_id, processing_result).await {
                    log::error!("Failed to submit processing result to blockchain: {}", e);
                }
            }
            Err(e) => {
                let error_result = ProcessingResult {
                    success: false,
                    output_data: Vec::new(),
                    metrics: HashMap::new(),
                    processing_time_ms: 0,
                    error_message: Some(e.to_string()),
                };
                
                if let Err(submit_err) = self.blockchain_integration.submit_processing_result(&job.job_id, &error_result).await {
                    log::error!("Failed to submit error result to blockchain: {}", submit_err);
                }
            }
        }

        result
    }

    /// Monitor blockchain for new jobs
    async fn monitor_blockchain_jobs(
        blockchain: Arc<SuiIntegration>,
        job_queue: Arc<Mutex<queue::JobQueue>>,
    ) -> Result<(), ProcessingError> {
        let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(5));
        
        loop {
            interval.tick().await;
            
            match blockchain.fetch_pending_jobs().await {
                Ok(jobs) => {
                    let mut queue = job_queue.lock().await;
                    for job in jobs {
                        if let Err(e) = queue.enqueue_job(job).await {
                            log::error!("Failed to enqueue job: {}", e);
                        }
                    }
                }
                Err(e) => {
                    log::error!("Failed to fetch pending jobs: {}", e);
                }
            }
        }
    }

    /// Worker function for processing jobs
    async fn process_jobs_worker(
        worker_id: usize,
        pipeline: PipelineWorkerContext,
    ) -> Result<(), ProcessingError> {
        log::info!("Starting worker {}", worker_id);
        
        loop {
            // Get next job from queue
            let job = {
                let mut queue = pipeline.job_queue.lock().await;
                queue.dequeue_job().await
            };

            if let Some(job) = job {
                log::info!("Worker {} processing job {}", worker_id, job.job_id);
                
                // Get default workflow for the processing type
                let workflow = pipeline.get_default_workflow(&job.processing_params.processing_type).await;
                
                // Process the job
                let start_time = std::time::Instant::now();
                let result = pipeline.process_job(job.clone(), workflow).await;
                let processing_time = start_time.elapsed();
                
                // Update performance metrics
                {
                    let mut monitor = pipeline.performance_monitor.write().await;
                    monitor.record_job_completion(
                        &job.job_id,
                        processing_time,
                        result.is_ok(),
                    ).await;
                }
                
                match result {
                    Ok(_) => log::info!("Worker {} completed job {} successfully", worker_id, job.job_id),
                    Err(e) => log::error!("Worker {} failed to process job {}: {}", worker_id, job.job_id, e),
                }
            } else {
                // No jobs available, wait a bit
                tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
            }
        }
    }

    /// Performance monitoring loop
    async fn performance_monitoring_loop(
        monitor: Arc<RwLock<monitor::PerformanceMonitor>>,
    ) -> Result<(), ProcessingError> {
        let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(60));
        
        loop {
            interval.tick().await;
            
            let stats = {
                let monitor_guard = monitor.read().await;
                monitor_guard.get_performance_stats().await
            };
            
            log::info!("Performance Stats: {:?}", stats);
        }
    }

    /// Clone context for worker threads
    fn clone_for_worker(&self) -> PipelineWorkerContext {
        PipelineWorkerContext {
            config: self.config.clone(),
            image_processor: Arc::clone(&self.image_processor),
            blockchain_integration: Arc::clone(&self.blockchain_integration),
            storage_manager: Arc::clone(&self.storage_manager),
            job_queue: Arc::clone(&self.job_queue),
            workflow_executor: Arc::clone(&self.workflow_executor),
            performance_monitor: Arc::clone(&self.performance_monitor),
        }
    }

    /// Get pipeline statistics
    pub async fn get_pipeline_stats(&self) -> PipelineStats {
        let active_jobs_count = self.active_jobs.read().await.len();
        let queue_size = self.job_queue.lock().await.size().await;
        let performance_stats = self.performance_monitor.read().await.get_performance_stats().await;
        
        PipelineStats {
            active_jobs: active_jobs_count,
            queued_jobs: queue_size,
            total_processed: performance_stats.total_jobs_processed,
            success_rate: performance_stats.success_rate,
            average_processing_time: performance_stats.average_processing_time,
            throughput_per_hour: performance_stats.throughput_per_hour,
        }
    }
}

/// Worker context for processing jobs
#[derive(Clone)]
struct PipelineWorkerContext {
    config: PipelineConfig,
    image_processor: Arc<ImageProcessor>,
    blockchain_integration: Arc<SuiIntegration>,
    storage_manager: Arc<Mutex<StorageManager>>,
    job_queue: Arc<Mutex<queue::JobQueue>>,
    workflow_executor: Arc<executor::WorkflowExecutor>,
    performance_monitor: Arc<RwLock<monitor::PerformanceMonitor>>,
}

impl PipelineWorkerContext {
    async fn process_job(&self, job: BlockchainJob, workflow: Workflow) -> Result<ProcessingResult, ProcessingError> {
        let execution_context = ExecutionContext {
            job_id: job.job_id.clone(),
            workflow_id: workflow.id.clone(),
            step_id: String::new(),
            attempt: 1,
            started_at: chrono::Utc::now(),
            metadata: HashMap::new(),
        };

        self.workflow_executor.execute_workflow(
            &workflow,
            &job,
            execution_context,
            Arc::clone(&self.image_processor),
            Arc::clone(&self.storage_manager),
        ).await
    }

    async fn get_default_workflow(&self, processing_type: &crate::ProcessingType) -> Workflow {
        // Return a default workflow based on processing type
        match processing_type {
            crate::ProcessingType::HistogramAnalysis => self.create_histogram_workflow(),
            crate::ProcessingType::EdgeDetection => self.create_edge_detection_workflow(),
            crate::ProcessingType::NoiseReduction => self.create_noise_reduction_workflow(),
            crate::ProcessingType::Segmentation => self.create_segmentation_workflow(),
            crate::ProcessingType::FeatureExtraction => self.create_feature_extraction_workflow(),
        }
    }

    fn create_histogram_workflow(&self) -> Workflow {
        Workflow {
            id: "histogram_analysis".to_string(),
            name: "Histogram Analysis Workflow".to_string(),
            description: "Analyze image histogram and compute statistics".to_string(),
            steps: vec![
                WorkflowStep {
                    id: "metadata_extraction".to_string(),
                    name: "Extract Metadata".to_string(),
                    step_type: StepType::MetadataExtraction,
                    parameters: HashMap::new(),
                    dependencies: Vec::new(),
                    timeout_seconds: Some(30),
                    retry_on_failure: true,
                },
                WorkflowStep {
                    id: "histogram_processing".to_string(),
                    name: "Histogram Processing".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "histogram_analysis".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: vec!["metadata_extraction".to_string()],
                    timeout_seconds: Some(120),
                    retry_on_failure: true,
                },
                WorkflowStep {
                    id: "quality_check".to_string(),
                    name: "Quality Check".to_string(),
                    step_type: StepType::QualityCheck { min_quality: 0.7 },
                    parameters: HashMap::new(),
                    dependencies: vec!["histogram_processing".to_string()],
                    timeout_seconds: Some(30),
                    retry_on_failure: false,
                },
                WorkflowStep {
                    id: "storage_update".to_string(),
                    name: "Update Storage".to_string(),
                    step_type: StepType::StorageOperation {
                        operation: "update_processing_record".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: vec!["quality_check".to_string()],
                    timeout_seconds: Some(60),
                    retry_on_failure: true,
                },
            ],
            parallel_execution: false,
            error_handling: ErrorHandlingStrategy::RetryWithBackoff {
                max_retries: 3,
                backoff_multiplier: 2.0,
            },
        }
    }

    fn create_edge_detection_workflow(&self) -> Workflow {
        Workflow {
            id: "edge_detection".to_string(),
            name: "Edge Detection Workflow".to_string(),
            description: "Detect edges in scientific images".to_string(),
            steps: vec![
                WorkflowStep {
                    id: "preprocessing".to_string(),
                    name: "Image Preprocessing".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "noise_reduction".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: Vec::new(),
                    timeout_seconds: Some(60),
                    retry_on_failure: true,
                },
                WorkflowStep {
                    id: "edge_detection".to_string(),
                    name: "Edge Detection".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "edge_detection".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: vec!["preprocessing".to_string()],
                    timeout_seconds: Some(120),
                    retry_on_failure: true,
                },
            ],
            parallel_execution: false,
            error_handling: ErrorHandlingStrategy::StopOnError,
        }
    }

    fn create_noise_reduction_workflow(&self) -> Workflow {
        Workflow {
            id: "noise_reduction".to_string(),
            name: "Noise Reduction Workflow".to_string(),
            description: "Reduce noise in scientific images".to_string(),
            steps: vec![
                WorkflowStep {
                    id: "noise_analysis".to_string(),
                    name: "Analyze Noise Level".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "histogram_analysis".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: Vec::new(),
                    timeout_seconds: Some(60),
                    retry_on_failure: true,
                },
                WorkflowStep {
                    id: "noise_reduction".to_string(),
                    name: "Apply Noise Reduction".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "noise_reduction".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: vec!["noise_analysis".to_string()],
                    timeout_seconds: Some(180),
                    retry_on_failure: true,
                },
            ],
            parallel_execution: false,
            error_handling: ErrorHandlingStrategy::RetryWithBackoff {
                max_retries: 2,
                backoff_multiplier: 1.5,
            },
        }
    }

    fn create_segmentation_workflow(&self) -> Workflow {
        Workflow {
            id: "segmentation".to_string(),
            name: "Image Segmentation Workflow".to_string(),
            description: "Segment scientific images into regions".to_string(),
            steps: vec![
                WorkflowStep {
                    id: "preprocessing".to_string(),
                    name: "Preprocessing".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "noise_reduction".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: Vec::new(),
                    timeout_seconds: Some(60),
                    retry_on_failure: true,
                },
                WorkflowStep {
                    id: "segmentation".to_string(),
                    name: "Image Segmentation".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "segmentation".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: vec!["preprocessing".to_string()],
                    timeout_seconds: Some(300),
                    retry_on_failure: true,
                },
            ],
            parallel_execution: false,
            error_handling: ErrorHandlingStrategy::ContinueOnError,
        }
    }

    fn create_feature_extraction_workflow(&self) -> Workflow {
        Workflow {
            id: "feature_extraction".to_string(),
            name: "Feature Extraction Workflow".to_string(),
            description: "Extract features from scientific images".to_string(),
            steps: vec![
                WorkflowStep {
                    id: "preprocessing".to_string(),
                    name: "Image Preprocessing".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "noise_reduction".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: Vec::new(),
                    timeout_seconds: Some(60),
                    retry_on_failure: true,
                },
                WorkflowStep {
                    id: "feature_extraction".to_string(),
                    name: "Extract Features".to_string(),
                    step_type: StepType::ImageProcessing {
                        processing_type: "feature_extraction".to_string(),
                    },
                    parameters: HashMap::new(),
                    dependencies: vec!["preprocessing".to_string()],
                    timeout_seconds: Some(240),
                    retry_on_failure: true,
                },
                WorkflowStep {
                    id: "quality_validation".to_string(),
                    name: "Validate Feature Quality".to_string(),
                    step_type: StepType::QualityCheck { min_quality: 0.8 },
                    parameters: HashMap::new(),
                    dependencies: vec!["feature_extraction".to_string()],
                    timeout_seconds: Some(30),
                    retry_on_failure: false,
                },
            ],
            parallel_execution: false,
            error_handling: ErrorHandlingStrategy::RetryWithBackoff {
                max_retries: 3,
                backoff_multiplier: 2.0,
            },
        }
    }
}

/// Pipeline statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStats {
    pub active_jobs: usize,
    pub queued_jobs: usize,
    pub total_processed: u64,
    pub success_rate: f64,
    pub average_processing_time: f64,
    pub throughput_per_hour: f64,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            max_concurrent_jobs: 4,
            job_timeout_seconds: 300,
            retry_attempts: 3,
            retry_delay_seconds: 5,
            batch_size: 10,
            enable_monitoring: true,
            enable_quality_control: true,
            quality_threshold: 0.7,
        }
    }
}
