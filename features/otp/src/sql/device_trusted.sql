select exists(select 1 from trusted_devices where device_id = $1) as "trusted!"
