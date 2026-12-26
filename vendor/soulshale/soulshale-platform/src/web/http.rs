use std::io;

use super::Web;
use crate::http::{Body, Config, Http, Request};

/// No answer exists on wasm32-unknown-unknown.
#[derive(Debug)]
pub enum NoResponse {}

/// No client holds anything on wasm32-unknown-unknown.
#[derive(Debug)]
pub struct NoClient;

impl Http for Web {
    type Client = NoClient;
    type Response = NoResponse;
    type Reader = io::Empty;

    fn client(_config: &Config) -> NoClient {
        NoClient
    }

    fn send(_client: &NoClient, _request: &Request<'_>, _body: Body<'_>) -> io::Result<NoResponse> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn status(response: &NoResponse) -> u16 {
        match *response {}
    }

    fn header<'a>(response: &'a NoResponse, _name: &str) -> Option<&'a str> {
        match *response {}
    }

    fn body(response: NoResponse, _limit: u64) -> io::Empty {
        match response {}
    }
}
