//! The `e2e` flavour's updater: the real one, on the server a scenario serves. ⚠️ Without one it
//! asks nobody: a published version would be offered in the middle of a scenario.

use std::sync::Arc;

use super::system::{Source, built};
use super::{E2E_UPDATES, NoUpdater, Updater};

pub fn system(source: &Source<'_>) -> Arc<dyn Updater + Send + Sync> {
    let Ok(endpoint) = std::env::var(E2E_UPDATES) else {
        return Arc::new(NoUpdater);
    };
    let served = Source { endpoint: &endpoint, ..*source };
    built(&served, true).map_or_else(|| Arc::new(NoUpdater) as _, |updater| Arc::new(updater) as _)
}
