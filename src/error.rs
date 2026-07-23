use thiserror::Error;

#[derive(Debug, Error)]
pub enum WsdkError {
    #[error("{0}")]
    InvalidInput(String),
    #[error("{0}")]
    UnsupportedPackage(String),
    #[error("{0}")]
    Metadata(String),
    #[error("{0}")]
    Download(String),
    #[error("{0}")]
    Checksum(String),
    #[error("{0}")]
    Archive(String),
    #[error("{0}")]
    Corruption(String),
    #[error("{0}")]
    NotInstalled(String),
    #[error("{0}")]
    DefaultProtected(String),
    #[error("{0}")]
    Access(String),
    #[error("{0}")]
    LockBusy(String),
    #[error("{0}")]
    PowerShellIntegration(String),
    #[error("{0}")]
    Internal(String),
}

impl WsdkError {
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::InvalidInput(_) => 2,
            Self::UnsupportedPackage(_) => 3,
            Self::Metadata(_) => 10,
            Self::Download(_) => 11,
            Self::Checksum(_) => 12,
            Self::Archive(_) => 13,
            Self::Corruption(_) => 20,
            Self::NotInstalled(_) => 21,
            Self::DefaultProtected(_) => 22,
            Self::Access(_) => 23,
            Self::LockBusy(_) => 24,
            Self::PowerShellIntegration(_) => 30,
            Self::Internal(_) => 70,
        }
    }
}
