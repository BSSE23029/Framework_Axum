insert into device_otp (user_id, device_id, purpose, code_hash, max_attempts, expires_at) values ($1, $2, $3, $4, $5, now() + make_interval(secs => $6)) returning id
