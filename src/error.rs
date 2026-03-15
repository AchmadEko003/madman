use std::fmt;

#[allow(dead_code)]
#[derive(Debug)]
pub enum AppError {
    Dbus(zbus::Error),
    Io(std::io::Error),
    Other(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::Dbus(e) => write!(f, "D-Bus error: {}", e),
            AppError::Io(e) => write!(f, "IO error: {}", e),
            AppError::Other(s) => write!(f, "Error: {}", s),
        }
    }
}

impl From<zbus::Error> for AppError {
    fn from(e: zbus::Error) -> Self {
        AppError::Dbus(e)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Io(e)
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Other(e.to_string())
    }
}

#[allow(dead_code)]
pub type Result<T> = std::result::Result<T, AppError>;
