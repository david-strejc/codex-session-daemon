use anyhow::{Context, Result};
use chrono::{Duration, Utc};
use std::fs;
use uuid::Uuid;

use crate::config::DaemonConfig;
use crate::types::Session;

pub struct SessionStorage {
    config: DaemonConfig,
}

impl SessionStorage {
    pub fn new(config: &DaemonConfig) -> Result<Self> {
        Ok(Self {
            config: config.clone(),
        })
    }

    pub async fn save_session(&self, session: &Session) -> Result<()> {
        let sessions_dir = self.config.get_project_sessions_dir(&session.project_name);
        fs::create_dir_all(&sessions_dir)
            .context("Failed to create sessions directory")?;

        let session_file = sessions_dir.join(format!("{}.jsonl", session.id));
        let session_json = serde_json::to_string_pretty(session)
            .context("Failed to serialize session")?;
        
        fs::write(session_file, session_json)
            .context("Failed to write session file")?;

        // Also update the sessions index
        self.update_sessions_index(&session.project_name, session).await?;

        Ok(())
    }

    pub async fn get_session(&self, session_id: &Uuid) -> Result<Session> {
        // We need to search across all projects for this session
        // For now, let's implement a simple search
        for project_dir in fs::read_dir(&self.config.projects_dir)? {
            let project_dir = project_dir?;
            if !project_dir.file_type()?.is_dir() {
                continue;
            }

            let sessions_dir = project_dir.path().join("sessions");
            if !sessions_dir.exists() {
                continue;
            }

            let session_file = sessions_dir.join(format!("{}.jsonl", session_id));
            if session_file.exists() {
                let content = fs::read_to_string(session_file)
                    .context("Failed to read session file")?;
                let session: Session = serde_json::from_str(&content)
                    .context("Failed to parse session file")?;
                return Ok(session);
            }
        }

        Err(anyhow::anyhow!("Session not found"))
    }

    pub async fn list_sessions(&self, project_name: &str) -> Result<Vec<Session>> {
        let sessions_dir = self.config.get_project_sessions_dir(project_name);
        
        if !sessions_dir.exists() {
            return Ok(Vec::new());
        }

        let mut sessions = Vec::new();

        for entry in fs::read_dir(sessions_dir)? {
            let entry = entry?;
            let path = entry.path();
            
            if path.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                match fs::read_to_string(&path) {
                    Ok(content) => {
                        match serde_json::from_str::<Session>(&content) {
                            Ok(session) => sessions.push(session),
                            Err(e) => {
                                eprintln!("Warning: Failed to parse session file {:?}: {}", path, e);
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Warning: Failed to read session file {:?}: {}", path, e);
                    }
                }
            }
        }

        // Sort by last activity, most recent first
        sessions.sort_by(|a, b| b.last_activity.cmp(&a.last_activity));

        Ok(sessions)
    }

    pub async fn get_recent_session(&self, project_name: &str, max_age_hours: u64) -> Result<Session> {
        let sessions = self.list_sessions(project_name).await?;
        
        let cutoff = Utc::now() - Duration::hours(max_age_hours as i64);
        
        for session in sessions {
            if session.last_activity > cutoff {
                return Ok(session);
            }
        }

        Err(anyhow::anyhow!("No recent session found"))
    }

    async fn update_sessions_index(&self, project_name: &str, session: &Session) -> Result<()> {
        let metadata_dir = self.config.get_project_metadata_dir(project_name);
        fs::create_dir_all(&metadata_dir)
            .context("Failed to create metadata directory")?;

        let index_file = metadata_dir.join("sessions_index.jsonl");
        
        // For now, we'll keep it simple and just track basic info
        let index_entry = serde_json::json!({
            "session_id": session.id,
            "started_at": session.started_at,
            "last_activity": session.last_activity,
            "status": session.status,
            "conversation_length": session.conversation.len(),
            "git_branch": session.context.git_branch
        });

        // Append to index file (in a real implementation, we'd manage duplicates)
        let index_line = format!("{}\n", serde_json::to_string(&index_entry)?);
        
        use std::fs::OpenOptions;
        use std::io::Write;
        
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(index_file)
            .context("Failed to open sessions index file")?;
        
        file.write_all(index_line.as_bytes())
            .context("Failed to write to sessions index")?;

        Ok(())
    }
}