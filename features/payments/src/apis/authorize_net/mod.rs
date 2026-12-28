mod add_card;

pub fn routes() -> Vec<fw_core::Route> {
    vec![fw_core::Route::new(
        "POST",
        "/payments/authorize-net/cards",
        add_card::add,
    )]
}
