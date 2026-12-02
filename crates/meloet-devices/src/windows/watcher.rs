use std::convert::Infallible;

use crate::{DevicesError, DevicesEvent};

/// Never made here: [`Watching::start`] answers "not supported".
pub(crate) struct Watching {
    _never: Infallible,
}

impl Watching {
    pub(crate) fn start(
        _sink: impl FnMut(DevicesEvent) + Send + 'static,
    ) -> Result<Watching, DevicesError> {
        Err(DevicesError::Unsupported)
    }
}
