//! Sending requests to GitHub without stopping the window: the answer is
//! waited for elsewhere, and picked up on a later frame.

use protobench_publish::{Request, Response};

/// What carries a request to GitHub. One at a time: sending another gives up
/// on the answer to the one before.
pub(crate) trait Net {
    fn send(&mut self, request: Request);
    /// The answer to the last one sent, once, when it is there.
    fn take(&mut self) -> Option<Result<Response, String>>;
}

#[cfg(not(test))]
pub(crate) use line::Line;

/// Where a page in a browser asks to connect with a code. GitHub does not
/// answer a page that asks for one, so the page asks a relay, which asks
/// GitHub for it: `services/github-relay`, which for Protobench runs at the
/// site's own address, `/login/…` (`functions/login`). A build that is not
/// ours names its own, `PROTOBENCH_GITHUB_RELAY=…`, or none by leaving that
/// empty, and then a page connects with a token.
#[cfg(not(test))]
pub(crate) const RELAY: Option<&str> = match option_env!("PROTOBENCH_GITHUB_RELAY") {
    Some(other) if other.is_empty() => None,
    Some(other) => Some(other),
    None => Some("https://protobench.3dneweraai.com"),
};

/// Where a request from a page really goes: connecting with a code goes by
/// the relay, and everything else straight to GitHub.
#[cfg(any(target_arch = "wasm32", test))]
fn through(url: &str, relay: Option<&str>) -> String {
    match (relay, url.strip_prefix("https://github.com/login/")) {
        (Some(relay), Some(rest)) => format!("{}/login/{rest}", relay.trim_end_matches('/')),
        _ => url.to_owned(),
    }
}

// A test never opens a connection: it has no use for this.
#[cfg(not(test))]
mod line {
    use std::sync::{Arc, Mutex};

    use eframe::egui;
    use protobench_publish::{Request, Response};

    use super::Net;

    /// The answer that came, and which request it is to.
    type Inbox = Arc<Mutex<Option<(u64, Result<Response, String>)>>>;

    /// The real thing: a thread on a desktop, `fetch` in a browser.
    pub(crate) struct Line {
        ctx: egui::Context,
        inbox: Inbox,
        last: u64,
    }

    impl Line {
        pub(crate) fn new(ctx: &egui::Context) -> Self {
            Self {
                ctx: ctx.clone(),
                inbox: Inbox::default(),
                last: 0,
            }
        }
    }

    impl Net for Line {
        fn send(&mut self, request: Request) {
            self.last += 1;
            let (id, inbox, ctx) = (self.last, self.inbox.clone(), self.ctx.clone());
            let done = move |answer| {
                if let Ok(mut inbox) = inbox.lock() {
                    *inbox = Some((id, answer));
                }
                // The window may be asleep, with nothing moving on it.
                ctx.request_repaint();
            };
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::spawn(move || {
                let answer = protobench_publish::native::send(&request);
                done(answer.map_err(|problem| problem.to_string()));
            });
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(
                async move { done(super::web::fetch(request).await) },
            );
        }

        fn take(&mut self) -> Option<Result<Response, String>> {
            let (id, answer) = self.inbox.lock().ok()?.take()?;
            (id == self.last).then_some(answer)
        }
    }
}

#[cfg(all(target_arch = "wasm32", not(test)))]
mod web {
    use eframe::wasm_bindgen::{JsCast, JsValue};
    use protobench_publish::{Request, Response, VERSION};
    use wasm_bindgen_futures::JsFuture;

    /// What the browser gave for a reason, in words.
    // By value, for that is how `map_err` hands it over.
    #[allow(clippy::needless_pass_by_value)]
    fn said(error: JsValue) -> String {
        error.as_string().unwrap_or_else(|| format!("{error:?}"))
    }

    pub(super) async fn fetch(request: Request) -> Result<Response, String> {
        let headers = web_sys::Headers::new().map_err(said)?;
        headers.set("Accept", request.accept).map_err(said)?;
        // Where GitHub serves files as they are, a page is answered only if
        // it sends nothing a browser asks leave for first.
        if !request.is_for_a_file() {
            headers.set(VERSION.0, VERSION.1).map_err(said)?;
        }
        if let Some(token) = &request.token {
            let signed = format!("Bearer {token}");
            headers.set("Authorization", &signed).map_err(said)?;
        }
        let init = web_sys::RequestInit::new();
        init.set_method(request.method.name());
        // GitHub lets a browser keep an answer for a minute. A branch read
        // from a minute ago is not where the next commit goes.
        init.set_cache(if request.is_for_ever() {
            web_sys::RequestCache::ForceCache
        } else {
            web_sys::RequestCache::NoStore
        });
        if let Some(body) = &request.body {
            headers.set("Content-Type", body.kind()).map_err(said)?;
            init.set_body(&JsValue::from_str(body.text()));
        }
        init.set_headers(headers.as_ref());
        let url = super::through(&request.url, super::RELAY);
        let asked = web_sys::Request::new_with_str_and_init(&url, &init).map_err(said)?;
        let window = web_sys::window().ok_or("there is no window")?;
        let answer = JsFuture::from(window.fetch_with_request(&asked)).await;
        let answer: web_sys::Response = answer.map_err(said)?.dyn_into().map_err(said)?;
        let status = answer.status();
        let header = |name: &str| answer.headers().get(name).ok().flatten();
        let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH);
        let now = now.map_or(0, |since| since.as_secs());
        let again = protobench_publish::answers_again(header, now);
        if let Some(most) = request.most_bytes().filter(|_| status == 200) {
            // A picture or a library is bytes: they are written as base64,
            // the way whoever reads the answer expects them. And no more of
            // them than one has, whatever is under that name.
            let bytes = JsFuture::from(answer.array_buffer().map_err(said)?).await;
            let bytes = web_sys::js_sys::Uint8Array::new(&bytes.map_err(said)?);
            if u64::from(bytes.length()) > most {
                return Err("the file is too large".to_owned());
            }
            let body = protobench_publish::base64::encode(&bytes.to_vec());
            return Ok(Response {
                status,
                body,
                again,
            });
        }
        let body = JsFuture::from(answer.text().map_err(said)?).await;
        Ok(Response {
            status,
            body: body.map_err(said)?.as_string().unwrap_or_default(),
            again,
        })
    }
}

/// A GitHub in memory in place of the real one, for tests: it answers at
/// once, and nothing leaves the machine.
#[cfg(test)]
pub(crate) mod pretend {
    use std::{cell::RefCell, rc::Rc};

    use protobench_publish::{Request, Response, fake::GitHub};

    use super::Net;

    #[derive(Default)]
    pub(crate) struct Pretend {
        pub(crate) github: Rc<RefCell<GitHub>>,
        /// Whether there is no network.
        pub(crate) offline: Rc<RefCell<bool>>,
        answer: Option<Result<Response, String>>,
    }

    impl Pretend {
        /// One that shares its GitHub with whoever holds the other end.
        pub(crate) fn on(github: &Rc<RefCell<GitHub>>, offline: &Rc<RefCell<bool>>) -> Self {
            Self {
                github: github.clone(),
                offline: offline.clone(),
                answer: None,
            }
        }
    }

    impl Net for Pretend {
        fn send(&mut self, request: Request) {
            self.answer = Some(if *self.offline.borrow() {
                Err("no network".to_owned())
            } else {
                Ok(self.github.borrow_mut().answer(&request))
            });
        }

        fn take(&mut self) -> Option<Result<Response, String>> {
            self.answer.take()
        }
    }
}

#[cfg(test)]
mod tests {
    use protobench_publish::device;

    use super::through;

    #[test]
    fn a_page_connects_by_the_relay_and_does_the_rest_with_github() {
        let relay = Some("https://relay.example/");
        let code = device::ask("client").url;
        assert_eq!(code, "https://github.com/login/device/code");
        assert_eq!(
            through(&code, relay),
            "https://relay.example/login/device/code"
        );
        let refresh = device::refresh("client", "r1").url;
        assert_eq!(
            through(&refresh, relay),
            "https://relay.example/login/oauth/access_token"
        );
        // What signs a request never goes by the relay.
        let api = "https://api.github.com/user";
        assert_eq!(through(api, relay), api);
        assert_eq!(
            through("https://github.com/ada/blink", relay),
            "https://github.com/ada/blink"
        );
        // With no relay, everything goes where it says.
        assert_eq!(through(&code, None), code);
    }
}
