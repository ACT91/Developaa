use developaa_protocol::message::Message;

pub struct Client {
    // Client connection details
}

impl Client {
    pub fn new() -> Self {
        Self {}
    }

    pub async fn send(&self, message: Message) -> Result<(), Error> {
        // Send message to core
        Ok(())
    }

    pub async fn receive(&self) -> Result<Message, Error> {
        // Receive message from core
        Ok(Message::Ping)
    }
}
