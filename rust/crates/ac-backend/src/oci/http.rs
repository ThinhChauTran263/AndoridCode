//! `OciRegistry` over HTTPS (Docker Hub / GHCR / mirrors): anonymous Bearer token flow, `Range` resume.
//! Tokens are kept in memory only and never logged (I-4).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use async_trait::async_trait;
use reqwest::header::{ACCEPT, AUTHORIZATION, RANGE, WWW_AUTHENTICATE};
use reqwest::StatusCode;
use tokio::io::AsyncWriteExt;

use super::{OciError, OciRegistry};

const MANIFEST_ACCEPT: &str = "application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json";
const BLOB_ACCEPT: &str = "application/octet-stream";

pub struct HttpRegistry {
    client: reqwest::Client,
    base: String,
    tokens: Mutex<HashMap<String, String>>,
}

fn net(e: reqwest::Error) -> OciError {
    OciError::Registry(e.to_string())
}

fn status_error(status: StatusCode, what: &str) -> OciError {
    match status {
        StatusCode::TOO_MANY_REQUESTS => OciError::Registry(format!(
            "{what}: HTTP 429, registry pull limit reached; retry later, sign in or use a mirror"
        )),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            OciError::Registry(format!("{what}: HTTP {status}, access denied"))
        }
        _ => OciError::Registry(format!("{what}: HTTP {status}")),
    }
}

/// Only characters that can never alter the URL path structure.
fn valid_ref(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-:/".contains(&b))
}

fn challenge_param(challenge: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = challenge.find(&needle)? + needle.len();
    let rest = challenge.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end).map(str::to_owned)
}

impl HttpRegistry {
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .user_agent("androidcode-oci")
                .build()
                .unwrap_or_default(),
            base: base.into().trim_end_matches('/').to_string(),
            tokens: Mutex::new(HashMap::new()),
        }
    }

    pub fn docker_hub() -> Self {
        Self::new("https://registry-1.docker.io")
    }

    async fn send(
        &self,
        url: &str,
        accept: &str,
        offset: u64,
        token: Option<&str>,
    ) -> Result<reqwest::Response, OciError> {
        let mut req = self.client.get(url).header(ACCEPT, accept);
        if offset > 0 {
            req = req.header(RANGE, format!("bytes={offset}-"));
        }
        if let Some(t) = token {
            req = req.header(AUTHORIZATION, format!("Bearer {t}"));
        }
        req.send().await.map_err(net)
    }

    async fn get(
        &self,
        repository: &str,
        url: &str,
        accept: &str,
        offset: u64,
    ) -> Result<reqwest::Response, OciError> {
        let cached = self
            .tokens
            .lock()
            .ok()
            .and_then(|t| t.get(repository).cloned());
        let resp = self.send(url, accept, offset, cached.as_deref()).await?;
        if resp.status() != StatusCode::UNAUTHORIZED {
            return Ok(resp);
        }
        let challenge = resp
            .headers()
            .get(WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
            .ok_or_else(|| OciError::Registry("HTTP 401 without a Bearer challenge".into()))?;
        let token = self.fetch_token(&challenge, repository).await?;
        if let Ok(mut guard) = self.tokens.lock() {
            guard.insert(repository.to_string(), token.clone());
        }
        self.send(url, accept, offset, Some(&token)).await
    }

    async fn fetch_token(&self, challenge: &str, repository: &str) -> Result<String, OciError> {
        let realm = challenge_param(challenge, "realm")
            .ok_or_else(|| OciError::Registry("Bearer challenge without realm".into()))?;
        if realm.split(':').next() != self.base.split(':').next() {
            return Err(OciError::Registry(
                "token realm uses a different scheme than the registry".into(),
            ));
        }
        let scope = format!("repository:{repository}:pull");
        let mut req = self.client.get(&realm).query(&[("scope", scope.as_str())]);
        if let Some(service) = challenge_param(challenge, "service") {
            req = req.query(&[("service", service.as_str())]);
        }
        let resp = req.send().await.map_err(net)?;
        if !resp.status().is_success() {
            return Err(status_error(resp.status(), "token"));
        }
        let v: serde_json::Value = resp.json().await.map_err(net)?;
        v.get("token")
            .or_else(|| v.get("access_token"))
            .and_then(|t| t.as_str())
            .map(str::to_owned)
            .ok_or_else(|| OciError::Registry("token response without a token".into()))
    }
}

#[async_trait]
impl OciRegistry for HttpRegistry {
    async fn fetch_manifest(&self, repository: &str, reference: &str) -> Result<Vec<u8>, OciError> {
        if !valid_ref(repository) || !valid_ref(reference) {
            return Err(OciError::Registry("invalid repository or reference".into()));
        }
        let url = format!("{}/v2/{repository}/manifests/{reference}", self.base);
        let resp = self.get(repository, &url, MANIFEST_ACCEPT, 0).await?;
        if !resp.status().is_success() {
            return Err(status_error(resp.status(), "manifest"));
        }
        Ok(resp.bytes().await.map_err(net)?.to_vec())
    }

    async fn fetch_blob(
        &self,
        repository: &str,
        digest: &str,
        dest: &Path,
        offset: u64,
    ) -> Result<(), OciError> {
        if !valid_ref(repository) || !valid_ref(digest) {
            return Err(OciError::Registry("invalid repository or digest".into()));
        }
        let url = format!("{}/v2/{repository}/blobs/{digest}", self.base);
        let mut resp = self.get(repository, &url, BLOB_ACCEPT, offset).await?;
        let status = resp.status();
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            return Ok(()); // already complete; the digest check decides
        }
        if !status.is_success() {
            return Err(status_error(status, "blob"));
        }
        // 200 to a Range request means the server ignored it: restart the file.
        let resume = offset > 0 && status == StatusCode::PARTIAL_CONTENT;
        let mut opts = tokio::fs::OpenOptions::new();
        opts.create(true).write(true);
        if resume {
            opts.append(true);
        } else {
            opts.truncate(true);
        }
        let mut file = opts.open(dest).await?;
        while let Some(chunk) = resp.chunk().await.map_err(net)? {
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(())
    }
}
