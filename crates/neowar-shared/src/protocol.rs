//! Request and response bodies shared by the server and its clients.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub server_time: DateTime<Utc>,
    pub database: bool,
}
