//! Main processor daemon for the Sui image processing system

use sui_image_processor::{
    ImageProcessor, ProcessorConfig,
    blockchain::{SuiIntegration, BlockchainConfig},
    storage::{StorageManager, StorageConfig},
    pipeline::{PipelineManager, PipelineConfig},
    error::ProcessingError,
};
use clap::{Arg, Command};
use std::path::PathBuf;
use tokio::signal;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    env_logger::init();

    // Parse command line arguments
    let matches = Command::new("sui-image-processor-daemon")
        .version("1.0.0")
        .author("Sui Image Processing Team")
        .about("Scientific image processing daemon for Sui blockchain")
        .arg(
            Arg::new("config")
                .short('c')
                .long("config")
                .value_name("FILE")
                .help("Configuration file path")
                .default_value("config.toml")
        )
        .arg(
            Arg::new("workers")
                .short('w')
                .long("workers")
                .value_name("NUMBER")
                .help("Number of worker threads")
                .default_value("4")
        )
        .arg(
            Arg::new("sui-rpc")
                .long("sui-rpc")
                .value_name("URL")
                .help("Sui RPC endpoint URL")
                .default_value("https://fullnode.devnet.sui.io:443")
        )
        .arg(
            Arg::new("package-id")
                .long("package-id")
                .value_name("ID")
                .help("Sui package ID for image processor")
                .required(true)
        )
        .arg(
            Arg::new("processor-cap")
                .long("processor-cap")
                .value_name("ID")
                .help("Processor capability object ID")
                .required(true)
        )
        .arg(
            Arg::new("private-key")
                .long("private-key")
                .value_name("KEY")
                .help("Private key for signing transactions")
                .required(true)
        )
        .arg(
            Arg::new("storage-path")
                .long("storage-path")
                .value_name("PATH")
                .help("Local storage base path")
                .default_value("./storage")
        )
        .get_matches();

    // Extract configuration
    let config_path = matches.get_one::<String>("config").unwrap();
    let worker_count: usize = matches.get_one::<String>("workers").unwrap().parse()?;
    let sui_rpc_url = matches.get_one::<String>("sui-rpc").unwrap().clone();
    let package_id = matches.get_one::<String>("package-id").unwrap().clone();
    let processor_cap_id = matches.get_one::<String>("processor-cap").unwrap().clone();
    let private_key = matches.get_one::<String>("private-key").unwrap().clone();
    let storage_path = matches.get_one::<String>("storage-path").unwrap();

    log::info!("Starting Sui Image Processor Daemon");
    log::info!("Configuration file: {}", config_path);
    log::info!("Worker threads: {}", worker_count);
    log::info!("Sui RPC URL: {}", sui_rpc_url);
    log::info!("Package ID: {}", package_id);
    log::info!("Storage path: {}", storage_path);

    // Load configuration from file if it exists
    let daemon_config = load_or_create_config(config_path).await?;

    // Initialize components
    let processor_config = ProcessorConfig {
        max_image_size: daemon_config.max_image_size_mb * 1024 * 1024,
        parallel_processing: true,
        quality_threshold: daemon_config.quality_threshold,
    };
    let image_processor = ImageProcessor::new(processor_config);

    let blockchain_config = BlockchainConfig {
        sui_rpc_url,
        package_id,
        processor_cap_id,
        private_key,
        gas_budget: daemon_config.gas_budget,
    };
    let blockchain_integration = SuiIntegration::new(blockchain_config).await?;

    let storage_config = StorageConfig {
        backend: sui_image_processor::storage::StorageBackend::Local {
            base_path: PathBuf::from(storage_path),
        },
        compression_enabled: daemon_config.enable_compression,
        compression_quality: daemon_config.compression_quality,
        metadata_indexing: daemon_config.enable_metadata_indexing,
        versioning_enabled: daemon_config.enable_versioning,
        max_file_size: daemon_config.max_image_size_mb * 1024 * 1024,
        allowed_formats: daemon_config.allowed_formats.clone(),
    };
    let storage_manager = StorageManager::new(storage_config).await?;

    let pipeline_config = PipelineConfig {
        max_concurrent_jobs: worker_count,
        job_timeout_seconds: daemon_config.job_timeout_seconds,
        retry_attempts: daemon_config.retry_attempts,
        retry_delay_seconds: daemon_config.retry_delay_seconds,
        batch_size: daemon_config.batch_size,
        enable_monitoring: daemon_config.enable_monitoring,
        enable_quality_control: daemon_config.enable_quality_control,
        quality_threshold: daemon_config.quality_threshold,
    };

    // Create and start pipeline manager
    let pipeline_manager = PipelineManager::new(
        pipeline_config,
        image_processor,
        blockchain_integration,
        storage_manager,
    ).await?;

    pipeline_manager.start().await?;

    // Set up graceful shutdown
    log::info!("Processor daemon started successfully. Press Ctrl+C to stop.");
    
    // Wait for shutdown signal
    match signal::ctrl_c().await {
        Ok(()) => {
            log::info!("Received shutdown signal, stopping daemon...");
        }
        Err(err) => {
            log::error!("Unable to listen for shutdown signal: {}", err);
        }
    }

    // Perform cleanup
    log::info!("Shutting down gracefully...");
    
    // In a real implementation, you would:
    // 1. Stop accepting new jobs
    // 2. Wait for active jobs to complete or timeout
    // 3. Save state and cleanup resources
    // 4. Close database connections, etc.

    log::info!("Daemon stopped successfully");
    Ok(())
}

/// Daemon configuration structure
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct DaemonConfig {
    pub max_image_size_mb: u64,
    pub quality_threshold: f64,
    pub gas_budget: u64,
    pub enable_compression: bool,
    pub compression_quality: u8,
    pub enable_metadata_indexing: bool,
    pub enable_versioning: bool,
    pub allowed_formats: Vec<String>,
    pub job_timeout_seconds: u64,
    pub retry_attempts: u32,
    pub retry_delay_seconds: u64,
    pub batch_size: usize,
    pub enable_monitoring: bool,
    pub enable_quality_control: bool,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            max_image_size_mb: 100,
            quality_threshold: 0.7,
            gas_budget: 10_000_000,
            enable_compression: true,
            compression_quality: 85,
            enable_metadata_indexing: true,
            enable_versioning: true,
            allowed_formats: vec![
                "png".to_string(),
                "jpg".to_string(),
                "jpeg".to_string(),
                "tiff".to_string(),
                "bmp".to_string(),
            ],
            job_timeout_seconds: 300,
            retry_attempts: 3,
            retry_delay_seconds: 5,
            batch_size: 10,
            enable_monitoring: true,
            enable_quality_control: true,
        }
    }
}

/// Load configuration from file or create default
async fn load_or_create_config(config_path: &str) -> Result<DaemonConfig, ProcessingError> {
    use tokio::fs;
    
    if let Ok(config_content) = fs::read_to_string(config_path).await {
        // Try to parse existing config
        match toml::from_str::<DaemonConfig>(&config_content) {
            Ok(config) => {
                log::info!("Loaded configuration from {}", config_path);
                return Ok(config);
            }
            Err(e) => {
                log::warn!("Failed to parse config file {}: {}", config_path, e);
            }
        }
    }

    // Create default config and save it
    let default_config = DaemonConfig::default();
    let config_toml = toml::to_string_pretty(&default_config)
        .map_err(|e| ProcessingError::SerializationError(e.into()))?;
    
    if let Err(e) = fs::write(config_path, config_toml).await {
        log::warn!("Failed to write default config to {}: {}", config_path, e);
    } else {
        log::info!("Created default configuration file at {}", config_path);
    }

    Ok(default_config)
}
