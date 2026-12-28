select id, active from users where email = lower($1)
