use anyhow::Result;
use dirs::home_dir;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonConfig {
    pub codex_home: PathBuf,
    pub projects_dir: PathBuf,
    pub auto_resume: bool,
    pub max_resume_age_hours: u64,
    pub session_timeout_hours: u64,
    pub debug: bool,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        let codex_home = home_dir()
            .expect("Could not find home directory")
            .join(".codex");
        
        Self {
            projects_dir: codex_home.join("projects"),
            codex_home,
            auto_resume: true,
            max_resume_age_hours: 24,
            session_timeout_hours: 4,
            debug: false,
        }
    }
}

impl DaemonConfig {
    pub fn load() -> Result<Self> {
        // For now, use defaults. Later we can load from config file
        let config = Self::default();
        
        // Ensure directories exist
        std::fs::create_dir_all(&config.projects_dir)?;
        
        Ok(config)
    }

    pub fn get_project_sessions_dir(&self, project_name: &str) -> PathBuf {
        self.projects_dir.join(project_name).join("sessions")
    }

    pub fn get_project_metadata_dir(&self, project_name: &str) -> PathBuf {
        self.projects_dir.join(project_name).join("metadata")
    }
}