select id, user_id, device_uid, platform, created_at from devices
where exists (select 1 from user_roles ur where ur.user_id = devices.user_id and ur.tenant_id = $1)
