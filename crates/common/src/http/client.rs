#[derive(Default)]
pub struct ReadOnlyHttpClient;

#[derive(Default)]
pub struct WebhookHttpClient;

impl ReadOnlyHttpClient {
    pub fn new() -> Self {
        Self
    }
}

impl WebhookHttpClient {
    pub fn new() -> Self {
        Self
    }
}
