select exists(select 1 from device_otp where device_id = $1 and created_at > now() - make_interval(secs => $2)) as "hit!"
