//! Job queue management for processing pipeline

use crate::{blockchain::BlockchainJob, error::ProcessingError};
use std::collections::VecDeque;
use tokio::sync::Notify;
use std::sync::Arc;

/// Job queue for managing processing tasks
pub struct JobQueue {
    queue: VecDeque<QueuedJob>,
    batch_size: usize,
    notify: Arc<Notify>,
}

/// Queued job with metadata
#[derive(Debug, Clone)]
pub struct QueuedJob {
    pub job: BlockchainJob,
    pub priority: JobPriority,
    pub queued_at: chrono::DateTime<chrono::Utc>,
    pub retry_count: u32,
}

/// Job priority levels
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum JobPriority {
    Low = 1,
    Normal = 2,
    High = 3,
    Critical = 4,
}

impl JobQueue {
    pub fn new(batch_size: usize) -> Self {
        Self {
            queue: VecDeque::new(),
            batch_size,
            notify: Arc::new(Notify::new()),
        }
    }

    /// Add a job to the queue
    pub async fn enqueue_job(&mut self, job: BlockchainJob) -> Result<(), ProcessingError> {
        let priority = self.determine_job_priority(&job);
        
        let queued_job = QueuedJob {
            job,
            priority,
            queued_at: chrono::Utc::now(),
            retry_count: 0,
        };

        // Insert job based on priority
        let insert_position = self.queue
            .iter()
            .position(|existing| existing.priority < queued_job.priority)
            .unwrap_or(self.queue.len());
        
        self.queue.insert(insert_position, queued_job);
        
        // Notify waiting workers
        self.notify.notify_one();
        
        Ok(())
    }

    /// Get the next job from the queue
    pub async fn dequeue_job(&mut self) -> Option<BlockchainJob> {
        if let Some(queued_job) = self.queue.pop_front() {
            Some(queued_job.job)
        } else {
            None
        }
    }

    /// Wait for a job to become available
    pub async fn wait_for_job(&self) {
        self.notify.notified().await;
    }

    /// Get queue size
    pub async fn size(&self) -> usize {
        self.queue.len()
    }

    /// Get jobs by priority
    pub async fn get_jobs_by_priority(&self, priority: JobPriority) -> Vec<&QueuedJob> {
        self.queue
            .iter()
            .filter(|job| job.priority == priority)
            .collect()
    }

    /// Requeue a failed job with increased retry count
    pub async fn requeue_job(&mut self, mut job: BlockchainJob, max_retries: u32) -> Result<bool, ProcessingError> {
        let priority = self.determine_job_priority(&job);
        
        // Check if we should retry
        let current_retry_count = self.queue
            .iter()
            .find(|queued| queued.job.job_id == job.job_id)
            .map(|queued| queued.retry_count)
            .unwrap_or(0);

        if current_retry_count >= max_retries {
            return Ok(false); // Don't requeue, max retries reached
        }

        let queued_job = QueuedJob {
            job,
            priority,
            queued_at: chrono::Utc::now(),
            retry_count: current_retry_count + 1,
        };

        // Insert with lower priority for retries
        self.queue.push_back(queued_job);
        self.notify.notify_one();
        
        Ok(true)
    }

    /// Clear all jobs from queue
    pub async fn clear(&mut self) {
        self.queue.clear();
    }

    /// Get queue statistics
    pub async fn get_stats(&self) -> QueueStats {
        let mut stats = QueueStats {
            total_jobs: self.queue.len(),
            high_priority: 0,
            normal_priority: 0,
            low_priority: 0,
            critical_priority: 0,
            oldest_job_age_seconds: 0,
        };

        let now = chrono::Utc::now();
        let mut oldest_time = now;

        for job in &self.queue {
            match job.priority {
                JobPriority::Critical => stats.critical_priority += 1,
                JobPriority::High => stats.high_priority += 1,
                JobPriority::Normal => stats.normal_priority += 1,
                JobPriority::Low => stats.low_priority += 1,
            }

            if job.queued_at < oldest_time {
                oldest_time = job.queued_at;
            }
        }

        if !self.queue.is_empty() {
            stats.oldest_job_age_seconds = (now - oldest_time).num_seconds() as u64;
        }

        stats
    }

    /// Determine job priority based on job characteristics
    fn determine_job_priority(&self, job: &BlockchainJob) -> JobPriority {
        // Priority logic based on various factors
        
        // Check image size (smaller images get higher priority for faster processing)
        let image_size = job.image_data.len();
        if image_size < 1024 * 1024 { // < 1MB
            return JobPriority::High;
        }

        // Check processing type complexity
        match job.processing_params.processing_type {
            crate::ProcessingType::HistogramAnalysis => JobPriority::High,
            crate::ProcessingType::EdgeDetection => JobPriority::Normal,
            crate::ProcessingType::NoiseReduction => JobPriority::Normal,
            crate::ProcessingType::Segmentation => JobPriority::Low,
            crate::ProcessingType::FeatureExtraction => JobPriority::Low,
        }
    }
}

/// Queue statistics
#[derive(Debug, Clone)]
pub struct QueueStats {
    pub total_jobs: usize,
    pub critical_priority: usize,
    pub high_priority: usize,
    pub normal_priority: usize,
    pub low_priority: usize,
    pub oldest_job_age_seconds: u64,
}
