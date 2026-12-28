insert into devices (user_id, device_uid, platform) values ($1, $2, $3) on conflict (user_id, device_uid) do update set platform = excluded.platform returning id
