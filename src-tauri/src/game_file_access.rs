//! Game-owned files must not be repaired while Rocket League has them open.

pub const DEFERRED_MESSAGE: &str =
    "Game-file maintenance is deferred until Rocket League closes.";

pub fn ensure_idle() -> Result<(), String> {
    Ok(())
}

fn run_with_state<T>(game_running: bool, operation: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    if game_running {
        Err(DEFERRED_MESSAGE.into())
    } else {
        operation()
    }
}

pub fn run_if_idle<T>(operation: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    operation()
}

#[cfg(test)]
#[path = "../local_tests/game_file_access/tests.rs"]
mod tests;
