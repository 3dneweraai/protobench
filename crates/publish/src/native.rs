//! Sending requests from a desktop, one at a time, waiting for each answer.

use std::{sync::Arc, time::Duration};

use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::{
    Problem,
    http::{Method, Request, Response, Step, VERSION},
};

/// Sends a request and waits for the answer. An answer that says no is still
/// an answer: only having none is a problem here.
pub fn send(request: &Request) -> Result<Response, Problem> {
    let offline = |error: ureq::Error| Problem::Offline(error.to_string());
    // rustls would rather have aws-lc, for its post-quantum key exchange. That
    // one needs CMake, and NASM on Windows, to build; GitHub asks for neither.
    #[allow(deprecated)]
    let ring = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(ring))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent("protobench")
        .build()
        .into();
    let method = match request.method {
        Method::Get => ureq::http::Method::GET,
        Method::Post => ureq::http::Method::POST,
        Method::Put => ureq::http::Method::PUT,
        Method::Patch => ureq::http::Method::PATCH,
    };
    let mut builder = ureq::http::Request::builder()
        .method(method)
        .uri(&request.url)
        .header("Accept", request.accept)
        .header(VERSION.0, VERSION.1);
    if let Some(token) = &request.token {
        builder = builder.header("Authorization", format!("Bearer {token}"));
    }
    if let Some(body) = &request.body {
        builder = builder.header("Content-Type", body.kind());
    }
    let text = request.body.as_ref().map(|body| body.text().to_owned());
    let built = builder.body(text.unwrap_or_default());
    let built = built.map_err(|error| Problem::Offline(error.to_string()))?;
    let mut answer = agent.run(built).map_err(offline)?;
    let status = answer.status().as_u16();
    let body = answer.body_mut().read_to_string().map_err(offline)?;
    Ok(Response { status, body })
}

/// Runs a flow of requests to its end: `answer` is given each answer and says
/// what comes next.
pub fn run<T>(
    first: Request,
    mut answer: impl FnMut(&Response) -> Result<Step<T>, Problem>,
) -> Result<T, Problem> {
    let mut request = first;
    loop {
        match answer(&send(&request)?)? {
            Step::Send(next) => request = next,
            Step::Wait(seconds, next) => {
                std::thread::sleep(Duration::from_secs(u64::from(seconds)));
                request = next;
            }
            Step::Done(done) => return Ok(done),
        }
    }
}
