use std::sync::{Arc, Mutex};

use futures::stream;
use pmflow_llm::{ChatChunk, ChatCompletionRequest, ChatCompletionResponse, LlmProvider, Message};

#[derive(Clone)]
pub struct MockLlmClient {
    canned: Arc<Vec<(String, String)>>,
    fallback: Arc<str>,
    requests: Arc<Mutex<Vec<ChatCompletionRequest>>>,
}

impl MockLlmClient {
    pub fn new(answer: impl Into<String>) -> Self {
        Self {
            canned: Arc::new(Vec::new()),
            fallback: Arc::<str>::from(answer.into()),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn with_canned_responses<I, P, A>(responses: I) -> Self
    where
        I: IntoIterator<Item = (P, A)>,
        P: Into<String>,
        A: Into<String>,
    {
        let canned = responses
            .into_iter()
            .map(|(prefix, answer)| (prefix.into(), answer.into()))
            .collect();
        Self {
            canned: Arc::new(canned),
            fallback: Arc::<str>::from(""),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn requests(&self) -> Vec<ChatCompletionRequest> {
        self.requests
            .lock()
            .map_or_else(|_| Vec::new(), |guard| guard.clone())
    }

    fn answer_for(&self, request: &ChatCompletionRequest) -> String {
        let prompt = request
            .messages
            .iter()
            .rev()
            .find(|message| message.role == "user")
            .or_else(|| request.messages.last())
            .map_or("", |message| message.content.as_str());
        self.canned
            .iter()
            .find(|(prefix, _)| prompt.starts_with(prefix))
            .map_or_else(|| self.fallback.to_string(), |(_, answer)| answer.clone())
    }
}

#[async_trait::async_trait]
impl LlmProvider for MockLlmClient {
    async fn complete(
        &self,
        request: ChatCompletionRequest,
    ) -> pmflow_llm::Result<ChatCompletionResponse> {
        let answer = self.answer_for(&request);
        if let Ok(mut guard) = self.requests.lock() {
            guard.push(request);
        }
        Ok(ChatCompletionResponse {
            message: Message::new("assistant", answer),
            finish_reason: Some("stop".to_owned()),
            tool_calls: None,
        })
    }

    async fn stream_complete(
        &self,
        request: ChatCompletionRequest,
    ) -> pmflow_llm::Result<futures::stream::BoxStream<'static, pmflow_llm::Result<ChatChunk>>>
    {
        let response = self.complete(request).await?;
        Ok(Box::pin(stream::iter(vec![Ok(ChatChunk {
            content_delta: response.message.content,
            finish_reason: Some("stop".to_owned()),
            tool_calls: None,
        })])))
    }

    fn name(&self) -> &str {
        "mock"
    }

    fn model(&self) -> &str {
        "mock-e2e"
    }
}

#[cfg(test)]
mod tests {
    use pmflow_llm::{ChatCompletionRequest, LlmProvider, Message};

    use super::MockLlmClient;

    #[tokio::test]
    async fn mock_llm_returns_canned_response() -> anyhow::Result<()> {
        let client = MockLlmClient::with_canned_responses([("depth=Full;", "canned-answer")]);
        let req = ChatCompletionRequest::new(
            "mock-test",
            vec![Message::new("user", "depth=Full; summarize sprint")],
        );
        let resp = client.complete(req).await?;
        assert_eq!(resp.message.content, "canned-answer");
        assert_eq!(client.requests().len(), 1, "request must be recorded");
        Ok(())
    }
}
