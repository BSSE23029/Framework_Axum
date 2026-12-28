insert into payment_method_otps (method_id, code_hash, expires_at) values ($1, $2, now() + interval '10 minutes')
