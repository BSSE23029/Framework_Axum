select exists (select 1 from sessions s join trusted_devices t on t.device_id = s.device_id where s.id = $1) as "trusted!"
