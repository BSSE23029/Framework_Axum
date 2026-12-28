insert into trusted_devices (device_id) select id from devices where user_id = $1 and device_uid = $2
on conflict (device_id) do nothing
