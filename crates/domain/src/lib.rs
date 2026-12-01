//! TodoMVC domain: the reducer shared by the WASM client and, in a later step, the server.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TodoId(pub i64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub id: TodoId,
    pub title: String,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Command {
    Add { title: String },
    Toggle { id: TodoId },
    Update { id: TodoId, title: String },
    Delete { id: TodoId },
    ToggleAll { completed: bool },
    ClearCompleted,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    #[default]
    All,
    Active,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DomainError {
    EmptyTitle,
    TitleTooLong,
}

pub const MAX_TITLE_LEN: usize = 512;

impl std::fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyTitle => formatter.write_str("title cannot be empty"),
            Self::TitleTooLong => write!(formatter, "title exceeds {MAX_TITLE_LEN} characters"),
        }
    }
}

impl std::error::Error for DomainError {}

/// The single mutation gateway. Titles are trimmed; a blank title is rejected on `Add` and
/// deletes the todo on `Update`; commands naming an unknown id are no-ops that still return `Ok`.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct List {
    todos: Vec<Todo>,
    next_id: i64,
}

impl List {
    pub fn new() -> Self {
        Self::default()
    }

    /// Rebuilds the list from stored rows, keeping their ids; the next id continues after the highest.
    pub fn from_todos(todos: Vec<Todo>) -> Self {
        let next_id = todos.iter().map(|todo| todo.id.0).max().unwrap_or(0);

        Self { todos, next_id }
    }

    pub fn apply(&mut self, command: Command) -> Result<(), DomainError> {
        match command {
            Command::Add { title } => {
                let title = validate_title(&title)?;
                self.next_id += 1;
                self.todos.push(Todo {
                    id: TodoId(self.next_id),
                    title: title.to_owned(),
                    completed: false,
                });
            }
            Command::Toggle { id } => {
                if let Some(todo) = self.find_mut(id) {
                    todo.completed = !todo.completed;
                }
            }
            Command::Update { id, title } => {
                let title = title.trim();
                if title.is_empty() {
                    self.todos.retain(|todo| todo.id != id);
                } else if title.chars().count() > MAX_TITLE_LEN {
                    return Err(DomainError::TitleTooLong);
                } else if let Some(todo) = self.find_mut(id) {
                    todo.title = title.to_owned();
                }
            }
            Command::Delete { id } => {
                self.todos.retain(|todo| todo.id != id);
            }
            Command::ToggleAll { completed } => {
                for todo in &mut self.todos {
                    todo.completed = completed;
                }
            }
            Command::ClearCompleted => {
                self.todos.retain(|todo| !todo.completed);
            }
        }
        Ok(())
    }

    pub fn remaining(&self) -> usize {
        self.todos.iter().filter(|todo| !todo.completed).count()
    }

    pub fn filtered(&self, filter: Filter) -> Vec<&Todo> {
        self.todos
            .iter()
            .filter(|todo| match filter {
                Filter::All => true,
                Filter::Active => !todo.completed,
                Filter::Completed => todo.completed,
            })
            .collect()
    }

    pub fn todo(&self, id: TodoId) -> Option<&Todo> {
        self.todos.iter().find(|todo| todo.id == id)
    }

    fn find_mut(&mut self, id: TodoId) -> Option<&mut Todo> {
        self.todos.iter_mut().find(|todo| todo.id == id)
    }
}

fn validate_title(title: &str) -> Result<&str, DomainError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(DomainError::EmptyTitle);
    }
    if title.chars().count() > MAX_TITLE_LEN {
        return Err(DomainError::TitleTooLong);
    }
    Ok(title)
}
