use std::time::Duration;

use serde_json::Value;

pub fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("ce-desktop-tools/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("Couldn't start a network request: {error}"))
}

pub enum Failure {
    /// The service rejected the sign-in.
    Unauthorized,
    Other(String),
}

/// Sends the request and returns the JSON body, or what went wrong in words.
pub async fn json(request: reqwest::RequestBuilder, service: &str) -> Result<Value, Failure> {
    let response = request
        .send()
        .await
        .map_err(|error| Failure::Other(format!("Couldn't reach {service}: {}", describe(error))))?;
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err(Failure::Unauthorized);
    }
    if !status.is_success() {
        return Err(Failure::Other(format!("{service} answered {status}.")));
    }
    response
        .json::<Value>()
        .await
        .map_err(|_| Failure::Other(format!("{service} sent a reply this version can't read.")))
}

/// Request URLs can carry account ids, so they are left out of the message.
fn describe(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "the request timed out".into()
    } else {
        error.without_url().to_string()
    }
}
