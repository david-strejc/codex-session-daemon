use anyhow::{Result, Context};
use chrono::Utc;
use std::env;
use tracing::{info, debug};
use uuid::Uuid;

use crate::config::DaemonConfig;
use crate::project_detector::ProjectDetector;
use crate::session_storage::SessionStorage;
use crate::types::{CodexEvent, ConversationEntry, Session, SessionStatus, SessionContext};

pub struct EventProcessor {
    config: DaemonConfig,
    storage: SessionStorage,
    detector: ProjectDetector,
    current_session: Option<Session>,
}

impl EventProcessor {
    pub fn new(config: DaemonConfig) -> Result<Self> {
        let storage = SessionStorage::new(&config)?;
        let detector = ProjectDetector::new();
        
        Ok(Self {
            config,
            storage,
            detector,
            current_session: None,
        })
    }

    pub async fn process_event(&mut self, event_json: &str) -> Result<()> {
        debug!("Processing event: {}", event_json);
        
        let event: CodexEvent = serde_json::from_str(event_json)
            .context("Failed to parse event JSON")?;
        
        match event.event_type.as_str() {
            "agent-turn-complete" => {
                self.handle_turn_complete(&event).await?;
            }
            _ => {
                debug!("Ignoring event type: {}", event.event_type);
            }
        }
        
        Ok(())
    }

    async fn handle_turn_complete(&mut self, event: &CodexEvent) -> Result<()> {
        let cwd = env::current_dir()
            .context("Could not determine current working directory")?;
        
        // Detect project info
        let project_info = self.detector.detect_project(&cwd)?;
        info!("Detected project: {} at {}", project_info.name, project_info.root_path);

        // Get or create session for this project
        let session = match &mut self.current_session {
            Some(session) if session.project_path == project_info.root_path => {
                // Continue existing session
                session
            }
            _ => {
                // Start new session or load recent one
                let session = self.get_or_create_session(&project_info).await?;
                self.current_session = Some(session);
                self.current_session.as_mut().unwrap()
            }
        };

        // Add conversation entry
        let entry = ConversationEntry {
            timestamp: Utc::now(),
            turn_id: event.turn_id.clone(),
            event_type: event.event_type.clone(),
            content: event.last_assistant_message.clone().unwrap_or_default(),
            metadata: event.extra_fields.clone(),
        };

        session.conversation.push(entry);
        session.last_activity = Utc::now();

        // Save session
        self.storage.save_session(session).await?;
        
        info!("Saved conversation turn to session {}", session.id);
        Ok(())
    }

    async fn get_or_create_session(&self, project_info: &crate::types::ProjectInfo) -> Result<Session> {
        // Try to load recent session if auto-resume is enabled
        if self.config.auto_resume {
            if let Ok(recent_session) = self.storage.get_recent_session(&project_info.name, self.config.max_resume_age_hours).await {
                info!("Resuming recent session: {}", recent_session.id);
                return Ok(recent_session);
            }
        }

        // Create new session
        let session = Session {
            id: Uuid::new_v4(),
            project_path: project_info.root_path.clone(),
            project_name: project_info.name.clone(),
            started_at: Utc::now(),
            last_activity: Utc::now(),
            conversation: Vec::new(),
            status: SessionStatus::Active,
            context: SessionContext {
                git_branch: project_info.git_info.as_ref().and_then(|g| g.branch.clone()),
                git_commit: project_info.git_info.as_ref().and_then(|g| g.commit.clone()),
                working_directory: env::current_dir()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                recent_files: Vec::new(),
            },
        };

        info!("Created new session: {}", session.id);
        Ok(session)
    }

    pub async fn list_sessions(&self) -> Result<()> {
        let cwd = env::current_dir().context("Could not determine current working directory")?;
        let project_info = self.detector.detect_project(&cwd)?;
        
        let sessions = self.storage.list_sessions(&project_info.name).await?;
        
        if sessions.is_empty() {
            println!("No sessions found for project: {}", project_info.name);
            return Ok(());
        }

        println!("Sessions for project '{}':", project_info.name);
        println!();
        
        for session in sessions {
            let duration = session.last_activity - session.started_at;
            let turns = session.conversation.len();
            
            println!("  🎯 {} ({})", session.id, session.status);
            println!("     📅 Started: {}", session.started_at.format("%Y-%m-%d %H:%M"));
            println!("     ⏱️  Duration: {}h {}m", 
                    duration.num_hours(), 
                    duration.num_minutes() % 60);
            println!("     💬 {} conversation turns", turns);
            
            if let Some(last_entry) = session.conversation.last() {
                let preview = last_entry.content.chars().take(60).collect::<String>();
                let preview = if last_entry.content.len() > 60 {
                    format!("{}...", preview)
                } else {
                    preview
                };
                println!("     💭 Last: {}", preview);
            }
            
            println!();
        }

        Ok(())
    }

    pub async fn show_session(&self, session_id: &str) -> Result<()> {
        let session_uuid = Uuid::parse_str(session_id)
            .context("Invalid session ID format")?;
        
        let session = self.storage.get_session(&session_uuid).await
            .context("Session not found")?;
        
        println!("Session: {}", session.id);
        println!("Project: {} ({})", session.project_name, session.project_path);
        println!("Status: {:?}", session.status);
        println!("Started: {}", session.started_at.format("%Y-%m-%d %H:%M:%S UTC"));
        println!("Last Activity: {}", session.last_activity.format("%Y-%m-%d %H:%M:%S UTC"));
        
        if let Some(branch) = &session.context.git_branch {
            println!("Git Branch: {}", branch);
        }
        
        println!();
        println!("Conversation ({} turns):", session.conversation.len());
        println!("{}", "=".repeat(50));
        
        for (i, entry) in session.conversation.iter().enumerate() {
            println!();
            println!("Turn {}: {} [{}]", 
                    i + 1, 
                    entry.timestamp.format("%H:%M:%S"),
                    entry.event_type);
            
            if !entry.content.is_empty() {
                // Indent the content
                for line in entry.content.lines() {
                    println!("  {}", line);
                }
            }
        }

        Ok(())
    }

    pub async fn run_daemon(&self) -> Result<()> {
        info!("Event processor daemon running...");
        
        // In a real implementation, we'd monitor the Codex history file
        // or set up other event sources. For now, just keep alive.
        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(60)).await;
            debug!("Daemon heartbeat");
        }
    }
}