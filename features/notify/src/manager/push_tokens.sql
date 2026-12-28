-- A signed-out or expired device gets nothing.
select distinct d.push_token as "push_token!" from devices d
where d.user_id = $1 and d.push_token is not null
  and exists (select 1 from sessions s where s.device_id = d.id and s.revoked_at is null and s.expires_at > now())
