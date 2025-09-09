//! Performance monitoring and metrics collection

use crate::error::ProcessingError;
use std::collections::HashMap;
use std::time::Duration;

/// Performance monitor for tracking processing metrics
pub struct PerformanceMonitor {
    job_metrics: HashMap<String, JobMetrics>,
    system_metrics: SystemMetrics,
    start_time: chrono::DateTime<chrono::Utc>,
}

/// Metrics for individual jobs
#[derive(Debug, Clone)]
pub struct JobMetrics {
    pub job_id: String,
    pub processing_time: Duration,
    pub success: bool,
    pub completed_at: chrono::DateTime<chrono::Utc>,
    pub retry_count: u32,
    pub image_size_bytes: u64,
    pub processing_type: String,
}

/// System-wide metrics
#[derive(Debug, Clone)]
pub struct SystemMetrics {
    pub total_jobs_processed: u64,
    pub successful_jobs: u64,
    pub failed_jobs: u64,
    pub total_processing_time: Duration,
    pub average_processing_time: Duration,
    pub throughput_per_hour: f64,
    pub peak_concurrent_jobs: usize,
    pub current_concurrent_jobs: usize,
}

/// Performance statistics
#[derive(Debug, Clone)]
pub struct PerformanceStats {
    pub total_jobs_processed: u64,
    pub success_rate: f64,
    pub average_processing_time: f64,
    pub throughput_per_hour: f64,
    pub peak_concurrent_jobs: usize,
    pub current_concurrent_jobs: usize,
    pub uptime_hours: f64,
}

impl PerformanceMonitor {
    pub fn new() -> Self {
        Self {
            job_metrics: HashMap::new(),
            system_metrics: SystemMetrics {
                total_jobs_processed: 0,
                successful_jobs: 0,
                failed_jobs: 0,
                total_processing_time: Duration::from_secs(0),
                average_processing_time: Duration::from_secs(0),
                throughput_per_hour: 0.0,
                peak_concurrent_jobs: 0,
                current_concurrent_jobs: 0,
            },
            start_time: chrono::Utc::now(),
        }
    }

    /// Record job completion
    pub async fn record_job_completion(
        &mut self,
        job_id: &str,
        processing_time: Duration,
        success: bool,
    ) {
        let job_metrics = JobMetrics {
            job_id: job_id.to_string(),
            processing_time,
            success,
            completed_at: chrono::Utc::now(),
            retry_count: 0, // Would be tracked separately
            image_size_bytes: 0, // Would be provided
            processing_type: "unknown".to_string(), // Would be provided
        };

        self.job_metrics.insert(job_id.to_string(), job_metrics);

        // Update system metrics
        self.system_metrics.total_jobs_processed += 1;
        if success {
            self.system_metrics.successful_jobs += 1;
        } else {
            self.system_metrics.failed_jobs += 1;
        }

        self.system_metrics.total_processing_time += processing_time;
        self.system_metrics.average_processing_time = 
            self.system_metrics.total_processing_time / self.system_metrics.total_jobs_processed as u32;

        // Calculate throughput
        let uptime = chrono::Utc::now() - self.start_time;
        let uptime_hours = uptime.num_seconds() as f64 / 3600.0;
        if uptime_hours > 0.0 {
            self.system_metrics.throughput_per_hour = 
                self.system_metrics.total_jobs_processed as f64 / uptime_hours;
        }
    }

    /// Record concurrent job count
    pub async fn update_concurrent_jobs(&mut self, count: usize) {
        self.system_metrics.current_concurrent_jobs = count;
        if count > self.system_metrics.peak_concurrent_jobs {
            self.system_metrics.peak_concurrent_jobs = count;
        }
    }

    /// Get performance statistics
    pub async fn get_performance_stats(&self) -> PerformanceStats {
        let success_rate = if self.system_metrics.total_jobs_processed > 0 {
            self.system_metrics.successful_jobs as f64 / self.system_metrics.total_jobs_processed as f64
        } else {
            0.0
        };

        let uptime = chrono::Utc::now() - self.start_time;
        let uptime_hours = uptime.num_seconds() as f64 / 3600.0;

        PerformanceStats {
            total_jobs_processed: self.system_metrics.total_jobs_processed,
            success_rate,
            average_processing_time: self.system_metrics.average_processing_time.as_secs_f64(),
            throughput_per_hour: self.system_metrics.throughput_per_hour,
            peak_concurrent_jobs: self.system_metrics.peak_concurrent_jobs,
            current_concurrent_jobs: self.system_metrics.current_concurrent_jobs,
            uptime_hours,
        }
    }

    /// Get job metrics by processing type
    pub async fn get_metrics_by_type(&self, processing_type: &str) -> Vec<&JobMetrics> {
        self.job_metrics
            .values()
            .filter(|metrics| metrics.processing_type == processing_type)
            .collect()
    }

    /// Get recent job metrics (last N jobs)
    pub async fn get_recent_metrics(&self, count: usize) -> Vec<&JobMetrics> {
        let mut metrics: Vec<_> = self.job_metrics.values().collect();
        metrics.sort_by(|a, b| b.completed_at.cmp(&a.completed_at));
        metrics.into_iter().take(count).collect()
    }

    /// Clear old metrics to prevent memory growth
    pub async fn cleanup_old_metrics(&mut self, retention_hours: u64) {
        let cutoff_time = chrono::Utc::now() - chrono::Duration::hours(retention_hours as i64);
        
        self.job_metrics.retain(|_, metrics| {
            metrics.completed_at > cutoff_time
        });
    }

    /// Export metrics for external monitoring systems
    pub async fn export_metrics(&self) -> Result<String, ProcessingError> {
        let stats = self.get_performance_stats().await;
        
        // Export in Prometheus format
        let metrics = format!(
            "# HELP sui_image_processor_jobs_total Total number of jobs processed\n\
             # TYPE sui_image_processor_jobs_total counter\n\
             sui_image_processor_jobs_total {}\n\
             # HELP sui_image_processor_success_rate Job success rate\n\
             # TYPE sui_image_processor_success_rate gauge\n\
             sui_image_processor_success_rate {}\n\
             # HELP sui_image_processor_avg_processing_time Average processing time in seconds\n\
             # TYPE sui_image_processor_avg_processing_time gauge\n\
             sui_image_processor_avg_processing_time {}\n\
             # HELP sui_image_processor_throughput_per_hour Jobs processed per hour\n\
             # TYPE sui_image_processor_throughput_per_hour gauge\n\
             sui_image_processor_throughput_per_hour {}\n\
             # HELP sui_image_processor_concurrent_jobs Current concurrent jobs\n\
             # TYPE sui_image_processor_concurrent_jobs gauge\n\
             sui_image_processor_concurrent_jobs {}\n",
            stats.total_jobs_processed,
            stats.success_rate,
            stats.average_processing_time,
            stats.throughput_per_hour,
            stats.current_concurrent_jobs
        );

        Ok(metrics)
    }
}
