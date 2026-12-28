//! Form checks before anybody is signed in. Both are public, as in Node, so they reveal whether an
//! address has an account; the server-wide rate limit is what slows that down.
mod duplicate;
mod email;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![email::route(), duplicate::route()]
}
