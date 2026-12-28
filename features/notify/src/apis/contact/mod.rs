//! Where the signed-in user's push, SMS and WhatsApp messages go. Both live in the main database.
mod phone;
mod push_token;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![
        Route::new("PUT", "/devices/push-token", push_token::update),
        Route::new("PUT", "/notification-phone", phone::update),
    ]
}
