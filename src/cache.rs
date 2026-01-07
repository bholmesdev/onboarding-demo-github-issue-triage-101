use std::path::PathBuf;

use rusqlite::{params, Connection};

use crate::github::{Author, Comment, Issue, Label};

pub struct Cache {
    conn: Connection,
}

impl Cache {
    /// Open or create cache database for the given repo
    pub fn open(repo: &str) -> Result<Self, String> {
        let path = Self::cache_path(repo)?;

        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create cache directory: {e}"))?;
        }

        let conn =
            Connection::open(&path).map_err(|e| format!("Failed to open cache database: {e}"))?;

        let cache = Self { conn };
        cache.init_schema()?;
        Ok(cache)
    }

    /// Get cache file path for a repo
    fn cache_path(repo: &str) -> Result<PathBuf, String> {
        let cache_dir =
            dirs::cache_dir().ok_or_else(|| "Could not determine cache directory".to_string())?;

        // Replace / with _ for filename safety
        let safe_name = repo.replace('/', "_");
        Ok(cache_dir
            .join("issue-triage")
            .join(format!("{safe_name}.db")))
    }

    /// Initialize database schema
    fn init_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "
                CREATE TABLE IF NOT EXISTS issues (
                    number INTEGER PRIMARY KEY,
                    title TEXT NOT NULL,
                    body TEXT,
                    author_login TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    repo TEXT NOT NULL
                );
                
                CREATE TABLE IF NOT EXISTS labels (
                    issue_number INTEGER NOT NULL,
                    name TEXT NOT NULL,
                    color TEXT NOT NULL,
                    PRIMARY KEY (issue_number, name),
                    FOREIGN KEY (issue_number) REFERENCES issues(number) ON DELETE CASCADE
                );
                
                CREATE INDEX IF NOT EXISTS idx_issues_repo ON issues(repo);
                CREATE INDEX IF NOT EXISTS idx_issues_updated ON issues(repo, updated_at);
                ",
            )
            .map_err(|e| format!("Failed to initialize schema: {e}"))?;

        Ok(())
    }

    /// Load all cached issues for a repo
    pub fn get_all_issues(&self, repo: &str) -> Result<Vec<Issue>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT number, title, body, author_login, created_at, updated_at
                 FROM issues WHERE repo = ? ORDER BY number DESC",
            )
            .map_err(|e| format!("Failed to prepare query: {e}"))?;

        let issue_rows = stmt
            .query_map(params![repo], |row| {
                Ok((
                    row.get::<_, u64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })
            .map_err(|e| format!("Failed to query issues: {e}"))?;

        let mut issues = Vec::new();
        for row in issue_rows {
            let (number, title, body, author_login, created_at, updated_at) =
                row.map_err(|e| format!("Failed to read row: {e}"))?;

            let labels = self.get_labels_for_issue(number)?;

            issues.push(Issue {
                number,
                title,
                body,
                author: Author {
                    login: author_login,
                },
                created_at,
                updated_at,
                labels,
                comments: Vec::new(), // Comments not cached
            });
        }

        Ok(issues)
    }

    /// Get labels for a specific issue
    fn get_labels_for_issue(&self, issue_number: u64) -> Result<Vec<Label>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT name, color FROM labels WHERE issue_number = ?")
            .map_err(|e| format!("Failed to prepare labels query: {e}"))?;

        let labels = stmt
            .query_map(params![issue_number], |row| {
                Ok(Label {
                    name: row.get(0)?,
                    color: row.get(1)?,
                })
            })
            .map_err(|e| format!("Failed to query labels: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Failed to read labels: {e}"))?;

        Ok(labels)
    }

    /// Insert or update issues in the cache
    pub fn upsert_issues(&self, repo: &str, issues: &[Issue]) -> Result<(), String> {
        for issue in issues {
            self.conn
                .execute(
                    "INSERT OR REPLACE INTO issues 
                     (number, title, body, author_login, created_at, updated_at, repo)
                     VALUES (?, ?, ?, ?, ?, ?, ?)",
                    params![
                        issue.number,
                        issue.title,
                        issue.body,
                        issue.author.login,
                        issue.created_at,
                        issue.updated_at,
                        repo,
                    ],
                )
                .map_err(|e| format!("Failed to upsert issue: {e}"))?;

            // Delete old labels and insert new ones
            self.conn
                .execute(
                    "DELETE FROM labels WHERE issue_number = ?",
                    params![issue.number],
                )
                .map_err(|e| format!("Failed to delete labels: {e}"))?;

            for label in &issue.labels {
                self.conn
                    .execute(
                        "INSERT INTO labels (issue_number, name, color) VALUES (?, ?, ?)",
                        params![issue.number, label.name, label.color],
                    )
                    .map_err(|e| format!("Failed to insert label: {e}"))?;
            }
        }

        Ok(())
    }

    /// Get the most recent updated_at timestamp for incremental fetching
    pub fn get_latest_updated_at(&self, repo: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT MAX(updated_at) FROM issues WHERE repo = ?",
                params![repo],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to get latest updated_at: {e}"))
    }

    /// Remove issues that are no longer open (by number)
    pub fn remove_closed_issues(&self, repo: &str, open_numbers: &[u64]) -> Result<(), String> {
        if open_numbers.is_empty() {
            return Ok(());
        }

        let placeholders = open_numbers
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(",");
        let query = format!("DELETE FROM issues WHERE repo = ? AND number NOT IN ({placeholders})");

        let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(repo.to_string())];
        for n in open_numbers {
            params.push(Box::new(*n));
        }

        self.conn
            .execute(
                &query,
                rusqlite::params_from_iter(params.iter().map(|p| p.as_ref())),
            )
            .map_err(|e| format!("Failed to remove closed issues: {e}"))?;

        Ok(())
    }
}
