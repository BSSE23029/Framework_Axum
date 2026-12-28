select id, code_hash, expires_at > now() as "live!" from device_otp where device_id = $1 and purpose = $2 and used_at is null order by created_at desc limit 1
