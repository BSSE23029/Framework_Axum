select id, password_hash from users where email = lower($1) and active
