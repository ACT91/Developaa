use serde::{Deserialize, Serialize};
use crate::transport::IpcTransport;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connection {
    pub id: String,
    pub transport: IpcTransport,
}

impl Connection {
    pub fn new(id: String, transport: IpcTransport) -> Self {
        Self { id, transport }
    }
}
