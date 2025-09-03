use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::types::{GitInfo, ProjectInfo, ProjectType};

pub struct ProjectDetector;

impl ProjectDetector {
    pub fn new() -> Self {
        Self
    }

    pub fn detect_project(&self, path: &Path) -> Result<ProjectInfo> {
        let root_path = self.find_project_root(path)?;
        let name = self.generate_project_name(&root_path)?;
        let project_type = self.detect_project_type(&root_path);
        let git_info = self.get_git_info(&root_path).ok();

        Ok(ProjectInfo {
            name,
            root_path: root_path.to_string_lossy().to_string(),
            project_type,
            git_info,
        })
    }

    fn find_project_root(&self, start_path: &Path) -> Result<PathBuf> {
        let mut current = start_path.to_path_buf();

        loop {
            // Check for common project markers
            if current.join(".git").exists() {
                return Ok(current);
            }
            if current.join("Cargo.toml").exists() {
                return Ok(current);
            }
            if current.join("package.json").exists() {
                return Ok(current);
            }
            if current.join("pyproject.toml").exists() || current.join("setup.py").exists() {
                return Ok(current);
            }
            if current.join("go.mod").exists() {
                return Ok(current);
            }

            // Move up one directory
            match current.parent() {
                Some(parent) => current = parent.to_path_buf(),
                None => break,
            }
        }

        // If no project root found, use the starting directory
        Ok(start_path.to_path_buf())
    }

    fn generate_project_name(&self, root_path: &Path) -> Result<String> {
        let dir_name = root_path
            .file_name()
            .context("Could not get directory name")?
            .to_string_lossy()
            .to_string();

        // Sanitize name for filesystem
        let sanitized = dir_name
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect::<String>();

        Ok(sanitized)
    }

    fn detect_project_type(&self, root_path: &Path) -> ProjectType {
        if root_path.join("Cargo.toml").exists() {
            ProjectType::Rust
        } else if root_path.join("package.json").exists() {
            ProjectType::Node
        } else if root_path.join("pyproject.toml").exists() || root_path.join("setup.py").exists() {
            ProjectType::Python
        } else if root_path.join(".git").exists() {
            ProjectType::Git
        } else {
            ProjectType::Generic
        }
    }

    fn get_git_info(&self, root_path: &Path) -> Result<GitInfo> {
        let git_dir = root_path.join(".git");
        if !git_dir.exists() {
            return Err(anyhow::anyhow!("Not a git repository"));
        }

        let branch = self.get_git_branch(root_path)?;
        let commit = self.get_git_commit(root_path)?;
        let is_dirty = self.is_git_dirty(root_path)?;

        Ok(GitInfo {
            branch: Some(branch),
            commit: Some(commit),
            is_dirty,
        })
    }

    fn get_git_branch(&self, root_path: &Path) -> Result<String> {
        let output = Command::new("git")
            .arg("branch")
            .arg("--show-current")
            .current_dir(root_path)
            .output()
            .context("Failed to run git branch command")?;

        if output.status.success() {
            let branch = String::from_utf8(output.stdout)
                .context("Invalid UTF-8 in git branch output")?
                .trim()
                .to_string();
            Ok(branch)
        } else {
            Err(anyhow::anyhow!("Git branch command failed"))
        }
    }

    fn get_git_commit(&self, root_path: &Path) -> Result<String> {
        let output = Command::new("git")
            .arg("rev-parse")
            .arg("--short")
            .arg("HEAD")
            .current_dir(root_path)
            .output()
            .context("Failed to run git rev-parse command")?;

        if output.status.success() {
            let commit = String::from_utf8(output.stdout)
                .context("Invalid UTF-8 in git commit output")?
                .trim()
                .to_string();
            Ok(commit)
        } else {
            Err(anyhow::anyhow!("Git rev-parse command failed"))
        }
    }

    fn is_git_dirty(&self, root_path: &Path) -> Result<bool> {
        let output = Command::new("git")
            .arg("status")
            .arg("--porcelain")
            .current_dir(root_path)
            .output()
            .context("Failed to run git status command")?;

        if output.status.success() {
            Ok(!output.stdout.is_empty())
        } else {
            // If git status fails, assume not dirty
            Ok(false)
        }
    }
}