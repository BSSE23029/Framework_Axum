select id from users where email = lower($1) and active for update
