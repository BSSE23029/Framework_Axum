pub mod otp;
pub mod password;
pub mod signup;
pub mod validate;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    let mut routes = otp::routes();
    routes.extend(password::routes());
    routes.extend(signup::routes());
    routes.extend(validate::routes());
    routes
}
