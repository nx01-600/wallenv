//! wallenv core: encrypted local vault for environment variables, shared by the CLI and
//! the desktop app.

pub mod claude;
pub mod crypto;
pub mod dotenv;
pub mod dpapi;
pub mod guard;
pub mod mask;
pub mod model;
pub mod resolve;
pub mod runner;
pub mod store;

pub use model::{Project, ProjectVar, Secret, VarSource, VaultData};
pub use resolve::EnvVar;
pub use store::Store;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("vault data is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("encryption error")]
    Crypto,
    #[error("the vault could not be decrypted (file damaged or modified)")]
    Decrypt,
    #[error("the file is not a wallenv vault or backup")]
    Corrupt,
    #[error("wrong backup password")]
    WrongPassword,
    #[error("Windows data protection failed: {0}")]
    Dpapi(String),
    #[error("key.dpapi is missing but vault.bin exists; restore it from a backup")]
    MissingKey,
    #[error("the vault is busy (locked by another wallenv process)")]
    Locked,
    #[error("variable {var} points to global {global}, which does not exist")]
    BrokenRef { var: String, global: String },
    #[error("no command given")]
    NoCommand,
    #[error("command not found: {0}")]
    CommandNotFound(String),
    #[error("could not start {0}")]
    Spawn(String),
    #[error("{0}")]
    Invalid(String),
}
