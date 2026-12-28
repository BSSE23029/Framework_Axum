select count(*) as "n!" from devices d where d.user_id = $1 and d.created_at > now() - interval '1 day' and not exists (select 1 from trusted_devices t where t.device_id = d.id)
