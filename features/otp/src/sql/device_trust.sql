insert into trusted_devices (device_id) values ($1) on conflict do nothing
