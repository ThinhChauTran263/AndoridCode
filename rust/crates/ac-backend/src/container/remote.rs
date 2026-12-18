//! C14 / P3-01: the container a `RemoteSshBackend` runs its commands in (opt-in per host).
//!
//! Holds only validated, non-secret data: runtime, container name and a digest-pinned image (I-7).
//! `started` is shared by every clone of the backend through an `Arc`, so a command is refused until
//! `RemoteSshBackend::start_container` really created the container.

use std::sync::atomic::{AtomicBool, Ordering};

use super::spec::ImageRef;
use super::{ContainerError, ContainerRuntime};

#[derive(Debug)]
pub struct RemoteContainer {
    runtime: ContainerRuntime,
    name: String,
    image: ImageRef,
    started: AtomicBool,
}

impl RemoteContainer {
    /// Refuses `ContainerRuntime::None`, an invalid container name and an image that is not pinned by
    /// digest (I-7) with the stable `container.*` codes.
    pub fn new(
        runtime: ContainerRuntime,
        name: &str,
        image: ImageRef,
    ) -> Result<Self, ContainerError> {
        // Validates the name and rejects `None` with the same checks the real commands use.
        runtime.remove_command(name)?;
        if !image.is_pinned() {
            return Err(ContainerError::ImageDigestRequired(image.as_str().into()));
        }
        Ok(Self {
            runtime,
            name: name.to_string(),
            image,
            started: AtomicBool::new(false),
        })
    }

    pub fn runtime(&self) -> ContainerRuntime {
        self.runtime
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn image(&self) -> &ImageRef {
        &self.image
    }

    pub fn is_started(&self) -> bool {
        self.started.load(Ordering::Acquire)
    }

    pub(crate) fn set_started(&self, started: bool) {
        self.started.store(started, Ordering::Release);
    }
}
